//! #354's proof: the fleet question, the selection cap, the receipt's rows, the placement plan and
//! the retry that re-reads before it writes.

use ops::batch::{
    self, Destination, FleetQuery, PlacementResult, PlannedUnit, RetryStep, Selection,
};
use ops::wire::{
    OperationDetail, OperationNodeSummary, OperationUnitSummary, RosterReceipt, UnitClassRef,
};

fn node(id: i64, name: &str, parent: Option<i64>) -> OperationNodeSummary {
    OperationNodeSummary {
        id,
        parent_id: parent,
        name: name.to_string(),
        icon: None,
        note: None,
        id_unit_hierarchy: None,
        position_title: None,
        echelon_name: None,
        echelon_rank: None,
        id_unit: None,
        unit_name: None,
        hull_number: None,
        id_commander: None,
        commander_name: None,
        children: Vec::new(),
    }
}

fn detail() -> OperationDetail {
    let mut root = node(1, "Operasi", None);
    root.id_commander = Some(11);
    root.commander_name = Some("Kol. A.".to_string());
    let mut post = node(2, "Gugus 1", Some(1));
    post.id_commander = Some(12);
    post.commander_name = Some("Letkol B.".to_string());
    let mut vacant = node(3, "Gugus 2", Some(1));
    vacant.id_commander = None;
    let mut slot = node(4, "KRI X", Some(2));
    slot.id_unit = Some(101);
    slot.unit_name = Some("KRI X".to_string());
    slot.id_commander = Some(13);
    slot.commander_name = Some("Mayor C.".to_string());
    root.children = vec![post, vacant];
    root.children[0].children = vec![slot];
    OperationDetail {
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
        units: vec![OperationUnitSummary {
            id_unit: 101,
            name: "KRI X".to_string(),
            hull_number: Some("123".to_string()),
        }],
        nodes: vec![root],
    }
}

#[test]
fn the_fleet_question_is_the_api_s_own_parameters() {
    let query = FleetQuery {
        search: "  KRI  ".to_string(),
        branch: Some(1),
        class: Some(4101),
        page: 2,
    };
    let params = query.params();
    assert!(params.contains(&("page_size", batch::PAGE_SIZE.to_string())));
    assert!(params.contains(&("page_number", "2".to_string())));
    assert!(
        params.contains(&("search", "KRI".to_string())),
        "the search is trimmed, not guessed"
    );
    assert!(params.contains(&("id_service_branch", "1".to_string())));
    assert!(params.contains(&("id_unit_class", "4101".to_string())));

    let empty = FleetQuery {
        page: 1,
        ..FleetQuery::default()
    };
    let params = empty.params();
    assert!(
        params.iter().all(|(key, _)| *key != "search"),
        "an empty search is absent, not search="
    );
    assert!(
        params.iter().all(|(key, _)| *key != "id_service_branch"),
        "an unfiltered branch is absent"
    );
}

#[test]
fn a_selection_is_unique_and_stops_at_500() {
    let mut selection = Selection::from_ids([105, 105, 106, 105]);
    assert_eq!(selection.ids(), &[105, 106], "duplicates collapse");
    assert_eq!(selection.toggle(105), Ok(()));
    assert_eq!(selection.ids(), &[106]);

    let mut full = Selection::from_ids(1..=500);
    assert_eq!(full.len(), 500);
    let error = full.toggle(501).expect_err("the 501st is refused");
    assert!(
        error.contains("500"),
        "the sentence names the route's cap: {error}"
    );
    assert_eq!(full.len(), 500);
    assert_eq!(full.toggle(500), Ok(()), "unchecking is always allowed");
}

#[test]
fn on_roster_is_the_detail_s_roster_not_the_page() {
    let detail = detail();
    assert!(batch::on_roster(&detail, 101));
    assert!(!batch::on_roster(&detail, 105));
}

