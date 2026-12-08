//! **The batch add** — the fleet sheet's model, and the per-row answer a batch cannot avoid.
//!
//! The roster add is **one** call: `POST /operations/{id}/units` takes every hull id, collapses
//! duplicates, and answers `metadata.added` / `metadata.already_present`. Placement is not one call:
//! each hull needs a slot (`POST .../nodes`, no `id_commander`) and a placement
//! (`PUT .../nodes/{node_id}/unit`), and either can fail alone. The two phases therefore have two
//! result models: the receipt says what the roster did, and a [`BatchRow`] per selected hull says what
//! the placement did — or did not, and why.
//!
//! A transport failure is **not** a refusal. The request may have landed and the answer been lost, so
//! the row is [`PlacementResult::Unconfirmed`] with Retry; Retry re-reads the operation first and never
//! repeats the roster add.

use crate::editor;
use crate::http::{Failure, WriteError};
use crate::wire::{
    CreateNode, FleetUnit, OperationDetail, OperationNodeSummary, OperationUnitSummary,
    RosterReceipt,
};

/// The batch route's limit. The client refuses the 501st selection rather than letting the server
/// answer a sentence the operator could have been told sooner.
pub const MAX_SELECTED: usize = 500;

/// The fleet list's page size. The sheet pages through the CMS register, one page at a time; it does
/// not walk the whole catalogue the way the wall's register read does.
pub const PAGE_SIZE: u32 = 25;

/// One `GET /units` question. The filters are the API's own query parameters — `id_service_branch`
/// and `id_unit_class` — never a filter over the page already in hand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FleetQuery {
    pub search: String,
    pub branch: Option<i64>,
    pub class: Option<i64>,
    /// One-based, as the route's `page_number` is.
    pub page: u32,
}

impl FleetQuery {
    /// The pairs the client sends, in the contract's order. An empty search is **absent**: sending
    /// `search=` is a different question from not asking one.
    pub fn params(&self) -> Vec<(&'static str, String)> {
        let mut params = vec![
            ("page_size", PAGE_SIZE.to_string()),
            ("page_number", self.page.max(1).to_string()),
        ];
        let search = self.search.trim();
        if !search.is_empty() {
            params.push(("search", search.to_string()));
        }
        if let Some(branch) = self.branch {
            params.push(("id_service_branch", branch.to_string()));
        }
        if let Some(class) = self.class {
            params.push(("id_unit_class", class.to_string()));
        }
        params
    }
}

/// One page of the fleet: the CMS rows and the pagination block that lets the sheet page.
#[derive(Debug, Clone, PartialEq)]
pub struct FleetPage {
    pub units: Vec<FleetUnit>,
    pub pagination: crate::wire::Pagination,
}

/// A selection by unit id. Unique by construction, so the batch body cannot carry a duplicate; the
/// order is the operator's, which is the order the results are read in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    ids: Vec<i64>,
}

impl Selection {
    pub fn from_ids(ids: impl IntoIterator<Item = i64>) -> Self {
        let mut selection = Self::default();
        for id in ids {
            if selection.ids.len() >= MAX_SELECTED {
                break;
            }
            if !selection.ids.contains(&id) {
                selection.ids.push(id);
            }
        }
        selection
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn contains(&self, id: i64) -> bool {
        self.ids.contains(&id)
    }

    pub fn ids(&self) -> &[i64] {
        &self.ids
    }

    /// Check or uncheck one hull. The cap refuses only the **addition**; unchecking is always allowed.
    pub fn toggle(&mut self, id: i64) -> Result<(), String> {
        if let Some(index) = self.ids.iter().position(|selected| *selected == id) {
            self.ids.remove(index);
            return Ok(());
        }
        if self.ids.len() >= MAX_SELECTED {
            return Err(format!(
                "A batch is at most {MAX_SELECTED} hulls; uncheck one to add another."
            ));
        }
        self.ids.push(id);
        Ok(())
    }

    pub fn clear(&mut self) {
        self.ids.clear();
    }
}

/// A hull as the run needs it: its id and the name its new slot takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedUnit {
    pub id_unit: i64,
    pub name: String,
}

