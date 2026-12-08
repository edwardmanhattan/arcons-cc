//! Arcons Operations — the CMS side of Minos `/system/operations`.
//!
//! The wall draws and the desk reports fixes; this app plans an operation: its register, its brief,
//! its chain of command, its force and its readiness. It has its own credential because the wall's
//! account must stay read-only (ADR-0002) and the desk's is the fix relay (ADR-0009). ADR-0010 records
//! why this is a third binary rather than a screen in either.
//!
//! The register, the brief, the chain editor with its named structure writes, the commander picker,
//! readiness, the batch and the read-only execution surface are here.

pub mod batch;
pub mod brief;
pub mod deployment;
pub mod editor;
pub mod execution;
pub mod http;
pub mod identity;
pub mod readiness;
pub mod register;
pub mod scene;
pub mod ui;
pub mod wire;