#[test]
fn the_destination_posts_are_nodes_with_a_commander_and_no_hull() {
    let detail = detail();
    let posts = batch::posts(&detail);
    assert_eq!(
        posts.iter().map(|post| post.node).collect::<Vec<_>>(),
        vec![1, 2],
        "the vacant Gugus 2 and the hull slot are not posts"
    );
    assert_eq!(batch::post_name(&detail, 4).as_deref(), Some("Gugus 1"));
    assert_eq!(batch::post_name(&detail, 2).as_deref(), Some("Gugus 1"));
}

#[test]
fn the_new_slot_is_the_newest_matching_node_under_the_post() {
    let mut root = node(1, "Post", None);
    root.id_commander = Some(11);
    let mut old = node(7, "KRI New", Some(1));
    old.id_unit = Some(105);
    let new = node(9, "KRI New", Some(1));
    root.children = vec![old, new];
    let detail = OperationDetail {
        nodes: vec![root],
        ..detail()
    };
    assert_eq!(batch::newest_slot(&detail.nodes, 1, "KRI New"), Some(9));
    assert_eq!(batch::newest_slot(&detail.nodes, 1, "KRI Other"), None);
}

#[test]
fn the_receipt_decides_added_and_the_placement_decides_the_row() {
    let selected = vec![
        PlannedUnit {
            id_unit: 102,
            name: "KRI Y".to_string(),
        },
        PlannedUnit {
            id_unit: 105,
            name: "KRI V".to_string(),
        },
        PlannedUnit {
            id_unit: 106,
            name: "KRI W".to_string(),
        },
    ];
    let receipt = RosterReceipt {
        added: vec![105, 106],
        already_present: vec![102],
    };
    let placements = vec![
        (
            102,
            PlacementResult::AlreadyInTree {
                post: Some("Gugus 2".to_string()),
                node: 5,
            },
        ),
        (
            105,
            PlacementResult::Placed {
                post: "Gugus 1".to_string(),
            },
        ),
        (
            106,
            PlacementResult::NotPlaced {
                reason: "the post refused the hull".to_string(),
            },
        ),
    ];
    let rows = batch::rows(&selected, &receipt, &placements);
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0].label(),
        "Not placed — already in the tree under Gugus 2"
    );
    assert_eq!(rows[0].show_node(), Some(5));
    assert_eq!(rows[1].label(), "Added · Placed under Gugus 1");
    assert_eq!(
        rows[2].label(),
        "Added · Not placed — the post refused the hull"
    );
    assert!(!rows[2].can_retry());

    let summary = batch::summary(&rows);
    assert_eq!(
        summary.label(),
        "2 added · 1 already on the roster · 1 placed · 1 not placed"
    );
}

#[test]
fn a_roster_only_run_says_added_without_a_placement_sentence() {
    let selected = vec![PlannedUnit {
        id_unit: 105,
        name: "KRI V".to_string(),
    }];
    let receipt = RosterReceipt {
        added: vec![105],
        already_present: Vec::new(),
    };
    let rows = batch::rows(&selected, &receipt, &[]);
    assert_eq!(rows[0].label(), "Added");
    assert_eq!(rows[0].show_node(), None);
    assert!(!rows[0].can_retry());
    assert_eq!(batch::summary(&rows).label(), "1 added");
}

#[test]
fn an_unconfirmed_row_offers_retry_and_the_slot_it_left() {
    let selected = vec![PlannedUnit {
        id_unit: 105,
        name: "KRI V".to_string(),
    }];
    let receipt = RosterReceipt {
        added: vec![105],
        already_present: Vec::new(),
    };
    let rows = batch::rows(
        &selected,
        &receipt,
        &[(
            105,
            PlacementResult::Unconfirmed {
                reason: "the request timed out".to_string(),
                node: Some(9),
            },
        )],
    );
    assert!(rows[0].can_retry());
    assert_eq!(rows[0].retry_node(), Some(9));
    assert_eq!(
        rows[0].label(),
        "Added · Not confirmed — the request timed out"
    );
}

