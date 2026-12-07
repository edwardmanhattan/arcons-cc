//! #351's proof: the typed write bodies, the structure verbs and their pre-checks, the typed
//! payload decisions, optimistic rollback, and a whole-operation response keeping a selection.

use ops::editor::{self, Editor, Kind};
use ops::scene;
use ops::ui::{AddForm, Chain, DropTarget, HullDrag, NodeDrag, NodeFormKind, Screen};
use ops::wire::{CreateNode, NodeParent, NodeUnit, OperationDetail, PatchNode, RosterUnits};
use rune::{DragPayload, Env, Runtime};

fn detail() -> OperationDetail {
    scene::sample_detail()
}

fn find(detail: &OperationDetail, id: i64) -> &ops::wire::OperationNodeSummary {
    editor::find(&detail.nodes, id).expect("the fixture's node")
}

#[test]
fn the_write_bodies_are_the_contract_shapes_and_leave_unset_keys_absent() {
    let slot = CreateNode {
        name: "Slot 4".to_string(),
        parent_id: Some(2),
        ..CreateNode::default()
    };
    let value = serde_json::to_value(&slot).expect("a create body");
    assert_eq!(value["name"], "Slot 4");
    assert_eq!(value["parent_id"], 2);
    assert!(
        value.get("id_commander").is_none(),
        "a hull slot omits the commander key"
    );
    assert!(value.get("icon").is_none() && value.get("note").is_none());

    let root = CreateNode {
        name: "Root".to_string(),
        ..CreateNode::default()
    };
    let value = serde_json::to_value(&root).expect("a create body");
    assert!(
        value.get("parent_id").is_none(),
        "a root omits parent_id, never sends null"
    );

    let post = CreateNode {
        name: "Post".to_string(),
        parent_id: Some(1),
        id_commander: Some(11),
        ..CreateNode::default()
    };
    let value = serde_json::to_value(&post).expect("a create body");
    assert_eq!(value["id_commander"], 11);

    let patch = PatchNode {
        name: Some("Renamed".to_string()),
        icon: None,
        note: Some("note".to_string()),
    };
    let value = serde_json::to_value(&patch).expect("a patch body");
    assert_eq!(value["name"], "Renamed");
    assert_eq!(value["note"], "note");
    assert!(
        value.get("id_commander").is_none(),
        "this ticket never patches a commander"
    );

    assert_eq!(
        serde_json::to_value(NodeParent { parent_id: 3 }).expect("parent")["parent_id"],
        3
    );
    assert_eq!(
        serde_json::to_value(NodeUnit { id_unit: 103 }).expect("unit")["id_unit"],
        103
    );
    assert_eq!(
        serde_json::to_value(RosterUnits {
            units: vec![101, 104]
        })
        .expect("roster")["units"],
        serde_json::json!([101, 104])
    );
}

#[test]
fn a_post_a_hull_slot_and_a_root_are_three_unambiguous_additions() {
    let mut detail = detail();
    editor::add_node(
        &mut detail.nodes,
        Some(2),
        90,
        "Post 9".to_string(),
        Some((11, "Kol. A. S.".to_string())),
    )
    .expect("a post under Gugus 1");
    assert_eq!(
        editor::find(&detail.nodes, 90).map(editor::kind),
        Some(Kind::Post)
    );

    editor::add_node(&mut detail.nodes, Some(2), 91, "Slot 9".to_string(), None)
        .expect("a hull slot under Gugus 1");
    assert_eq!(
        editor::find(&detail.nodes, 91).map(editor::kind),
        Some(Kind::Slot)
    );

    editor::add_node(&mut detail.nodes, None, 92, "Root 9".to_string(), None).expect("a root");
    assert_eq!(detail.nodes.len(), 3);
    assert!(detail.nodes.iter().any(|node| node.id == 92));
    assert_eq!(
        editor::find(&detail.nodes, 92).and_then(|node| node.parent_id),
        None
    );
}