impl From<&FleetUnit> for PlannedUnit {
    fn from(unit: &FleetUnit) -> Self {
        Self {
            id_unit: unit.id,
            name: unit.name.clone(),
        }
    }
}

/// Where the batch puts the hulls after the roster add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// The roster and no more. An unplaced hull is a valid state.
    RosterOnly,
    /// One child slot per hull under this post (a node with a commander and no hull).
    UnderPost { node: i64, name: String },
}

impl Destination {
    pub fn post(&self) -> Option<i64> {
        match self {
            Destination::RosterOnly => None,
            Destination::UnderPost { node, .. } => Some(*node),
        }
    }
}

/// What happened to one hull's placement. [`NotAttempted`](PlacementResult::NotAttempted) is the
/// roster-only answer, not a failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementResult {
    NotAttempted,
    Placed {
        post: String,
    },
    NotPlaced {
        reason: String,
    },
    /// The hull was already in the tree when its turn came, or the refusal was a conflict and the
    /// re-read found it. Show selects that node; a conflict is never Retry.
    AlreadyInTree {
        post: Option<String>,
        node: i64,
    },
    /// A transport failure: the request may or may not have landed. Retry re-reads first.
    Unconfirmed {
        reason: String,
        /// The slot created before the failed placement, when there was one, so Retry fills it
        /// rather than creating a second.
        node: Option<i64>,
    },
}

/// One selected hull's own sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchRow {
    pub id_unit: i64,
    pub name: String,
    /// Whether the roster receipt says this hull was inserted; `false` is `already_present`.
    pub added: bool,
    pub result: PlacementResult,
}

impl BatchRow {
    pub fn label(&self) -> String {
        let prefix = if self.added {
            "Added"
        } else {
            "Already on roster"
        };
        match &self.result {
            PlacementResult::NotAttempted => prefix.to_string(),
            PlacementResult::Placed { post } => format!("{prefix} · Placed under {post}"),
            PlacementResult::NotPlaced { reason } => {
                format!("{prefix} · Not placed — {reason}")
            }
            PlacementResult::AlreadyInTree { post, .. } => match post {
                Some(post) => format!("Not placed — already in the tree under {post}"),
                None => "Not placed — already in the tree".to_string(),
            },
            PlacementResult::Unconfirmed { reason, .. } => {
                format!("{prefix} · Not confirmed — {reason}")
            }
        }
    }

    /// The node Show selects, when the hull is already in the tree.
    pub fn show_node(&self) -> Option<i64> {
        match &self.result {
            PlacementResult::AlreadyInTree { node, .. } => Some(*node),
            _ => None,
        }
    }

    pub fn can_retry(&self) -> bool {
        matches!(self.result, PlacementResult::Unconfirmed { .. })
    }

    /// The slot Retry fills, when the failed placement left one behind.
    pub fn retry_node(&self) -> Option<i64> {
        match &self.result {
            PlacementResult::Unconfirmed { node, .. } => *node,
            _ => None,
        }
    }
}

/// The result list's counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub added: usize,
    pub already_present: usize,
    pub placed: usize,
    pub not_placed: usize,
}

impl Summary {
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.added > 0 {
            parts.push(format!("{} added", self.added));
        }
        if self.already_present > 0 {
            parts.push(format!("{} already on the roster", self.already_present));
        }
        if self.placed > 0 {
            parts.push(format!("{} placed", self.placed));
        }
        if self.not_placed > 0 {
            parts.push(format!("{} not placed", self.not_placed));
        }
        if parts.is_empty() {
            "Nothing selected".to_string()
        } else {
            parts.join(" · ")
        }
    }
}

/// Read the summary off the rows.
pub fn summary(rows: &[BatchRow]) -> Summary {
    Summary {
        added: rows.iter().filter(|row| row.added).count(),
        already_present: rows.iter().filter(|row| !row.added).count(),
        placed: rows
            .iter()
            .filter(|row| matches!(row.result, PlacementResult::Placed { .. }))
            .count(),
        not_placed: rows
            .iter()
            .filter(|row| {
                matches!(
                    row.result,
                    PlacementResult::NotPlaced { .. } | PlacementResult::Unconfirmed { .. }
                )
            })
            .count(),
    }
}

