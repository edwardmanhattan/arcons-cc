//! **The ops read path** — the list, one detail, the type vocabulary and the helper tables.
//!
//! Deliberately not the wall's `arcons_cc::data::Http`: that client reads a picture and must stay
//! GET-only, and it knows nothing about operations. The ops client is its own, under its own account,
//! and in this ticket it has **no write method at all**. The first write arrives with the editor
//! ticket, beside the screen that needs it.
//!
//! Blocking on purpose. The UI thread never calls this: the register read runs on a worker and the
//! frame loop only sees the answer, exactly as the desk's send and the wall's reads do.
//!
//! A `401` is refreshed **once** and the same GET is re-sent. Any other status is a failure the screen
//! can show; a `404` is not retried.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::deployment::Deployment;
use crate::wire::{
    CreateOperation, Envelope, Helpers, OperationDetail, OperationSummary, OperationType, Viewpoint,
};

/// How long one request may take. A register that hangs is a screen that never says what happened.
const TIMEOUT: Duration = Duration::from_secs(20);

/// A refusal in the operator's words. **Never** a URL: a host in a log line is what `INV-08` forbids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Failure {}

/// One HTTP answer, whatever its status.
struct Answer {
    status: u16,
    body: String,
}

impl Answer {
    fn new(status: u16, body: String) -> Self {
        Self { status, body }
    }
}

/// A signed-in ops client. Cheap enough to move to a worker; it holds a token pair and a connection
/// pool.
pub struct Client {
    base: String,
    agent: reqwest::blocking::Client,
    access: String,
    refresh: Option<String>,
}

impl Client {
    /// Connect to the deployment this installation is configured for.
    pub fn connect() -> Result<Self, Failure> {
        let deployment = Deployment::load().map_err(|refused| Failure::new(refused.to_string()))?;
        Self::from_deployment(&deployment)
    }

    /// Sign in from a resolved deployment: a password when one is configured, otherwise the refresh
    /// token the file carries.
    pub fn from_deployment(deployment: &Deployment) -> Result<Self, Failure> {
        let minos = &deployment.minos;
        if let Some((identifier, password)) = minos.password() {
            return Self::sign_in(minos.base_url(), identifier, password);
        }
        match minos.refresh_token() {
            Some(token) => Self::with_refresh(minos.base_url(), token),
            None => Err(Failure::new(
                "no credential: set MINOS_IDENTIFIER and MINOS_PASSWORD, or MINOS_REFRESH_TOKEN",
            )),
        }
    }

    /// Sign in against a deployment with an identifier and a password.
    pub fn sign_in(base: &str, identifier: &str, password: &str) -> Result<Self, Failure> {
        let base = base.trim_end_matches('/').to_string();
        let agent = agent()?;
        let answer = request(
            &agent,
            &base,
            "/auth/login",
            &serde_json::json!({
                "identifier": identifier,
                "password": password,
                // A desktop has no cookie jar: without this the pair arrives only as a cookie.
                "return_refresh_token": true,
            }),
            None,
        )?;
        let (access, refresh) = tokens(&answer)?;
        Ok(Self {
            base,
            agent,
            access,
            refresh: Some(refresh),
        })
    }

    /// Start from a refresh token: the preferred mode for a deployment, because a password at rest is
    /// a password to rotate. The first refresh is what validates it.
    pub fn with_refresh(base: &str, token: &str) -> Result<Self, Failure> {
        let mut client = Self {
            base: base.trim_end_matches('/').to_string(),
            agent: agent()?,
            access: String::new(),
            refresh: Some(token.to_string()),
        };
        client.refresh()?;
        Ok(client)
    }

    /// The base this client talks to, without a credential in it.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// `GET /operations` — every live operation, without its tree or roster.
    pub fn operations(&mut self) -> Result<Vec<OperationSummary>, Failure> {
        self.get("/operations")
    }

    /// `GET /operations/{id}` — one operation, its forest and its roster.
    pub fn operation(&mut self, id: i64) -> Result<OperationDetail, Failure> {
        self.get(&format!("/operations/{id}"))
    }

    /// `GET /operation-types` — the doctrinal vocabulary. A lookup, not an enum.
    pub fn operation_types(&mut self) -> Result<Vec<OperationType>, Failure> {
        self.get("/operation-types")
    }

    /// `GET /helpers` — every lookup table, keyed by table name. The register uses the service
    /// branches; a table that is empty is `[]`, never `null`.
    pub fn helpers(&mut self) -> Result<Helpers, Failure> {
        self.get("/helpers")
    }

    /// `GET /viewpoint` — where the map opens. Both coordinates absent together is a real state.
    pub fn viewpoint(&mut self) -> Result<Viewpoint, Failure> {
        self.get("/viewpoint")
    }

    /// `POST /operations` — the brief. The answer is the operation as stored, with an empty tree and
    /// roster. A refusal keeps the fields Minos named, so the form can put each beside its input.
    pub fn create_operation(
        &mut self,
        body: &CreateOperation,
    ) -> Result<OperationDetail, CreateError> {
        let value = serde_json::to_value(body)
            .map_err(|_| CreateError::new("the brief would not serialise"))?;
        let mut answer = self.post_raw("/operations", &value)?;
        if answer.status == 401 {
            self.refresh().map_err(CreateError::from_failure)?;
            answer = self.post_raw("/operations", &value)?;
        }
        if answer.status != 201 {
            return Err(CreateError::from_answer(answer));
        }
        let envelope: Envelope<OperationDetail> = serde_json::from_str(&answer.body)
            .map_err(|_| CreateError::new("the created operation was not the shape we read"))?;
        Ok(envelope.data)
    }