#[test]
fn retry_re_reads_first_and_never_repeats_the_roster_add() {
    let detail = detail();
    assert_eq!(
        batch::retry_step(&detail, 101, None),
        RetryStep::AlreadyInTree { node: 4 },
        "someone else placed it: Show, not a write"
    );
    assert_eq!(
        batch::retry_step(&detail, 101, Some(9)),
        RetryStep::AlreadyInTree { node: 4 },
        "the tree wins over the slot the failed placement left"
    );
    assert_eq!(
        batch::retry_step(&detail, 102, None),
        RetryStep::NotOnRoster,
        "the roster add is never repeated"
    );

    let mut after = detail.clone();
    after.units.push(OperationUnitSummary {
        id_unit: 105,
        name: "KRI V".to_string(),
        hull_number: Some("105".to_string()),
    });
    assert_eq!(
        batch::retry_step(&after, 105, None),
        RetryStep::Place { node: None },
        "on the roster and not in the tree: make the slot"
    );
    assert_eq!(
        batch::retry_step(&after, 105, Some(4)),
        RetryStep::Place { node: None },
        "a slot that now holds a hull is not reused"
    );
}

#[test]
fn a_destination_reads_its_post_or_roster_only() {
    assert_eq!(Destination::RosterOnly.post(), None);
    let under = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    assert_eq!(under.post(), Some(2));
}

