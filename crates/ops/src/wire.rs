//! The operations wire, as the contract describes it.
//!
//! The source is `docs/minos-backend-postman.json` (the `operations` and `operation-types` folders);
//! the pinned OpenAPI does not carry them yet. The fields here are the ones the register and the
//! editor read and write, and absent optional fields are `Option`, never defaults — a missing `time_end` is a window still being
//! planned, not the epoch, and a missing `id_service_branch` is a joint operation, not a branch zero.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// The one envelope every response uses. `data` is the typed answer on a success; a failure is an
/// HTTP status the client turns into a sentence before it parses.
#[derive(Debug, Clone, Deserialize)]
pub struct Envelope<T> {
    pub status_code: u16,
    pub message: String,
    pub data: T,
}

/// The pagination block of a list response. `has_next_page` is the sheet's condition; `total_pages`
/// is the sentence the operator reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Pagination {
    pub total_records: u64,
    pub total_pages: u32,
    pub page_size: u32,
    pub current_page: u32,
    pub has_next_page: bool,
    #[serde(default)]
    pub has_previous_page: bool,
}

/// A list envelope: the rows and the pagination block that describes the page they came from. A
/// missing block is not a default page; the caller refuses it.
#[derive(Debug, Clone, Deserialize)]
pub struct PagedEnvelope<T> {
    pub status_code: u16,
    pub message: String,
    pub data: T,
    #[serde(default)]
    pub metadata: Option<Pagination>,
}

/// `GET /units` — one row of the CMS fleet register. Only the fields the sheet draws are modelled;
/// the route's specification, photograph and measurements are not this screen's question.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FleetUnit {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub hull_number: Option<String>,
    #[serde(default)]
    pub unit_class: Option<UnitClassRef>,
    #[serde(default)]
    pub service_branch: Option<HelperRow>,
}

impl FleetUnit {
    /// The hull number as the sheet draws it: a dash when the CMS has none, never a blank.
    pub fn hull_label(&self) -> String {
        self.hull_number.clone().unwrap_or_else(|| "—".to_string())
    }

    /// The class and the branch, the two columns the operator filters by. A missing part is absent,
    /// not an empty string.
    pub fn class_branch_label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(class) = &self.unit_class {
            parts.push(class.name.clone());
        }
        if let Some(branch) = &self.service_branch {
            parts.push(branch.name.clone());
        }
        if parts.is_empty() {
            "No class or branch".to_string()
        } else {
            parts.join(" · ")
        }
    }
}

/// One unit class, as the fleet filter and the fleet row name it. The list carries the full class;
/// the sheet needs its identity and its name.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UnitClassRef {
    pub id: i64,
    pub name: String,
}

/// `POST /operations/{id}/units` — the receipt the rows read. `added` is an insertion claim;
/// `already_present` is arithmetic, not a failure. The route is idempotent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct RosterReceipt {
    #[serde(default)]
    pub added: Vec<i64>,
    #[serde(default)]
    pub already_present: Vec<i64>,
}

/// The batch answer: the whole operation **and** the receipt. `data` is the operation; the receipt is
/// the envelope's `metadata`, which is why this route cannot use the ordinary [`Envelope`].
#[derive(Debug, Clone, Deserialize)]
pub struct RosterEnvelope {
    pub status_code: u16,
    pub message: String,
    pub data: OperationDetail,
    #[serde(default)]
    pub metadata: Option<RosterReceipt>,
}

/// `GET /operations` — a live operation, without its tree or roster.
#[derive(Debug, Clone, Deserialize)]
pub struct OperationSummary {
    pub id: i64,
    pub name: String,
    pub code_name: String,
    pub id_operation_type: i64,
    pub operation_type_name: String,
    pub state: String,
    #[serde(default)]
    pub id_service_branch: Option<i64>,
    #[serde(default)]
    pub map_tag: Option<String>,
    #[serde(default)]
    pub time_start: Option<String>,
    #[serde(default)]
    pub time_end: Option<String>,
}

/// `GET /operations/{id}` — identity, the roster and the organisation forest. Fields no screen
/// reads yet are ignored, as the server adds them without ceremony.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OperationDetail {
    pub id: i64,
    pub name: String,
    pub code_name: String,
    pub state: String,
    #[serde(default)]
    pub id_operation_type: Option<i64>,
    #[serde(default)]
    pub operation_type_name: Option<String>,
    #[serde(default)]
    pub id_service_branch: Option<i64>,
    #[serde(default)]
    pub map_tag: Option<String>,
    #[serde(default)]
    pub time_start: Option<String>,
    #[serde(default)]
    pub time_end: Option<String>,
    #[serde(default)]
    pub units: Vec<OperationUnitSummary>,
    #[serde(default)]
    pub nodes: Vec<OperationNodeSummary>,
}

/// One hull on the roster. It carries no commander: the readiness ticket reads that from
/// `GET /units/{id}/commander`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OperationUnitSummary {
    pub id_unit: i64,
    pub name: String,
    #[serde(default)]
    pub hull_number: Option<String>,
}