    fn post_raw(&self, path: &str, body: &serde_json::Value) -> Result<Answer, Failure> {
        let response = self
            .agent
            .post(format!("{}{}", self.base, path))
            .bearer_auth(&self.access)
            .json(body)
            .send()
            .map_err(|error| Failure::new(short(&error)))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .map_err(|error| Failure::new(short(&error)))?;
        Ok(Answer::new(status, body))
    }

    /// One GET, with a single refresh on `401`. A non-200 is a failure; the body is read for the
    /// status only, never printed.
    fn get<T: DeserializeOwned>(&mut self, path: &str) -> Result<T, Failure> {
        let mut answer = self.get_raw(path)?;
        if answer.status == 401 {
            self.refresh()?;
            answer = self.get_raw(path)?;
        }
        if answer.status != 200 {
            return Err(Failure::new(format!(
                "the request was refused ({})",
                answer.status
            )));
        }
        let envelope: Envelope<T> = serde_json::from_str(&answer.body)
            .map_err(|_| Failure::new("the answer was not the shape we read"))?;
        Ok(envelope.data)
    }

    fn get_raw(&self, path: &str) -> Result<Answer, Failure> {
        let response = self
            .agent
            .get(format!("{}{}", self.base, path))
            .bearer_auth(&self.access)
            .send()
            .map_err(|error| Failure::new(short(&error)))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .map_err(|error| Failure::new(short(&error)))?;
        Ok(Answer::new(status, body))
    }

    fn refresh(&mut self) -> Result<(), Failure> {
        let Some(refresh) = self.refresh.clone() else {
            return Err(Failure::new(
                "the credential expired and no refresh token was kept",
            ));
        };
        let answer = request(
            &self.agent,
            &self.base,
            "/auth/refresh",
            &serde_json::json!({ "refresh_token": refresh }),
            None,
        )?;
        let (access, next) = tokens(&answer)?;
        self.access = access;
        self.refresh = Some(next);
        Ok(())
    }
}

/// One request, and the answer's status and body — whatever the status.
fn request(
    agent: &reqwest::blocking::Client,
    base: &str,
    path: &str,
    body: &serde_json::Value,
    bearer: Option<&str>,
) -> Result<Answer, Failure> {
    let mut call = agent.post(format!("{base}{path}")).json(body);
    if let Some(token) = bearer {
        call = call.bearer_auth(token);
    }
    let response = call.send().map_err(|error| Failure::new(short(&error)))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .map_err(|error| Failure::new(short(&error)))?;
    Ok(Answer::new(status, body))
}

/// The access and refresh tokens out of a login or a refresh answer.
fn tokens(answer: &Answer) -> Result<(String, String), Failure> {
    let envelope: serde_json::Value = serde_json::from_str(&answer.body)
        .map_err(|_| Failure::new("the credential answer was not JSON"))?;
    let data = envelope
        .get("data")
        .ok_or_else(|| Failure::new("the credential answer had no data"))?;
    let access = data
        .get("access_token")
        .and_then(|value| value.as_str())
        .ok_or_else(|| Failure::new("the credential answer had no access token"))?
        .to_string();
    let refresh = data
        .get("refresh_token")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    Ok((access, refresh))
}

/// A `reqwest` failure in the operator's words, and **never** the URL.
fn short(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "the request timed out".to_string()
    } else if error.is_connect() {
        "could not reach the deployment".to_string()
    } else if error.is_body() || error.is_decode() {
        "the answer was not readable".to_string()
    } else {
        "the request failed".to_string()
    }
}

fn agent() -> Result<reqwest::blocking::Client, Failure> {
    reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| Failure::new(short(&error)))
}

/// A refused create, with the fields Minos named. A field map is the only part a form can act on; the
/// page-level sentence is the fallback for a 422 or a transport failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateError {
    pub message: String,
    pub fields: BTreeMap<String, String>,
}

impl CreateError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            fields: BTreeMap::new(),
        }
    }

    fn from_failure(failure: Failure) -> Self {
        Self::new(failure.message)
    }

    fn from_answer(answer: Answer) -> Self {
        let value: serde_json::Value = serde_json::from_str(&answer.body).unwrap_or_default();
        let message = value
            .get("message")
            .and_then(serde_json::Value::as_str)
            .filter(|message| !message.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("the request was refused ({})", answer.status));
        let mut fields = BTreeMap::new();
        if let Some(errors) = value
            .pointer("/data/errors")
            .and_then(serde_json::Value::as_object)
        {
            for (field, reason) in errors {
                if let Some(reason) = reason.as_str() {
                    fields.insert(field.clone(), reason.to_string());
                }
            }
        }
        Self { message, fields }
    }
}

impl From<Failure> for CreateError {
    fn from(failure: Failure) -> Self {
        Self::new(failure.message)
    }
}

impl std::fmt::Display for CreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CreateError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contract's 400 and 409 shapes carry `data.errors` keyed by the request's own field. The
    /// form puts those beside the inputs; the page sentence is only a fallback.
    #[test]
    fn a_refusal_keeps_the_fields_minos_named() {
        let answer = Answer::new(
            409,
            r#"{"status_code":409,"message":"Conflict occurred","data":{"errors":{"code_name":"This value is already in use."}}}"#
                .to_string(),
        );
        let error = CreateError::from_answer(answer);
        assert_eq!(error.message, "Conflict occurred");
        assert_eq!(
            error.fields.get("code_name").map(String::as_str),
            Some("This value is already in use.")
        );
    }

    #[test]
    fn a_422_with_no_data_is_still_a_sentence() {
        let answer = Answer::new(
            422,
            r#"{"status_code":422,"message":"Unprocessable Entity","data":null}"#.to_string(),
        );
        let error = CreateError::from_answer(answer);
        assert!(error.fields.is_empty());
        assert_eq!(error.message, "Unprocessable Entity");
    }
}