#[test]
fn a_fleet_page_decodes_the_cms_row_and_its_class() {
    let text = std::fs::read_to_string(format!(
        "{}/../../fixtures/ops/units-page-1.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("the fleet fixture");
    let envelope: ops::wire::PagedEnvelope<Vec<ops::wire::FleetUnit>> =
        serde_json::from_str(&text).expect("a fleet page");
    let page = envelope.metadata.expect("the page describes itself");
    assert_eq!(page.current_page, 1);
    assert!(envelope.data.iter().any(|unit| unit.id == 105));
    let available = envelope
        .data
        .iter()
        .find(|unit| unit.id == 105)
        .expect("KRI V is available");
    assert_eq!(available.class_branch_label(), "Sigma · TNI AL");

    let classes = std::fs::read_to_string(format!(
        "{}/../../fixtures/ops/unit-classes.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("the class fixture");
    let envelope: ops::wire::PagedEnvelope<Vec<UnitClassRef>> =
        serde_json::from_str(&classes).expect("a class page");
    assert!(envelope.data.iter().any(|class| class.name == "Sigma"));
}

/// A fake `BatchClient` that records every call and can refuse one placement. The sequence is the
/// proof: one roster add, then a create and a place per hull, with a re-read only where the ticket
/// says one is needed.
struct Fake {
    detail: OperationDetail,
    names: std::collections::BTreeMap<i64, String>,
    next_node: i64,
    add_error: Option<ops::http::WriteError>,
    place_error: Option<ops::http::WriteError>,
    /// This hull is placed by "someone else" when its placement is attempted, then the write is
    /// refused with a conflict; the run must re-read and Show it.
    conflict_unit: Option<i64>,
    calls: Vec<String>,
    reads: usize,
}

impl Fake {
    fn new(detail: OperationDetail, names: &[(i64, &str)]) -> Self {
        Self {
            next_node: 20,
            detail,
            names: names
                .iter()
                .map(|(id, name)| (*id, name.to_string()))
                .collect(),
            add_error: None,
            place_error: None,
            conflict_unit: None,
            calls: Vec::new(),
            reads: 0,
        }
    }

    fn refusal(message: &str) -> ops::http::WriteError {
        ops::http::WriteError::new(message)
    }

    fn append_child(
        nodes: &mut [OperationNodeSummary],
        parent: i64,
        child: OperationNodeSummary,
    ) -> bool {
        for node in nodes {
            if node.id == parent {
                node.children.push(child);
                return true;
            }
            if Self::append_child(&mut node.children, parent, child.clone()) {
                return true;
            }
        }
        false
    }

    fn set_unit(nodes: &mut [OperationNodeSummary], node_id: i64, unit: i64, name: &str) -> bool {
        for node in nodes {
            if node.id == node_id {
                node.id_unit = Some(unit);
                node.unit_name = Some(name.to_string());
                return true;
            }
            if Self::set_unit(&mut node.children, node_id, unit, name) {
                return true;
            }
        }
        false
    }
}

impl ops::batch::BatchClient for Fake {
    fn add_units(
        &mut self,
        _operation: i64,
        units: &[i64],
    ) -> Result<(OperationDetail, RosterReceipt), ops::http::WriteError> {
        self.calls.push(format!("add {units:?}"));
        if let Some(error) = &self.add_error {
            return Err(error.clone());
        }
        let mut added = Vec::new();
        let mut already_present = Vec::new();
        for id in units {
            if self.detail.units.iter().any(|unit| unit.id_unit == *id) {
                already_present.push(*id);
            } else {
                added.push(*id);
                self.detail.units.push(OperationUnitSummary {
                    id_unit: *id,
                    name: self
                        .names
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| format!("Unit {id}")),
                    hull_number: Some(id.to_string()),
                });
            }
        }
        Ok((
            self.detail.clone(),
            RosterReceipt {
                added,
                already_present,
            },
        ))
    }

    fn create_node(
        &mut self,
        _operation: i64,
        body: &ops::wire::CreateNode,
    ) -> Result<OperationDetail, ops::http::WriteError> {
        self.calls.push(format!("create {}", body.name));
        let id = self.next_node;
        self.next_node += 1;
        let parent = body.parent_id.expect("the batch always names its post");
        let mut node = node(id, &body.name, Some(parent));
        node.id_commander = body.id_commander;
        assert!(
            Self::append_child(&mut self.detail.nodes, parent, node),
            "the fake's post exists"
        );
        Ok(self.detail.clone())
    }

    fn place_unit(
        &mut self,
        _operation: i64,
        node_id: i64,
        unit: i64,
    ) -> Result<OperationDetail, ops::http::WriteError> {
        self.calls.push(format!("place {unit}@{node_id}"));
        if self.conflict_unit == Some(unit) {
            // A concurrent placement lands in a new slot under Gugus 1, then the server refuses
            // ours; the post itself still has no hull.
            let post = self.detail.nodes[0].children[0].id;
            let id = self.next_node;
            self.next_node += 1;
            let mut slot = node(id, "KRI Conflict", Some(post));
            slot.id_unit = Some(unit);
            slot.unit_name = Some("KRI Conflict".to_string());
            assert!(Self::append_child(&mut self.detail.nodes, post, slot));
            return Err(Self::refusal("the hull is already in the tree"));
        }
        if let Some(error) = &self.place_error {
            return Err(error.clone());
        }
        let name = self
            .names
            .get(&unit)
            .cloned()
            .unwrap_or_else(|| format!("Unit {unit}"));
        assert!(
            Self::set_unit(&mut self.detail.nodes, node_id, unit, &name),
            "the fake's slot exists"
        );
        Ok(self.detail.clone())
    }

    fn operation(&mut self, _id: i64) -> Result<OperationDetail, ops::http::Failure> {
        self.reads += 1;
        self.calls.push("read".to_string());
        Ok(self.detail.clone())
    }
}

fn planned(ids: &[(i64, &str)]) -> Vec<PlannedUnit> {
    ids.iter()
        .map(|(id, name)| PlannedUnit {
            id_unit: *id,
            name: (*name).to_string(),
        })
        .collect()
}

#[test]
fn under_a_post_is_one_roster_add_then_a_create_and_a_place_per_hull() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V"), (106, "KRI U")]);
    let selected = planned(&[(105, "KRI V"), (106, "KRI U")]);
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let run = batch::run(&mut fake, &source, &selected, &destination).expect("the batch");
    assert_eq!(
        fake.calls,
        vec![
            "add [105, 106]",
            "create KRI V",
            "place 105@20",
            "create KRI U",
            "place 106@21",
        ],
        "one add, then two placements in selection order"
    );
    assert_eq!(run.receipt.added, vec![105, 106]);
    assert_eq!(
        run.placements,
        vec![
            (
                105,
                PlacementResult::Placed {
                    post: "Gugus 1".to_string()
                }
            ),
            (
                106,
                PlacementResult::Placed {
                    post: "Gugus 1".to_string()
                }
            ),
        ]
    );
    assert!(batch::on_roster(&run.detail, 105));
    assert!(batch::on_roster(&run.detail, 106));
}

#[test]
fn a_roster_only_run_makes_no_placement_calls() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V")]);
    let selected = planned(&[(105, "KRI V")]);
    let run = batch::run(&mut fake, &source, &selected, &Destination::RosterOnly)
        .expect("the roster add");
    assert_eq!(fake.calls, vec!["add [105]"]);
    let rows = batch::rows(&selected, &run.receipt, &run.placements);
    assert_eq!(rows[0].label(), "Added");
}

#[test]
fn a_refused_roster_add_stops_before_any_placement() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V")]);
    let refusal = ops::http::WriteError {
        message: "Bad request".to_string(),
        fields: [(
            "units.1".to_string(),
            "This unit does not exist.".to_string(),
        )]
        .into_iter()
        .collect(),
        details: Vec::new(),
        retryable: false,
    };
    fake.add_error = Some(refusal);
    let selected = planned(&[(105, "KRI V")]);
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let error = batch::run(&mut fake, &source, &selected, &destination)
        .expect_err("the roster add refuses the run");
    assert_eq!(
        error.fields.get("units.1").map(String::as_str),
        Some("This unit does not exist.")
    );
    assert_eq!(fake.calls, vec!["add [105]"], "nothing was placed");
}

