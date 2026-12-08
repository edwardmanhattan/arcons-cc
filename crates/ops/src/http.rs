//! **The ops read path** — the list, one detail, the type vocabulary and the helper tables.
//!
//! Deliberately not the wall's `arcons_cc::data::Http`: that client reads a picture and must stay
//! GET-only, and it knows nothing about operations. The ops client is its own, under its own account,
//! and every write is a **named** method with the contract's body type — there is no generic
//! `post(path, Value)` a screen can use to invent one.
//!
//! Blocking on purpose. The UI thread never calls this: the register read runs on a worker and the
//! frame loop only sees the answer, exactly as the desk's send and the wall's reads do.
//!
//! A `401` is refreshed **once** and the same GET is re-sent. Any other status is a failure the screen
//! can show; a `404` is not retried.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::batch::{FleetPage, FleetQuery};
use crate::deployment::Deployment;
use crate::wire::{
    CreateNode, CreateOperation, Envelope, FleetUnit, Helpers, NodeCommander, NodeParent, NodeUnit,
    OperationDetail, OperationState, OperationSummary, OperationType, PagedEnvelope, Pagination,
    PatchNode, RosterEnvelope, RosterReceipt, RosterUnits, UnitClassRef, UnitCommander,
    UnitCommanderAssignment, UserSummary, Viewpoint,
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
    /// Connect to the deployment this installation is configured for. A refused credential is a
    /// sentence in the operator's words, never the path that holds it (`INV-08`).
    pub fn connect() -> Result<Self, Failure> {
        let deployment = Deployment::load().map_err(|refused| {
            Failure::new(match refused {
                crate::deployment::Refused::Credential(_) => {
                    "the credential is missing, unreadable, or not mode 0600".to_string()
                }
                crate::deployment::Refused::NoDeployment { .. } => {
                    "no deployment: set MINOS_BASE_URL or minos_url in config.toml".to_string()
                }
                crate::deployment::Refused::HalfCredential => {
                    "half a credential: set both MINOS_IDENTIFIER and MINOS_PASSWORD, or neither"
                        .to_string()
                }
            })
        })?;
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
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(body)
            .map_err(|_| WriteError::new("the brief would not serialise"))?;
        self.write(reqwest::Method::POST, "/operations", Some(value), &[201])
    }

    /// `POST /operations/{id}/nodes` — add a post, a hull slot or a root. The body's absence of
    /// `id_commander` is what makes a slot a slot; absence of `parent_id` makes it a root.
    pub fn create_node(
        &mut self,
        operation: i64,
        body: &CreateNode,
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(body)
            .map_err(|_| WriteError::new("the node would not serialise"))?;
        self.write(
            reqwest::Method::POST,
            &format!("/operations/{operation}/nodes"),
            Some(value),
            &[201],
        )
    }

    /// `PATCH /operations/{id}/nodes/{node_id}` — the name, icon and note fields only.
    pub fn patch_node(
        &mut self,
        operation: i64,
        node: i64,
        body: &PatchNode,
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(body)
            .map_err(|_| WriteError::new("the node change would not serialise"))?;
        self.write(
            reqwest::Method::PATCH,
            &format!("/operations/{operation}/nodes/{node}"),
            Some(value),
            &[200],
        )
    }

    /// `PATCH /operations/{id}/nodes/{node_id}` with `id_commander` alone. A replacement, never a
    /// clear.
    pub fn set_commander(
        &mut self,
        operation: i64,
        node: i64,
        commander: i64,
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(NodeCommander {
            id_commander: commander,
        })
        .map_err(|_| WriteError::new("the appointment would not serialise"))?;
        self.write(
            reqwest::Method::PATCH,
            &format!("/operations/{operation}/nodes/{node}"),
            Some(value),
            &[200],
        )
    }

    /// `DELETE /operations/{id}/nodes/{node_id}` — the server refuses a node with children.
    pub fn delete_node(
        &mut self,
        operation: i64,
        node: i64,
    ) -> Result<OperationDetail, WriteError> {
        self.write(
            reqwest::Method::DELETE,
            &format!("/operations/{operation}/nodes/{node}"),
            None,
            &[200],
        )
    }

    /// `PUT /operations/{id}/nodes/{node_id}/parent`.
    pub fn reparent_node(
        &mut self,
        operation: i64,
        node: i64,
        parent: i64,
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(NodeParent { parent_id: parent })
            .map_err(|_| WriteError::new("the parent change would not serialise"))?;
        self.write(
            reqwest::Method::PUT,
            &format!("/operations/{operation}/nodes/{node}/parent"),
            Some(value),
            &[200],
        )
    }

    /// `DELETE /operations/{id}/nodes/{node_id}/parent` — lift a node to a root.
    pub fn lift_node(&mut self, operation: i64, node: i64) -> Result<OperationDetail, WriteError> {
        self.write(
            reqwest::Method::DELETE,
            &format!("/operations/{operation}/nodes/{node}/parent"),
            None,
            &[200],
        )
    }

    /// `PUT /operations/{id}/nodes/{node_id}/unit` — put a hull in a slot.
    pub fn place_unit(
        &mut self,
        operation: i64,
        node: i64,
        unit: i64,
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(NodeUnit { id_unit: unit })
            .map_err(|_| WriteError::new("the placement would not serialise"))?;
        self.write(
            reqwest::Method::PUT,
            &format!("/operations/{operation}/nodes/{node}/unit"),
            Some(value),
            &[200],
        )
    }

    /// `DELETE /operations/{id}/nodes/{node_id}/unit` — detach the hull; the slot stays.
    pub fn detach_unit(
        &mut self,
        operation: i64,
        node: i64,
    ) -> Result<OperationDetail, WriteError> {
        self.write(
            reqwest::Method::DELETE,
            &format!("/operations/{operation}/nodes/{node}/unit"),
            None,
            &[200],
        )
    }

    /// `POST /operations/{id}/units` — add hulls to the roster in one request. `201` means at least
    /// one was inserted and `200` means every one was already there; the receipt says which, and the
    /// rows read it rather than guessing from the status.
    pub fn add_units(
        &mut self,
        operation: i64,
        units: &[i64],
    ) -> Result<(OperationDetail, RosterReceipt), WriteError> {
        let value = serde_json::to_value(RosterUnits {
            units: units.to_vec(),
        })
        .map_err(|_| WriteError::new("the roster change would not serialise"))?;
        let mut answer = self.write_raw(
            reqwest::Method::POST,
            &format!("/operations/{operation}/units"),
            Some(&value),
        )?;
        if answer.status == 401 {
            self.refresh().map_err(WriteError::from_failure)?;
            answer = self.write_raw(
                reqwest::Method::POST,
                &format!("/operations/{operation}/units"),
                Some(&value),
            )?;
        }
        roster_answer(answer)
    }

    /// `GET /units` — one page of the CMS fleet register. The filters are the route's query
    /// parameters, not a filter over the page; the pagination block is required because a page that
    /// cannot say which page it is is not a page.
    pub fn fleet(&mut self, query: &FleetQuery) -> Result<FleetPage, Failure> {
        let (units, pagination) = self.get_page::<Vec<FleetUnit>>("/units", &query.params())?;
        Ok(FleetPage { units, pagination })
    }

    /// `GET /unit-classes` — the classes the fleet filter offers, in the vocabulary's own order. The
    /// route is paginated; the sheet's select wants the whole vocabulary, up to a bounded walk.
    pub fn unit_classes(&mut self) -> Result<Vec<UnitClassRef>, Failure> {
        let mut classes = Vec::new();
        for page in 1..=20 {
            let (rows, pagination) = self.get_page::<Vec<UnitClassRef>>(
                "/unit-classes",
                &[
                    ("page_size", "100".to_string()),
                    ("page_number", page.to_string()),
                    ("sort", "name".to_string()),
                ],
            )?;
            classes.extend(rows);
            if !pagination.has_next_page {
                break;
            }
        }
        Ok(classes)
    }

    /// `DELETE /operations/{id}/units` — remove hulls from the roster in one request.
    pub fn remove_units(
        &mut self,
        operation: i64,
        units: &[i64],
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(RosterUnits {
            units: units.to_vec(),
        })
        .map_err(|_| WriteError::new("the roster change would not serialise"))?;
        self.write(
            reqwest::Method::DELETE,
            &format!("/operations/{operation}/units"),
            Some(value),
            &[200],
        )
    }

    /// `DELETE /operations/{id}/units/{unit_id}` — take one hull off the roster. A placed hull is
    /// refused by the server; the tray pre-checks it so the sentence names detaching first.
    pub fn remove_unit(
        &mut self,
        operation: i64,
        unit: i64,
    ) -> Result<OperationDetail, WriteError> {
        self.write(
            reqwest::Method::DELETE,
            &format!("/operations/{operation}/units/{unit}"),
            None,
            &[200],
        )
    }

    /// `GET /units/{id}/commander` — every assignment, newest first.
    pub fn unit_commanders(&mut self, unit: i64) -> Result<Vec<UnitCommander>, Failure> {
        self.get(&format!("/units/{unit}/commander"))
    }

    /// `PUT /units/{id}/commander` — close the current appointment and open the new one. The
    /// answer is the assignment now in force.
    pub fn appoint_unit_commander(
        &mut self,
        unit: i64,
        user: i64,
        note: &str,
    ) -> Result<UnitCommander, WriteError> {
        let value = serde_json::to_value(UnitCommanderAssignment {
            id_user: user,
            note: note.to_string(),
        })
        .map_err(|_| WriteError::new("the appointment would not serialise"))?;
        self.write_value(
            reqwest::Method::PUT,
            &format!("/units/{unit}/commander"),
            Some(value),
            &[200],
        )
    }

    /// `POST /operations/{id}/state` — the whole operation in its new state.
    pub fn advance_operation(
        &mut self,
        operation: i64,
        state: &str,
    ) -> Result<OperationDetail, WriteError> {
        let value = serde_json::to_value(OperationState {
            state: state.to_string(),
        })
        .map_err(|_| WriteError::new("the state would not serialise"))?;
        self.write(
            reqwest::Method::POST,
            &format!("/operations/{operation}/state"),
            Some(value),
            &[200],
        )
    }

    /// `GET /users?search=` — the people the commander select offers.
    pub fn users(&mut self, search: &str) -> Result<Vec<UserSummary>, Failure> {
        self.get_query(
            "/users",
            &[
                ("page_size", "50".to_string()),
                ("page_number", "1".to_string()),
                ("search", search.to_string()),
            ],
        )
    }

    /// One write, with a single refresh on `401`. Success is the statuses the route's contract
    /// names; anything else keeps the server's message and `data.errors`.
    fn write(
        &mut self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
        success: &[u16],
    ) -> Result<OperationDetail, WriteError> {
        self.write_value(method, path, body, success)
    }

    fn write_value<T: DeserializeOwned>(
        &mut self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
        success: &[u16],
    ) -> Result<T, WriteError> {
        let mut answer = self.write_raw(method.clone(), path, body.as_ref())?;
        if answer.status == 401 {
            self.refresh().map_err(WriteError::from_failure)?;
            answer = self.write_raw(method, path, body.as_ref())?;
        }
        if !success.contains(&answer.status) {
            return Err(WriteError::from_answer(answer));
        }
        let envelope: Envelope<T> = serde_json::from_str(&answer.body)
            .map_err(|_| WriteError::new("the answer was not the shape we read"))?;
        Ok(envelope.data)
    }

    fn write_raw(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<Answer, Failure> {
        let mut call = self
            .agent
            .request(method, format!("{}{}", self.base, path))
            .bearer_auth(&self.access);
        if let Some(body) = body {
            call = call.json(body);
        }
        let response = call.send().map_err(|error| Failure::new(short(&error)))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .map_err(|error| Failure::new(short(&error)))?;
        Ok(Answer::new(status, body))
    }

    /// One GET, with a single refresh on `401`. A non-200 is a failure; the body is read for the
    /// status only, never printed.
    fn get<T: DeserializeOwned>(&mut self, path: &str) -> Result<T, Failure> {
        self.get_query(path, &[])
    }

    fn get_query<T: DeserializeOwned>(
        &mut self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, Failure> {
        let mut answer = self.get_raw(path, query)?;
        if answer.status == 401 {
            self.refresh()?;
            answer = self.get_raw(path, query)?;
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

    /// One GET whose answer carries a pagination block. The refresh rule is the same single retry.
    fn get_page<T: DeserializeOwned>(
        &mut self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<(T, Pagination), Failure> {
        let mut answer = self.get_raw(path, query)?;
        if answer.status == 401 {
            self.refresh()?;
            answer = self.get_raw(path, query)?;
        }
        if answer.status != 200 {
            return Err(Failure::new(format!(
                "the request was refused ({})",
                answer.status
            )));
        }
        let envelope: PagedEnvelope<T> = serde_json::from_str(&answer.body)
            .map_err(|_| Failure::new("the answer was not the shape we read"))?;
        let pagination = envelope.metadata.ok_or_else(|| {
            Failure::new(
                "the list carried no pagination: a page that cannot say which page it is is not a page",
            )
        })?;
        Ok((envelope.data, pagination))
    }

    fn get_raw(&self, path: &str, query: &[(&str, String)]) -> Result<Answer, Failure> {
        let response = self
            .agent
            .get(format!("{}{}", self.base, path))
            .query(query)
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

/// The batch route's answer: `200` when every hull was already there, `201` when any was inserted.
/// Both are successes; the receipt, not the status, says which hulls are which.
fn roster_answer(answer: Answer) -> Result<(OperationDetail, RosterReceipt), WriteError> {
    if !matches!(answer.status, 200 | 201) {
        return Err(WriteError::from_answer(answer));
    }
    let envelope: RosterEnvelope = serde_json::from_str(&answer.body)
        .map_err(|_| WriteError::new("the batch answer was not the shape we read"))?;
    let receipt = envelope.metadata.ok_or_else(|| {
        WriteError::new("the batch answer carried no receipt: the rows cannot say what was added")
    })?;
    Ok((envelope.data, receipt))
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

/// A refused write, with the fields Minos named. A field map is the only part a form can act on; the
/// page-level sentence is the fallback for a 422 or a transport failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteError {
    pub message: String,
    pub fields: BTreeMap<String, String>,
    /// Names a 409 carried outside `data.errors` (the advance's uncommanded hulls).
    pub details: Vec<String>,
    /// The request may have landed and the answer been lost. Retry re-reads before writing again.
    pub retryable: bool,
}

impl WriteError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            fields: BTreeMap::new(),
            details: Vec::new(),
            retryable: false,
        }
    }

    fn from_failure(failure: Failure) -> Self {
        Self {
            message: failure.message,
            fields: BTreeMap::new(),
            details: Vec::new(),
            retryable: true,
        }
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
        let mut details = Vec::new();
        if let Some(data) = value.get("data") {
            if let Some(array) = data.as_array() {
                for item in array {
                    if let Some(name) = item.as_str() {
                        details.push(name.to_string());
                    } else if let Some(name) = item.get("name").and_then(serde_json::Value::as_str)
                    {
                        details.push(name.to_string());
                    }
                }
            }
            if let Some(array) = data
                .get("uncommanded")
                .and_then(serde_json::Value::as_array)
            {
                for item in array {
                    if let Some(name) = item.as_str() {
                        details.push(name.to_string());
                    }
                }
            }
        }
        Self {
            message,
            fields,
            details,
            retryable: false,
        }
    }
}

impl From<Failure> for WriteError {
    fn from(failure: Failure) -> Self {
        Self::from_failure(failure)
    }
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for WriteError {}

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
        let error = WriteError::from_answer(answer);
        assert_eq!(error.message, "Conflict occurred");
        assert_eq!(
            error.fields.get("code_name").map(String::as_str),
            Some("This value is already in use.")
        );
    }

    #[test]
    fn a_400_keeps_each_request_field_and_a_404_names_the_resource() {
        let answer = Answer::new(
            400,
            r#"{"status_code":400,"message":"Bad request","data":{"errors":{"name":"This field is required.","parent_id":"The parent is not in this operation.","id_commander":"The commander is not on one vertical line."}}}"#
                .to_string(),
        );
        let error = WriteError::from_answer(answer);
        assert_eq!(error.fields.len(), 3);
        assert_eq!(
            error.fields.get("id_commander").map(String::as_str),
            Some("The commander is not on one vertical line.")
        );
        assert_eq!(
            error.fields.get("parent_id").map(String::as_str),
            Some("The parent is not in this operation.")
        );

        let missing = WriteError::from_answer(Answer::new(
            404,
            r#"{"status_code":404,"message":"Not Found","data":null}"#.to_string(),
        ));
        assert_eq!(missing.message, "Not Found");
        assert!(missing.fields.is_empty());
    }

    #[test]
    fn a_409_keeps_the_uncommanded_hulls_and_a_400_keeps_state() {
        let answer = Answer::new(
            409,
            r#"{"status_code":409,"message":"Conflict","data":{"uncommanded":["KRI W","KRI Z"]}}"#
                .to_string(),
        );
        let error = WriteError::from_answer(answer);
        assert_eq!(error.details, vec!["KRI W", "KRI Z"]);

        let answer = Answer::new(
            400,
            r#"{"status_code":400,"message":"Bad request","data":{"errors":{"state":"A state cannot be skipped."}}}"#
                .to_string(),
        );
        let error = WriteError::from_answer(answer);
        assert_eq!(
            error.fields.get("state").map(String::as_str),
            Some("A state cannot be skipped.")
        );
    }

    #[test]
    fn a_batch_answer_reads_201_and_200_and_keeps_the_receipt() {
        let added = Answer::new(
            201,
            r#"{"status_code":201,"message":"Created","data":{"id":1,"name":"Op","code_name":"OP","state":"planning"},"metadata":{"added":[105,106],"already_present":[]}}"#
                .to_string(),
        );
        let (detail, receipt) = roster_answer(added).expect("201 is a success");
        assert_eq!(detail.id, 1);
        assert_eq!(receipt.added, vec![105, 106]);
        assert!(receipt.already_present.is_empty());

        let repeated = Answer::new(
            200,
            r#"{"status_code":200,"message":"OK","data":{"id":1,"name":"Op","code_name":"OP","state":"planning"},"metadata":{"added":[],"already_present":[105]}}"#
                .to_string(),
        );
        let (_, receipt) = roster_answer(repeated).expect("200 is a success");
        assert!(receipt.added.is_empty());
        assert_eq!(receipt.already_present, vec![105]);
    }

    #[test]
    fn a_batch_400_names_units_n_and_writes_nothing() {
        let answer = Answer::new(
            400,
            r#"{"status_code":400,"message":"Bad request","data":{"errors":{"units.1":"This unit does not exist."}}}"#
                .to_string(),
        );
        let error = roster_answer(answer).expect_err("a 400 is a refusal");
        assert_eq!(
            error.fields.get("units.1").map(String::as_str),
            Some("This unit does not exist.")
        );
        assert!(
            !error.retryable,
            "the server answered; that is not a lost answer"
        );
    }

    #[test]
    fn a_batch_answer_without_a_receipt_is_not_an_answer() {
        let answer = Answer::new(
            201,
            r#"{"status_code":201,"message":"Created","data":{"id":1,"name":"Op","code_name":"OP","state":"planning"}}"#
                .to_string(),
        );
        let error = roster_answer(answer).expect_err("the rows need the receipt");
        assert!(error.message.contains("no receipt"));
        assert!(!error.retryable);
    }

    #[test]
    fn a_closure_refusal_keeps_state_or_its_own_sentence() {
        let bad_state = Answer::new(
            400,
            r#"{"status_code":400,"message":"Bad request","data":{"errors":{"state":"A state cannot be skipped."}}}"#
                .to_string(),
        );
        let error = WriteError::from_answer(bad_state);
        assert_eq!(
            error.fields.get("state").map(String::as_str),
            Some("A state cannot be skipped.")
        );
        assert!(!error.retryable);

        let conflict = Answer::new(
            409,
            r#"{"status_code":409,"message":"The operation cannot be closed while a hull is uncommanded.","data":null}"#
                .to_string(),
        );
        let error = WriteError::from_answer(conflict);
        assert!(error.message.contains("cannot be closed"));
        assert!(
            !error.retryable,
            "the server answered; a retry is not the move"
        );
    }

    #[test]
    fn only_a_transport_failure_is_retryable() {
        let transport = WriteError::from(Failure::new("could not reach the deployment"));
        assert!(transport.retryable);
        let refused = WriteError::new("the request was refused (409)");
        assert!(!refused.retryable);
    }

    #[test]
    fn a_422_with_no_data_is_still_a_sentence() {
        let answer = Answer::new(
            422,
            r#"{"status_code":422,"message":"Unprocessable Entity","data":null}"#.to_string(),
        );
        let error = WriteError::from_answer(answer);
        assert!(error.fields.is_empty());
        assert_eq!(error.message, "Unprocessable Entity");
    }
}