/// Turn the receipt and the placement answers into one row per selected hull, in selection order.
/// The receipt is authoritative: a hull the server names in neither list is still shown as
/// `Already on roster`, because the route is idempotent and `added` is the claim of insertion.
pub fn rows(
    selected: &[PlannedUnit],
    receipt: &RosterReceipt,
    placements: &[(i64, PlacementResult)],
) -> Vec<BatchRow> {
    selected
        .iter()
        .map(|unit| {
            let result = placements
                .iter()
                .find(|(id, _)| *id == unit.id_unit)
                .map(|(_, result)| result.clone())
                .unwrap_or(PlacementResult::NotAttempted);
            BatchRow {
                id_unit: unit.id_unit,
                name: unit.name.clone(),
                added: receipt.added.contains(&unit.id_unit),
                result,
            }
        })
        .collect()
}

/// Whether a hull is already on the detail's roster.
pub fn on_roster(detail: &OperationDetail, id_unit: i64) -> bool {
    detail.units.iter().any(|unit| unit.id_unit == id_unit)
}

/// The destination posts: nodes with a commander and no hull. A hull slot is not a post, and a post
/// with no commander cannot give a slot its commander.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostChoice {
    pub node: i64,
    pub name: String,
}

pub fn posts(detail: &OperationDetail) -> Vec<PostChoice> {
    let mut posts = Vec::new();
    fn walk(nodes: &[OperationNodeSummary], posts: &mut Vec<PostChoice>) {
        for node in nodes {
            if node.id_commander.is_some() && node.id_unit.is_none() {
                posts.push(PostChoice {
                    node: node.id,
                    name: node.name.clone(),
                });
            }
            walk(&node.children, posts);
        }
    }
    walk(&detail.nodes, &mut posts);
    posts
}

/// The name of the post a node sits under, nearest first. A node that is itself a post answers its
/// own name.
pub fn post_name(detail: &OperationDetail, node: i64) -> Option<String> {
    fn walk(nodes: &[OperationNodeSummary], node: i64, trailing: Option<&str>) -> Option<String> {
        for entry in nodes {
            let trailing = if entry.id_commander.is_some() && entry.id_unit.is_none() {
                Some(entry.name.as_str())
            } else {
                trailing
            };
            if entry.id == node {
                return trailing.map(str::to_string);
            }
            if let Some(found) = walk(&entry.children, node, trailing) {
                return Some(found);
            }
        }
        None
    }
    walk(&detail.nodes, node, None)
}

/// The newest slot under `parent` with this name and no hull. After a create, the answer's whole
/// operation is the only place the new node id exists; the highest id among the matches is the one
/// the server just made.
pub fn newest_slot(nodes: &[OperationNodeSummary], parent: i64, name: &str) -> Option<i64> {
    let mut found = None;
    fn walk(nodes: &[OperationNodeSummary], parent: i64, name: &str, found: &mut Option<i64>) {
        for node in nodes {
            if node.parent_id == Some(parent) && node.id_unit.is_none() && node.name == name {
                *found = Some(found.map_or(node.id, |id| id.max(node.id)));
            }
            walk(&node.children, parent, name, found);
        }
    }
    walk(nodes, parent, name, &mut found);
    found
}

/// What Retry must do after it has re-read the operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetryStep {
    /// Someone else placed it; Show instead of writing.
    AlreadyInTree { node: i64 },
    /// Fill the slot the failed placement left behind, or make a new one.
    Place { node: Option<i64> },
    /// The roster add is never repeated: a hull the re-read does not show is not ours to place.
    NotOnRoster,
}

/// Read the retry step from the fresh detail. The created slot is used only if it is still an empty
/// slot; a slot that now holds a hull means the placement landed after all.
pub fn retry_step(detail: &OperationDetail, unit: i64, created: Option<i64>) -> RetryStep {
    if let Some(node) = editor::find_unit(&detail.nodes, unit) {
        return RetryStep::AlreadyInTree { node: node.id };
    }
    if !on_roster(detail, unit) {
        return RetryStep::NotOnRoster;
    }
    let slot = created.filter(|id| {
        editor::find(&detail.nodes, *id)
            .is_some_and(|node| node.id_unit.is_none() && node.children.is_empty())
    });
    RetryStep::Place { node: slot }
}