#[test]
fn one_refused_placement_keeps_the_other_hull_s_placement() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V"), (106, "KRI U")]);
    fake.place_error = Some(Fake::refusal("the post refused the hull"));
    let selected = planned(&[(105, "KRI V"), (106, "KRI U")]);
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let run = batch::run(&mut fake, &source, &selected, &destination).expect("the batch");
    assert_eq!(run.receipt.added, vec![105, 106]);
    let rows = batch::rows(&selected, &run.receipt, &run.placements);
    assert_eq!(
        rows.iter().map(|row| row.label()).collect::<Vec<_>>(),
        vec![
            "Added · Not placed — the post refused the hull".to_string(),
            "Added · Not placed — the post refused the hull".to_string(),
        ],
        "the roster add is kept; each placement is its own row"
    );
    assert!(
        run.detail.units.len() == 3,
        "both hulls are on the roster even though neither placement landed"
    );
    assert_eq!(
        fake.reads, 2,
        "each refusal re-read to see whether it was a conflict"
    );
}

#[test]
fn a_conflict_shows_the_node_that_already_holds_the_hull() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V")]);
    fake.conflict_unit = Some(105);
    let selected = planned(&[(105, "KRI V")]);
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let run = batch::run(&mut fake, &source, &selected, &destination).expect("the batch");
    let rows = batch::rows(&selected, &run.receipt, &run.placements);
    assert_eq!(
        rows[0].label(),
        "Not placed — already in the tree under Gugus 1"
    );
    assert!(
        rows[0].show_node().is_some(),
        "Show selects the existing node"
    );
    assert!(fake.reads == 1, "the refusal re-read to find the node");
}

#[test]
fn a_transport_failure_is_unconfirmed_and_retry_re_reads_then_fills_the_slot() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V")]);
    fake.place_error = Some(ops::http::WriteError::from(ops::http::Failure::new(
        "the request timed out",
    )));
    let selected = planned(&[(105, "KRI V")]);
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let run = batch::run(&mut fake, &source, &selected, &destination).expect("the batch");
    let rows = batch::rows(&selected, &run.receipt, &run.placements);
    assert!(rows[0].can_retry());
    let slot = rows[0]
        .retry_node()
        .expect("the failed placement left its slot");
    assert_eq!(fake.calls.last().map(String::as_str), Some("place 105@20"));

    fake.place_error = None;
    let retried =
        batch::retry(&mut fake, 1, &selected[0], &destination, Some(slot)).expect("the retry");
    assert_eq!(
        &fake.calls[fake.calls.len() - 2..],
        &["read".to_string(), format!("place 105@{slot}")],
        "the retry re-reads first and avoids a second slot"
    );
    assert_eq!(
        retried.result,
        PlacementResult::Placed {
            post: "Gugus 1".to_string()
        }
    );
    assert!(
        batch::retry_step(&retried.detail, 105, Some(slot))
            .eq(&ops::batch::RetryStep::AlreadyInTree { node: slot })
    );
}

