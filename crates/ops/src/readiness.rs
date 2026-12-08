//! **Readiness** — two facts, never one dot.
//!
//! A hull on the roster **blocks** preparation when it has no current commander. A hull with no
//! node in the tree is **advisory**: the setup window lets it join later. The two lists are
//! independent, and an operator who cannot tell them apart fixes the wrong one.
//!
//! A placed hull's commander comes from the detail's node (`id_commander`/`commander_name`); an
//! unplaced hull's comes from `GET /units/{id}/commander`, where the current appointment is the
//! entry **without** `to_at`. That is the N+1 the ticket names; the epic asks Minos for an
//! aggregate. Both answers land in one [`CommanderCache`] by `id_unit`, which the register's
//! readiness column reuses.

use std::collections::HashMap;

use crate::editor;
use crate::http::{Client, Failure};
use crate::wire::{OperationDetail, UnitCommander};

/// The appointment in force, in the words the screen needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentCommander {
    pub id_user: i64,
    pub name: Option<String>,
}

impl CurrentCommander {
    pub fn label(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("Commander #{}", self.id_user))
    }
}

/// What one hull contributes to readiness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HullNeed {
    pub id_unit: i64,
    pub name: String,
    pub hull_number: Option<String>,
    pub placed: bool,
    pub commander: Option<CurrentCommander>,
}

impl HullNeed {
    pub fn hull_label(&self) -> String {
        match &self.hull_number {
            Some(number) => format!("Hull {number}"),
            None => "No hull number".to_string(),
        }
    }
}

/// The two lists and their counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readiness {
    /// Every rostered hull, in the roster's order.
    pub hulls: Vec<HullNeed>,
    /// No current commander. Blocks `planning → preparation`.
    pub blocking: Vec<HullNeed>,
    /// No node in the tree. Advisory only.
    pub advisory: Vec<HullNeed>,
    pub rostered: usize,
    pub placed: usize,
    pub unplaced: usize,
}

impl Readiness {
    pub fn ready(&self) -> bool {
        self.blocking.is_empty()
    }

    pub fn blocking_count(&self) -> usize {
        self.blocking.len()
    }

    /// The chip's words while the operation is in a setup state.
    pub fn chip_label(&self) -> String {
        if self.blocking.is_empty() {
            "Ready".to_string()
        } else {
            format!("{} uncommanded", self.blocking.len())
        }
    }

    /// The footer's words.
    pub fn fix_label(&self) -> String {
        match self.blocking.len() {
            0 => "Nothing to fix".to_string(),
            1 => "1 to fix".to_string(),
            count => format!("{count} to fix"),
        }
    }
}

/// The next rung the panel offers, if any. `execution → closure` is ticket 8.
pub fn next_state(state: &str) -> Option<&'static str> {
    match state {
        "planning" => Some("preparation"),
        "preparation" => Some("execution"),
        _ => None,
    }
}

/// Whether the panel's Advance is enabled. Leaving `planning` waits for MUST FIX; leaving
/// `preparation` has no gate.
pub fn can_advance(state: &str, blocking: usize) -> bool {
    next_state(state).is_some() && (state == "preparation" || blocking == 0)
}

/// One answer per hull id. `None` is a hull with no current commander; a missing key is a hull
/// nobody has read yet, which is a different state.
#[derive(Debug, Clone, Default)]
pub struct CommanderCache {
    by_unit: HashMap<i64, Option<CurrentCommander>>,
}

impl CommanderCache {
    pub fn get(&self, id_unit: i64) -> Option<&Option<CurrentCommander>> {
        self.by_unit.get(&id_unit)
    }

    pub fn put(&mut self, id_unit: i64, commander: Option<CurrentCommander>) {
        self.by_unit.insert(id_unit, commander);
    }

    /// Apply a `PUT /units/{id}/commander` answer.
    pub fn appointed(&mut self, commander: &UnitCommander) {
        self.put(
            commander.id_unit,
            Some(CurrentCommander {
                id_user: commander.id_user,
                name: Some(commander.user_name.clone()),
            }),
        );
    }

    pub fn len(&self) -> usize {
        self.by_unit.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_unit.is_empty()
    }
}

/// The current appointment out of a history: newest first, the first entry with no `to_at`.
pub fn current(history: &[UnitCommander]) -> Option<CurrentCommander> {
    history
        .iter()
        .find(|entry| entry.to_at.is_none())
        .map(|entry| CurrentCommander {
            id_user: entry.id_user,
            name: Some(entry.user_name.clone()),
        })
}