/// The calls a batch makes. `Client` is the real one; the proof's fake records the sequence, so the
/// N placements and the re-read before a retry are testable without a deployment.
pub trait BatchClient {
    fn add_units(
        &mut self,
        operation: i64,
        units: &[i64],
    ) -> Result<(OperationDetail, RosterReceipt), WriteError>;
    fn create_node(
        &mut self,
        operation: i64,
        body: &CreateNode,
    ) -> Result<OperationDetail, WriteError>;
    fn place_unit(
        &mut self,
        operation: i64,
        node: i64,
        unit: i64,
    ) -> Result<OperationDetail, WriteError>;
    fn operation(&mut self, id: i64) -> Result<OperationDetail, Failure>;
}

impl BatchClient for crate::http::Client {
    fn add_units(
        &mut self,
        operation: i64,
        units: &[i64],
    ) -> Result<(OperationDetail, RosterReceipt), WriteError> {
        self.add_units(operation, units)
    }

    fn create_node(
        &mut self,
        operation: i64,
        body: &CreateNode,
    ) -> Result<OperationDetail, WriteError> {
        self.create_node(operation, body)
    }

    fn place_unit(
        &mut self,
        operation: i64,
        node: i64,
        unit: i64,
    ) -> Result<OperationDetail, WriteError> {
        self.place_unit(operation, node, unit)
    }

    fn operation(&mut self, id: i64) -> Result<OperationDetail, Failure> {
        self.operation(id)
    }
}

/// One batch's whole answer: the operation after the last successful write, the roster receipt, and
/// each hull's placement result.
#[derive(Debug, Clone)]
pub struct BatchRun {
    pub detail: OperationDetail,
    pub receipt: RosterReceipt,
    pub placements: Vec<(i64, PlacementResult)>,
}

/// Add the hulls in one call, then place each under the destination post. The roster add failing is
/// the whole run failing; a placement failing is that row's own answer.
pub fn run(
    client: &mut impl BatchClient,
    detail: &OperationDetail,
    selected: &[PlannedUnit],
    destination: &Destination,
) -> Result<BatchRun, WriteError> {
    let ids = selected.iter().map(|unit| unit.id_unit).collect::<Vec<_>>();
    let (mut detail, receipt) = client.add_units(detail.id, &ids)?;
    let mut placements = Vec::with_capacity(selected.len());

    if let Destination::UnderPost { node: post, name } = destination {
        for unit in selected {
            if let Some(existing) = editor::find_unit(&detail.nodes, unit.id_unit) {
                placements.push((
                    unit.id_unit,
                    PlacementResult::AlreadyInTree {
                        post: post_name(&detail, existing.id),
                        node: existing.id,
                    },
                ));
                continue;
            }
            let created = match client.create_node(
                detail.id,
                &CreateNode {
                    name: unit.name.clone(),
                    parent_id: Some(*post),
                    ..CreateNode::default()
                },
            ) {
                Ok(answer) => {
                    detail = answer;
                    newest_slot(&detail.nodes, *post, &unit.name)
                }
                Err(error) => {
                    placements.push((unit.id_unit, failed(&error)));
                    continue;
                }
            };
            let Some(created) = created else {
                placements.push((
                    unit.id_unit,
                    PlacementResult::NotPlaced {
                        reason: "the post did not answer with its new slot".to_string(),
                    },
                ));
                continue;
            };
            match client.place_unit(detail.id, created, unit.id_unit) {
                Ok(answer) => {
                    detail = answer;
                    placements.push((unit.id_unit, PlacementResult::Placed { post: name.clone() }));
                }
                Err(error) => {
                    let result = if error.retryable {
                        PlacementResult::Unconfirmed {
                            reason: error.message,
                            node: Some(created),
                        }
                    } else {
                        // A refusal may be the tree's existing claim on the hull; the re-read names
                        // the post Show should select.
                        if let Ok(fresh) = client.operation(detail.id) {
                            detail = fresh;
                        }
                        match editor::find_unit(&detail.nodes, unit.id_unit) {
                            Some(node) => PlacementResult::AlreadyInTree {
                                post: post_name(&detail, node.id),
                                node: node.id,
                            },
                            None => PlacementResult::NotPlaced {
                                reason: error.message,
                            },
                        }
                    };
                    placements.push((unit.id_unit, result));
                }
            }
        }
    }

    Ok(BatchRun {
        detail,
        receipt,
        placements,
    })
}