#[test]
fn a_delete_with_children_is_refused_but_a_leaf_is_removed() {
    let mut detail = detail();
    let reason = editor::delete_reason(&detail.nodes, 2).expect("Gugus 1 has a child");
    assert!(reason.contains("children"));
    assert!(editor::delete_node(&mut detail.nodes, 2).is_err());
    assert!(editor::find(&detail.nodes, 2).is_some());

    editor::delete_node(&mut detail.nodes, 4).expect("KRI X is a leaf");
    assert!(editor::find(&detail.nodes, 4).is_none());
}

#[test]
fn a_reparent_onto_self_a_descendant_or_a_lower_rank_is_refused() {
    let mut detail = detail();
    assert!(editor::reparent_reason(&detail.nodes, 2, 2).is_some());
    assert!(editor::reparent_reason(&detail.nodes, 2, 4).is_some());
    // A rank-3 child under a rank-2 parent, and not an ancestor, so the rank rule is what refuses it.
    editor::find_mut(&mut detail.nodes, 5)
        .expect("KRI Y")
        .echelon_rank = Some(3);
    let lower = editor::reparent_reason(&detail.nodes, 5, 2).expect("rank 3 under rank 2");
    assert!(lower.contains("rank"), "{lower}");
}

#[test]
fn a_reparent_moves_the_subtree_and_lift_returns_it_to_the_roots() {
    let mut detail = detail();
    editor::reparent_node(&mut detail.nodes, 4, 3).expect("KRI X may move under Gugus 2");
    assert_eq!(find(&detail, 4).parent_id, Some(3));
    assert!(!find(&detail, 2).children.iter().any(|node| node.id == 4));
    assert!(find(&detail, 3).children.iter().any(|node| node.id == 4));

    editor::lift_node(&mut detail.nodes, 4).expect("KRI X may become a root");
    assert!(detail.nodes.iter().any(|node| node.id == 4));
    assert_eq!(find(&detail, 4).parent_id, None);
    assert!(
        editor::lift_reason(&detail.nodes, 4).is_some(),
        "already a root"
    );
}

#[test]
fn a_placement_is_one_hull_one_slot_and_a_duplicate_is_refused() {
    let mut detail = detail();
    editor::place_unit(&mut detail, 6, 103).expect("KRI Z fills the empty root slot");
    assert_eq!(find(&detail, 6).id_unit, Some(103));
    assert_eq!(find(&detail, 6).unit_name.as_deref(), Some("KRI Z"));

    editor::add_node(&mut detail.nodes, Some(2), 90, "Slot 9".to_string(), None)
        .expect("an empty slot");
    let duplicate = editor::place_reason(&detail, 90, 103).expect("KRI Z is already placed");
    assert!(duplicate.contains("already in the tree"), "{duplicate}");

    let commander = editor::place_reason(&detail, 1, 104).expect("a post names a commander");
    assert!(commander.contains("clear the commander"), "{commander}");

    editor::detach_unit(&mut detail, 6).expect("the slot stays, the hull leaves");
    assert_eq!(find(&detail, 6).id_unit, None);
    editor::place_unit(&mut detail, 6, 103).expect("KRI Z can come back");
}

#[test]
fn a_placed_hull_cannot_leave_the_roster_until_it_is_detached() {
    let mut detail = detail();
    let reason = editor::remove_unit_reason(&detail, 101).expect("KRI X is placed");
    assert!(reason.contains("Detach"), "{reason}");
    assert!(editor::remove_unit(&mut detail, 101).is_err());
    assert!(detail.units.iter().any(|unit| unit.id_unit == 101));

    let free = detail
        .units
        .iter()
        .find(|unit| unit.id_unit == 103)
        .expect("KRI Z")
        .clone();
    assert_eq!(free.name, "KRI Z");
    editor::remove_unit(&mut detail, 103).expect("KRI Z is unplaced");
    assert!(!detail.units.iter().any(|unit| unit.id_unit == 103));
}