/// Build readiness from a detail and a **complete** cache. Placed hulls still read their node, as
/// the ticket requires; `from_cache` is used after an appointment has updated both.
pub fn from_cache(detail: &OperationDetail, cache: &CommanderCache) -> Readiness {
    let mut hulls = Vec::with_capacity(detail.units.len());
    for unit in &detail.units {
        let placed_node = editor::find_unit(&detail.nodes, unit.id_unit);
        let placed = placed_node.is_some();
        let commander = match placed_node {
            Some(node) => node.id_commander.map(|id_user| CurrentCommander {
                id_user,
                name: node.commander_name.clone(),
            }),
            None => cache.get(unit.id_unit).cloned().flatten(),
        };
        hulls.push(HullNeed {
            id_unit: unit.id_unit,
            name: unit.name.clone(),
            hull_number: unit.hull_number.clone(),
            placed,
            commander,
        });
    }
    let blocking = hulls
        .iter()
        .filter(|hull| hull.commander.is_none())
        .cloned()
        .collect::<Vec<_>>();
    let advisory = hulls
        .iter()
        .filter(|hull| !hull.placed)
        .cloned()
        .collect::<Vec<_>>();
    let placed = hulls.iter().filter(|hull| hull.placed).count();
    let rostered = hulls.len();
    Readiness {
        hulls,
        blocking,
        advisory,
        rostered,
        placed,
        unplaced: rostered - placed,
    }
}

/// Read readiness for one detail. A placed hull is answered by the tree; an unplaced one is
/// fetched from `GET /units/{id}/commander` unless this cache already holds it.
pub fn read(
    client: &mut Client,
    detail: &OperationDetail,
    cache: &mut CommanderCache,
) -> Result<Readiness, Failure> {
    for unit in &detail.units {
        let placed = editor::find_unit(&detail.nodes, unit.id_unit);
        if let Some(node) = placed {
            cache.put(
                unit.id_unit,
                node.id_commander.map(|id_user| CurrentCommander {
                    id_user,
                    name: node.commander_name.clone(),
                }),
            );
            continue;
        }
        if cache.get(unit.id_unit).is_some() {
            continue;
        }
        let history = client.unit_commanders(unit.id_unit)?;
        cache.put(unit.id_unit, current(&history));
    }
    Ok(from_cache(detail, cache))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{OperationUnitSummary, UnitCommander};

    fn appointment(unit: i64, user: i64, name: &str, to_at: Option<&str>) -> UnitCommander {
        UnitCommander {
            id_unit: unit,
            id_user: user,
            user_name: name.to_string(),
            from_at: None,
            assigned_by: None,
            note: None,
            to_at: to_at.map(str::to_string),
        }
    }

    #[test]
    fn the_current_appointment_is_the_one_without_an_end() {
        let history = vec![
            appointment(1, 7, "New", None),
            appointment(1, 6, "Old", Some("2026-01-01T00:00:00Z")),
        ];
        assert_eq!(
            current(&history).map(|commander| commander.id_user),
            Some(7)
        );
        assert!(
            current(&[]).is_none(),
            "an empty history is never commanded"
        );
    }

    #[test]
    fn blocking_and_advisory_are_two_different_lists() {
        let detail = crate::wire::OperationDetail {
            id: 1,
            name: "Op".to_string(),
            code_name: "OP".to_string(),
            state: "planning".to_string(),
            id_operation_type: None,
            operation_type_name: None,
            id_service_branch: None,
            map_tag: None,
            time_start: None,
            time_end: None,
            units: vec![
                OperationUnitSummary {
                    id_unit: 1,
                    name: "Placed".to_string(),
                    hull_number: Some("1".to_string()),
                },
                OperationUnitSummary {
                    id_unit: 2,
                    name: "Advisory".to_string(),
                    hull_number: Some("2".to_string()),
                },
            ],
            nodes: vec![crate::wire::OperationNodeSummary {
                id: 1,
                parent_id: None,
                name: "Placed".to_string(),
                icon: None,
                note: None,
                id_unit_hierarchy: None,
                position_title: None,
                echelon_name: None,
                echelon_rank: None,
                id_unit: Some(1),
                unit_name: Some("Placed".to_string()),
                hull_number: Some("1".to_string()),
                id_commander: Some(9),
                commander_name: Some("Commander".to_string()),
                children: Vec::new(),
            }],
        };
        let mut cache = CommanderCache::default();
        cache.put(2, None);
        let readiness = from_cache(&detail, &cache);
        assert_eq!(readiness.rostered, 2);
        assert_eq!(readiness.placed, 1);
        assert_eq!(readiness.unplaced, 1);
        assert_eq!(readiness.blocking.len(), 1);
        assert_eq!(readiness.advisory.len(), 1);
        assert_eq!(readiness.blocking[0].id_unit, 2);
        assert_eq!(readiness.advisory[0].id_unit, 2);
    }
}