/// One retried placement's answer.
#[derive(Debug, Clone)]
pub struct RetryRun {
    pub detail: OperationDetail,
    pub unit: i64,
    pub result: PlacementResult,
}

/// Retry one unconfirmed placement: **re-read first**, then fill the slot or make one. The roster add
/// is never repeated; a hull missing from the roster is not placed.
pub fn retry(
    client: &mut impl BatchClient,
    operation: i64,
    unit: &PlannedUnit,
    destination: &Destination,
    created: Option<i64>,
) -> Result<RetryRun, WriteError> {
    let mut detail = client.operation(operation).map_err(WriteError::from)?;
    let result = match retry_step(&detail, unit.id_unit, created) {
        RetryStep::AlreadyInTree { node } => PlacementResult::AlreadyInTree {
            post: post_name(&detail, node),
            node,
        },
        RetryStep::NotOnRoster => PlacementResult::NotPlaced {
            reason: "the hull is not on the roster; the roster add is not repeated".to_string(),
        },
        RetryStep::Place { node } => {
            let post = destination.post();
            let Some(post) = post else {
                return Ok(RetryRun {
                    detail,
                    unit: unit.id_unit,
                    result: PlacementResult::NotPlaced {
                        reason: "there is no post to place it under".to_string(),
                    },
                });
            };
            // A lost create answer leaves no node id in the row; the re-read may still show the
            // empty slot it made, so Retry fills that instead of making a second.
            let node = node.or_else(|| newest_slot(&detail.nodes, post, &unit.name));
            let name = match destination {
                Destination::UnderPost { name, .. } => name.clone(),
                Destination::RosterOnly => String::new(),
            };
            let slot = match node {
                Some(slot) => Some(slot),
                None => match client.create_node(
                    operation,
                    &CreateNode {
                        name: unit.name.clone(),
                        parent_id: Some(post),
                        ..CreateNode::default()
                    },
                ) {
                    Ok(answer) => {
                        detail = answer;
                        newest_slot(&detail.nodes, post, &unit.name)
                    }
                    Err(error) => {
                        return Ok(RetryRun {
                            detail,
                            unit: unit.id_unit,
                            result: failed(&error),
                        });
                    }
                },
            };
            let Some(slot) = slot else {
                return Ok(RetryRun {
                    detail,
                    unit: unit.id_unit,
                    result: PlacementResult::NotPlaced {
                        reason: "the post did not answer with its new slot".to_string(),
                    },
                });
            };
            match client.place_unit(operation, slot, unit.id_unit) {
                Ok(answer) => {
                    detail = answer;
                    PlacementResult::Placed { post: name }
                }
                Err(error) if error.retryable => PlacementResult::Unconfirmed {
                    reason: error.message,
                    node: Some(slot),
                },
                Err(error) => failed(&error),
            }
        }
    };
    Ok(RetryRun {
        detail,
        unit: unit.id_unit,
        result,
    })
}

/// A refused write as a row's result: a transport failure is unconfirmed (Retry), a server refusal
/// is a sentence the operator can read (not a retry).
fn failed(error: &WriteError) -> PlacementResult {
    if error.retryable {
        PlacementResult::Unconfirmed {
            reason: error.message.clone(),
            node: None,
        }
    } else {
        PlacementResult::NotPlaced {
            reason: error.message.clone(),
        }
    }
}

/// The rows of a detail's roster as planned units, for a test or a scene that already has the answer.
pub fn planned(detail: &OperationDetail) -> Vec<PlannedUnit> {
    detail
        .units
        .iter()
        .map(|unit: &OperationUnitSummary| PlannedUnit {
            id_unit: unit.id_unit,
            name: unit.name.clone(),
        })
        .collect()
}