#[test]
fn the_typed_payloads_and_the_targets_decide_before_a_request() {
    let state = scene::state_for("editor").expect("the editor scene");
    let node = DragPayload::new(NodeDrag { id: 4 });
    assert_eq!(state.drop_decision(&node, DropTarget::Node(3)), None);
    let self_drop = state
        .drop_decision(&node, DropTarget::Node(4))
        .expect("a node cannot be its own parent");
    assert!(self_drop.contains("own parent"), "{self_drop}");
    assert_eq!(
        state.drop_decision(&node, DropTarget::Tray),
        None,
        "KRI X is a hull"
    );

    let post = DragPayload::new(NodeDrag { id: 2 });
    let no_hull = state
        .drop_decision(&post, DropTarget::Tray)
        .expect("Gugus 1 has no hull");
    assert!(no_hull.contains("no hull"), "{no_hull}");

    let hull = DragPayload::new(HullDrag { id_unit: 103 });
    assert_eq!(state.drop_decision(&hull, DropTarget::Node(6)), None);
    let occupied = state
        .drop_decision(&hull, DropTarget::Node(1))
        .expect("a commander post refuses a hull");
    assert!(occupied.contains("commander"), "{occupied}");
    assert!(
        state
            .drop_decision(&hull, DropTarget::Root)
            .expect("a hull needs a slot")
            .contains("node")
    );
}

#[test]
fn a_drag_that_starts_on_a_card_does_not_pan_the_canvas() {
    let state = scene::state_for("editor").expect("the editor scene");
    let mut runtime = Runtime::new(state, ops::ui::view, (1440.0, 900.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    let (x, y) = runtime.find("chain-node-4").expect("KRI X's card");
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 48.0, y + 32.0);
    runtime.frame(0.0);
    runtime.pointer_up(x + 48.0, y + 32.0);
    runtime.frame(0.0);
    assert!(
        runtime.state.chain_zoom.fitted(),
        "a drag that starts on a node is a payload drag, not a pan"
    );
}

#[test]
fn an_optimistic_change_rolls_back_to_the_previous_operation_and_selection() {
    let before = detail();
    let mut editor = Editor::new(before.clone());
    editor.select(4);

    let mut changed = before.clone();
    editor::reparent_node(&mut changed.nodes, 4, 3).expect("the optimistic move");
    editor.detail = changed;
    editor.selected = Some(6);
    editor.restore(before.clone(), Some(4));

    assert_eq!(editor.detail, before);
    assert_eq!(editor.selected, Some(4));
}

#[test]
fn a_whole_operation_response_keeps_the_selected_node() {
    let mut editor = Editor::new(detail());
    editor.select(4);
    let mut server = detail();
    editor::reparent_node(&mut server.nodes, 4, 3).expect("the server's answer");
    editor.replace(server);
    assert_eq!(editor.selected, Some(4));
}

#[test]
fn the_add_and_edit_dialogs_render_without_a_request() {
    let mut state = scene::state_for("chain-edited").expect("the chain-edited scene");
    state.add = Some(AddForm::new(
        NodeFormKind::Post,
        Some(4),
        "KRI X".to_string(),
    ));
    let mut runtime = Runtime::new(state, ops::ui::view, (1440.0, 900.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    assert!(
        runtime
            .elements()
            .iter()
            .any(|element| element.key.as_deref() == Some("add-node-dialog")),
        "the add dialog is in the element tree"
    );

    let mut state = scene::state_for("editor").expect("the editor scene");
    state.open_edit();
    let mut runtime = Runtime::new(state, ops::ui::view, (1440.0, 900.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    assert!(
        runtime
            .elements()
            .iter()
            .any(|element| element.key.as_deref() == Some("edit-node-dialog")),
        "the edit dialog is in the element tree"
    );
}

#[test]
fn the_chain_edited_scene_is_a_placement_and_a_reparent() {
    let state = scene::state_for("chain-edited").expect("the chain-edited scene");
    assert_eq!(state.screen, Screen::Operation(1));
    let Chain::Ready(editor) = state.chain else {
        panic!("the scene carries a detail");
    };
    assert_eq!(editor.selected, Some(6));
    assert_eq!(find(&editor.detail, 6).id_unit, Some(103));
    assert_eq!(find(&editor.detail, 4).parent_id, Some(3));
    assert!(
        !find(&editor.detail, 2)
            .children
            .iter()
            .any(|node| node.id == 4)
    );
}
