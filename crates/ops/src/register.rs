//! The register's model: the rows, the branch label, the placed/rostered count, and the filters.
//!
//! The API's list carries no force counts and no commander, so the register reads each live
//! operation's detail once for `placed / rostered`. That is N+1 until Minos offers an aggregate (the
//! epic's open question 2), and the code says so rather than hiding it behind a "loading" that never
//! ends.

use std::collections::HashSet;

use crate::http::{Client, Failure};
use crate::wire::{
    Helpers, OperationDetail, OperationNodeSummary, OperationSummary, OperationType, Viewpoint,
};

/// One row of the register. `placed` is `None` when the detail could not be read; the cell draws a
/// dash rather than "0 / 0", because a failed read is not an empty operation.
#[derive(Debug, Clone)]
pub struct RegisterRow {
    pub summary: OperationSummary,
    pub branch: String,
    pub placed: Option<(usize, usize)>,
    /// Hulls with no current commander, or `None` when the readiness read failed.
    pub blocking: Option<usize>,
}

impl RegisterRow {
    /// `placed / rostered` in the register's words. `None` is a dash.
    pub fn placed_label(&self) -> String {
        match self.placed {
            Some((placed, rostered)) => format!("{placed} / {rostered}"),
            None => "—".to_string(),
        }
    }

    /// The readiness column: `Ready`, `3 to fix`, or a dash when it could not be read. The list has
    /// no counts of its own; this comes from the same cache the readiness panel uses.
    pub fn readiness_label(&self) -> String {
        match self.blocking {
            Some(0) => "Ready".to_string(),
            Some(count) => format!("{count} to fix"),
            None => "—".to_string(),
        }
    }

    /// The window, or a dash for the end that is still being planned.
    pub fn window_label(&self) -> String {
        match (&self.summary.time_start, &self.summary.time_end) {
            (Some(start), Some(end)) => format!("{}–{}", short_date(start), short_date(end)),
            (Some(start), None) => format!("{}–", short_date(start)),
            (None, Some(end)) => format!("–{}", short_date(end)),
            (None, None) => "—".to_string(),
        }
    }
}

/// A date from an ISO timestamp: `2026-12-03T11:00:00+07:00` becomes `03 Dec 2026`. It is display
/// only; the wire value stays the string the server sent, and an unparsable value is shown whole.
fn short_date(stamp: &str) -> String {
    let date = stamp.split('T').next().unwrap_or(stamp);
    let mut parts = date.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return stamp.to_string();
    };
    let month = match month {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "May",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Aug",
        "09" => "Sep",
        "10" => "Oct",
        "11" => "Nov",
        "12" => "Dec",
        _ => return stamp.to_string(),
    };
    format!("{day} {month} {year}")
}

/// How many rostered hulls are in the tree: every node with an `id_unit`, counted once, at any depth.
pub fn count_placed(nodes: &[OperationNodeSummary]) -> usize {
    fn walk(nodes: &[OperationNodeSummary], seen: &mut HashSet<i64>) {
        for node in nodes {
            if let Some(id_unit) = node.id_unit {
                seen.insert(id_unit);
            }
            walk(&node.children, seen);
        }
    }
    let mut seen = HashSet::new();
    walk(nodes, &mut seen);
    seen.len()
}

/// The register's branch label. A joint operation has no service branch; a specialised one names it.
/// A missing helper row falls back to the id rather than to "Joint", because the latter would lie.
pub fn branch_name(summary: &OperationSummary, helpers: &Helpers) -> String {
    match summary.id_service_branch {
        None => "Joint".to_string(),
        Some(id) => helpers
            .service_branch(id)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Branch {id}")),
    }
}

