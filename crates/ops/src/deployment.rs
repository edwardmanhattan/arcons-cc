//! **Where the operations app sends, and who it says it is** — resolved the way the desk resolves it.
//!
//! The same `$XDG_CONFIG_HOME/arcons-cc/config.toml` and the same credential reader (mode `0600` or
//! refused) as the wall and the desk. What is different is the account: the ops app holds the CMS
//! actions `/system/operations` needs, not the wall's read-only feed credential and not the desk's
//! `report_as`. The file is named in `config.toml` (`ops-credentials.toml`), or by `--credentials`
//! for one run.
//!
//! Nothing here prints a secret (`INV-08`), and a refusal names a path and a mode, never a value.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use arcons_cc::config::credential::Refused as CredentialRefused;
use arcons_cc::minos::{Credential, Minos, Secret};

use crate::identity;

static CREDENTIAL_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// `--credentials PATH`: one run's credential file, overriding the config and the environment.
pub fn set_credential_override(path: PathBuf) {
    let _ = CREDENTIAL_OVERRIDE.set(path);
}

/// Why the app cannot say where to send or who it is. Each sentence is an instruction.
#[derive(Debug)]
pub enum Refused {
    /// No `MINOS_BASE_URL` and no `minos_url` in the config file.
    NoDeployment { config: PathBuf },
    /// The credential file is missing, world-readable, or unreadable — the wall's own refusals.
    Credential(CredentialRefused),
    /// A `MINOS_IDENTIFIER` without a `MINOS_PASSWORD` (or the other way round).
    HalfCredential,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDeployment { config } => write!(
                f,
                "no deployment: set MINOS_BASE_URL or minos_url in {}",
                config.display()
            ),
            Self::Credential(refused) => refused.fmt(f),
            Self::HalfCredential => f.write_str(
                "half a credential: set both MINOS_IDENTIFIER and MINOS_PASSWORD, or neither",
            ),
        }
    }
}

impl std::error::Error for Refused {}

/// The deployment and the credential the app talks with.
pub struct Deployment {
    pub minos: Minos,
}

/// The base is printable; the credential is not.
impl std::fmt::Debug for Deployment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deployment")
            .field("base", &self.minos.base_url())
            .finish_non_exhaustive()
    }
}

impl Deployment {
    /// Resolve from this process's environment and this installation's config directory.
    pub fn load() -> Result<Self, Refused> {
        let dir = identity::config_dir().ok_or_else(|| Refused::NoDeployment {
            config: PathBuf::from("$XDG_CONFIG_HOME/arcons-cc/config.toml"),
        })?;
        Self::resolve(|name| std::env::var(name).ok(), &dir)
    }

    /// The resolution itself, with the environment passed in so it can be tested without touching this
    /// process's. The order is `--credentials`, then environment, then file; the deployment keeps the
    /// desk's rule that the environment wins over the file.
    pub fn resolve(env: impl Fn(&str) -> Option<String>, dir: &Path) -> Result<Self, Refused> {
        let config = dir.join("config.toml");
        let file = arcons_cc::config::file::File::read(&config).unwrap_or_default();
        let base = env("MINOS_BASE_URL")
            .or(file.minos_url.clone())
            .ok_or_else(|| Refused::NoDeployment {
                config: config.clone(),
            })?;

        let credential = if let Some(path) = CREDENTIAL_OVERRIDE.get() {
            arcons_cc::config::credential::read(path).map_err(Refused::Credential)?
        } else if let Some(identifier) = env("MINOS_IDENTIFIER") {
            let password = env("MINOS_PASSWORD").ok_or(Refused::HalfCredential)?;
            Credential::Password {
                identifier,
                password: Secret::new(password),
            }
        } else if let Some(token) = env("MINOS_REFRESH_TOKEN") {
            Credential::RefreshToken(Secret::new(token))
        } else {
            // Not the wall's `credentials` key: that names the wall's (or the desk's) secret, and one
            // config must be able to serve three clients. The ops file has its own name.
            let path = dir.join("ops-credentials.toml");
            arcons_cc::config::credential::read(&path).map_err(Refused::Credential)?
        };

        Ok(Self {
            minos: Minos::new(base, credential),
        })
    }
}