#[test]
fn retry_does_not_repeat_the_roster_add_or_write_over_a_conflict() {
    let source = detail();
    let mut fake = Fake::new(source.clone(), &[]);
    let unit = PlannedUnit {
        id_unit: 105,
        name: "KRI V".to_string(),
    };
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let missing = batch::retry(&mut fake, 1, &unit, &destination, None).expect("a re-read");
    assert_eq!(
        missing.result,
        PlacementResult::NotPlaced {
            reason: "the hull is not on the roster; the roster add is not repeated".to_string()
        }
    );
    assert_eq!(fake.calls, vec!["read"]);
}

#[test]
fn the_add_hulls_scene_marks_the_roster_and_the_two_choices() {
    let state = ops::scene::state_for("add-hulls").expect("the add-hulls scene");
    let sheet = state.fleet.as_ref().expect("the sheet is open");
    assert_eq!(sheet.page, 1);
    assert_eq!(sheet.pagination.expect("a page").total_records, 8);
    assert!(sheet.units.len() == 8);
    assert_eq!(sheet.selected.ids(), &[105, 106]);
    assert_eq!(sheet.chosen_ids(), vec![105, 106]);
    assert_eq!(
        sheet.destination(),
        Some(Destination::UnderPost {
            node: 2,
            name: "Gugus 1".to_string()
        })
    );
    let ops::ui::Chain::Ready(editor) = &state.chain else {
        panic!("the scene carries a detail");
    };
    let detail = &editor.detail;
    assert!(batch::on_roster(detail, 101));
    assert!(!batch::on_roster(detail, 105));
}

#[test]
fn the_add_results_scene_keeps_the_receipt_and_offers_show() {
    let state = ops::scene::state_for("add-results").expect("the add-results scene");
    let sheet = state.fleet.as_ref().expect("the sheet is open");
    assert!(sheet.results);
    assert_eq!(sheet.rows.len(), 3);
    assert_eq!(
        sheet.rows.iter().map(|row| row.label()).collect::<Vec<_>>(),
        vec![
            "Not placed — already in the tree under Gugus 2".to_string(),
            "Added · Placed under Gugus 1".to_string(),
            "Added · Not placed — the request was refused (409)".to_string(),
        ]
    );
    assert!(sheet.rows[0].show_node().is_some());
    assert_eq!(
        sheet.receipt.as_ref().expect("the receipt").added,
        vec![105, 106]
    );
    let summary = batch::summary(&sheet.rows);
    assert_eq!(summary.added, 2);
    assert_eq!(summary.already_present, 1);
    assert_eq!(summary.placed, 1);
    assert_eq!(summary.not_placed, 1);
}

#[test]
fn retry_reuses_the_empty_slot_a_lost_create_answer_left() {
    let mut source = detail();
    source.units.push(OperationUnitSummary {
        id_unit: 105,
        name: "KRI V".to_string(),
        hull_number: Some("105".to_string()),
    });
    // The create landed but its answer was lost, so the row has no node id; the re-read shows the
    // empty slot under Gugus 1 (node 2).
    source.nodes[0].children[0]
        .children
        .push(node(9, "KRI V", Some(2)));
    let mut fake = Fake::new(source.clone(), &[(105, "KRI V")]);
    let unit = PlannedUnit {
        id_unit: 105,
        name: "KRI V".to_string(),
    };
    let destination = Destination::UnderPost {
        node: 2,
        name: "Gugus 1".to_string(),
    };
    let retried = batch::retry(&mut fake, 1, &unit, &destination, None).expect("the retry");
    assert_eq!(
        fake.calls,
        vec!["read".to_string(), "place 105@9".to_string()],
        "the re-read's empty slot is filled, not duplicated"
    );
    assert_eq!(
        retried.result,
        PlacementResult::Placed {
            post: "Gugus 1".to_string()
        }
    );
}