/// The register's filters, applied to the loaded rows. Search reads the name and code name; the state
/// and branch are exact; `All states` and `All branches` are the unfiltered choices.
pub fn visible(rows: &[RegisterRow], query: &str, state: &str, branch: &str) -> Vec<RegisterRow> {
    let query = query.trim().to_lowercase();
    rows.iter()
        .filter(|row| {
            (query.is_empty()
                || row.summary.name.to_lowercase().contains(&query)
                || row.summary.code_name.to_lowercase().contains(&query))
                && (state == "All states" || row.summary.state == state)
                && (branch == "All branches" || row.branch == branch)
        })
        .cloned()
        .collect()
}

/// Everything the register and the brief need from one read: the rows and their counts, the branch
/// vocabulary, the operation types and the deployment's viewpoint. The list is the only fatal part;
/// a missing lookup or viewpoint leaves the screen usable and says so.
pub struct Loaded {
    pub rows: Vec<RegisterRow>,
    pub helpers: Helpers,
    pub types: Vec<OperationType>,
    pub viewpoint: Option<Viewpoint>,
}

/// Read the register: the list, the branch vocabulary, the types, the viewpoint, and one detail per
/// live operation for the counts. A failed detail is a row with a dash, not a failed register; a
/// failed list is the error.
pub fn read(client: &mut Client) -> Result<Loaded, Failure> {
    let summaries = client.operations()?;
    let helpers = client.helpers().unwrap_or_default();
    let types = client.operation_types().unwrap_or_default();
    let viewpoint = client
        .viewpoint()
        .ok()
        .filter(|view| view.latitude.is_some() && view.longitude.is_some());
    let mut rows = Vec::with_capacity(summaries.len());
    let mut cache = crate::readiness::CommanderCache::default();
    for summary in summaries {
        let (placed, blocking) = match client.operation(summary.id) {
            Ok(detail) => {
                let counts = (count_placed(&detail.nodes), detail.units.len());
                let blocking = crate::readiness::read(client, &detail, &mut cache)
                    .ok()
                    .map(|readiness| readiness.blocking_count());
                (Some(counts), blocking)
            }
            Err(_) => (None, None),
        };
        rows.push(RegisterRow {
            branch: branch_name(&summary, &helpers),
            summary,
            placed,
            blocking,
        });
    }
    Ok(Loaded {
        rows,
        helpers,
        types,
        viewpoint,
    })
}

/// A row for an operation the app just created. The create answer is the whole detail, but it has no
/// tree or roster yet; the counts are zero rather than a failed read.
pub fn row_from_detail(detail: OperationDetail, helpers: &Helpers) -> RegisterRow {
    let summary = OperationSummary {
        id: detail.id,
        name: detail.name,
        code_name: detail.code_name,
        id_operation_type: detail.id_operation_type.unwrap_or(0),
        operation_type_name: detail.operation_type_name.unwrap_or_default(),
        state: detail.state,
        id_service_branch: detail.id_service_branch,
        map_tag: detail.map_tag,
        time_start: detail.time_start,
        time_end: detail.time_end,
    };
    RegisterRow {
        branch: branch_name(&summary, helpers),
        summary,
        placed: Some((count_placed(&detail.nodes), detail.units.len())),
        blocking: Some(0),
    }
}

/// The branch names the filter offers: `Joint` first, then the service branches the helpers name, in
/// their table order.
pub fn branch_options(helpers: &Helpers) -> Vec<String> {
    let mut options = vec!["All branches".to_string(), "Joint".to_string()];
    if let Some(rows) = helpers.helpers.get("service_branches") {
        for row in rows {
            if !options.iter().any(|option| option == &row.name) {
                options.push(row.name.clone());
            }
        }
    }
    options
}

/// The state choices. Closure is a state the register can show; a closed operation is still a live
/// row until it is retired, and the list does not include tombstones.
pub const STATES: &[&str] = &[
    "All states",
    "planning",
    "preparation",
    "execution",
    "closure",
];

/// The detail's counts, in one place, for the tests and the row builder.
pub fn counts(detail: &OperationDetail) -> (usize, usize) {
    (count_placed(&detail.nodes), detail.units.len())
}