/// One node of the organisation tree. `children` is always an array on the wire; a leaf's may be
/// omitted by a tolerant fixture, so the type defaults it to empty. Every other optional field is
/// an **absence**, not a default: a vacant post has no commander, a post with no hull has no
/// `id_unit`, and an absent `echelon_rank` is not rank zero.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OperationNodeSummary {
    pub id: i64,
    #[serde(default)]
    pub parent_id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub id_unit_hierarchy: Option<i64>,
    #[serde(default)]
    pub position_title: Option<String>,
    #[serde(default)]
    pub echelon_name: Option<String>,
    #[serde(default)]
    pub echelon_rank: Option<i32>,
    #[serde(default)]
    pub id_unit: Option<i64>,
    #[serde(default)]
    pub unit_name: Option<String>,
    #[serde(default)]
    pub hull_number: Option<String>,
    #[serde(default)]
    pub id_commander: Option<i64>,
    #[serde(default)]
    pub commander_name: Option<String>,
    #[serde(default)]
    pub children: Vec<OperationNodeSummary>,
}

/// `POST /operations/{id}/nodes` — the keys a new node sets. A post sends `id_commander`; a hull
/// slot omits it; a root omits `parent_id`. `skip_serializing_if` keeps an unset key **absent**,
/// because an explicit `null` is a different statement.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateNode {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_unit_hierarchy: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_commander: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `PATCH /operations/{id}/nodes/{node_id}` — this ticket sends name, icon and note, never a
/// commander. The commander has its own route, which ticket 5 owns.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchNode {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `PATCH /operations/{id}/nodes/{node_id}` with the commander alone. The contract's prose gives the
/// commander its own route but its body carries `id_commander`; ticket 5 sends the body key. There is
/// no clear: this type cannot spell `null`.
#[derive(Debug, Clone, Serialize)]
pub struct NodeCommander {
    pub id_commander: i64,
}

/// `PUT /operations/{id}/nodes/{node_id}/parent`.
#[derive(Debug, Clone, Serialize)]
pub struct NodeParent {
    pub parent_id: i64,
}

/// `PUT /operations/{id}/nodes/{node_id}/unit`.
#[derive(Debug, Clone, Serialize)]
pub struct NodeUnit {
    pub id_unit: i64,
}

/// `POST`/`DELETE /operations/{id}/units`.
#[derive(Debug, Clone, Serialize)]
pub struct RosterUnits {
    pub units: Vec<i64>,
}

/// `GET /units/{id}/commander` — every assignment, newest first. The current one is the entry with
/// no `to_at`; an empty list is a hull that has never been commanded.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UnitCommander {
    pub id_unit: i64,
    pub id_user: i64,
    pub user_name: String,
    #[serde(default)]
    pub from_at: Option<String>,
    #[serde(default)]
    pub assigned_by: Option<i64>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub to_at: Option<String>,
}

/// `PUT /units/{id}/commander` — one assignment in force.
#[derive(Debug, Clone, Serialize)]
pub struct UnitCommanderAssignment {
    pub id_user: i64,
    pub note: String,
}

/// `POST /operations/{id}/state` — one rung. The server decides whether the move is allowed.
#[derive(Debug, Clone, Serialize)]
pub struct OperationState {
    pub state: String,
}

/// `GET /users` — the people a commander select offers. Only the fields the select reads are
/// modelled; the contract sends a full account and unknown keys are ignored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UserSummary {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub pangkat: Option<String>,
    #[serde(default)]
    pub jabatan: Option<String>,
    #[serde(default)]
    pub nrp: Option<String>,
}

/// `GET /operation-types` — the seven seeded joint types. A lookup, so the client does not hardcode
/// the list; `is_joint` is the field the create form reads.
#[derive(Debug, Clone, Deserialize)]
pub struct OperationType {
    pub id: i64,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub id_name: Option<String>,
    pub is_joint: bool,
    #[serde(default)]
    pub is_system: Option<bool>,
}

/// `GET /helpers` — every lookup table keyed by table name. The register uses `service_branches` to
/// name a branch; a table that is empty is `[]`, never `null`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Helpers {
    #[serde(default)]
    pub helpers: HashMap<String, Vec<HelperRow>>,
}

/// One row of a lookup table. `id_name` is the Indonesian label, not an identifier.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HelperRow {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub id_name: Option<String>,
}

impl Helpers {
    /// The service branches, in the vocabulary's order. Empty when the table is absent.
    pub fn service_branches(&self) -> &[HelperRow] {
        self.helpers
            .get("service_branches")
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The service branch name for an id, if the table is present.
    pub fn service_branch(&self, id: i64) -> Option<&str> {
        self.service_branches()
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.name.as_str())
    }
}

/// `GET /viewpoint` — where the map opens. Both coordinates are absent together when the deployment
/// has not chosen a view; that is a real state, not `0, 0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Viewpoint {
    #[serde(default)]
    pub latitude: Option<f64>,
    #[serde(default)]
    pub longitude: Option<f64>,
}

/// `POST /operations` — only the keys the operator set. A joint operation omits `id_service_branch`
/// entirely; it is not sent as `null`, which is a different statement.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateOperation {
    pub name: String,
    pub code_name: String,
    pub id_operation_type: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_service_branch: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewpoint: Option<Viewpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_end: Option<String>,
}
