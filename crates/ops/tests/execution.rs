//! #355's proof: the fixed rungs subtract every edit, closure is the only move from execution, the
//! confirm says what the contract says, and a closed operation still reads.

use ops::editor::Editor;
use ops::execution;
use ops::scene;
use ops::ui::{Chain, CommanderTarget, NodeFormKind};

#[test]
fn only_execution_offers_closure_and_both_fixed_rungs_are_read_only() {
    assert!(!execution::read_only("planning"));
    assert!(!execution::read_only("preparation"));
    assert!(execution::read_only("execution"));
    assert!(execution::read_only("closure"));
    assert!(!execution::can_close("planning"));
    assert!(!execution::can_close("preparation"));
    assert!(execution::can_close("execution"));
    assert!(!execution::can_close("closure"));
}

#[test]
fn the_execution_scene_has_a_tree_a_roster_and_no_editing_doors() {
    let state = scene::state_for("execution").expect("the execution scene");
    let Chain::Ready(editor) = &state.chain else {
        panic!("the execution scene carries a detail");
    };
    assert_eq!(editor.detail.state, "execution");
    assert_eq!(editor.selected, Some(2), "selection is not an edit");
    assert!(!editor.detail.units.is_empty());
    assert!(!editor.detail.nodes.is_empty());
    assert!(state.readiness.is_some(), "the chip says Running");
    assert!(state.add.is_none());
    assert!(state.edit.is_none());
    assert!(state.picker.is_none());
    assert!(state.fleet.is_none());
    assert!(!state.readiness_open);
    assert!(!state.close_open);
}

#[test]
fn every_editing_entry_point_refuses_at_execution() {
    let mut state = scene::state_for("execution").expect("the execution scene");
    state.open_add(NodeFormKind::Post);
    assert!(state.add.is_none(), "no add dialog");
    state.open_edit();
    assert!(state.edit.is_none(), "no edit dialog");
    state.open_commander(CommanderTarget::Node(2), "Gugus 1".to_string());
    assert!(state.picker.is_none(), "no commander picker");
    state.open_fleet();
    assert!(state.fleet.is_none(), "no fleet sheet");
    state.open_readiness();
    assert!(!state.readiness_open, "the readiness chip is a statement");
    state.delete_selected();
    state.lift_selected();
    state.remove_from_roster(101);
    assert!(
        state.write_error.is_none(),
        "the entry points return before a refusal is invented"
    );

    state.open_close();
    assert!(state.close_open, "closure is the one move");
    state.close_close();
    assert!(!state.close_open);
}

#[test]
fn the_confirm_uses_the_contract_s_words_and_claims_no_time() {
    assert_eq!(
        execution::CONFIRM,
        "The plan is fixed and there is no reopen."
    );
    assert!(!execution::FIXED.contains("since"));
    assert!(!execution::FIXED.chars().any(|c| c.is_ascii_digit()));
    assert!(execution::FIXED.contains("execution onward"));
}

#[test]
fn a_closed_operation_still_reads_its_tree_and_roster() {
    let mut detail = scene::sample_execution_detail();
    detail.state = "closure".to_string();
    let editor = Editor::new(detail.clone());
    assert_eq!(editor.detail.state, "closure");
    assert!(
        editor.selected_node().is_some(),
        "the tree remains readable"
    );
    assert_eq!(editor.detail.units.len(), 4);
    assert!(!execution::can_close(&editor.detail.state));
}

#[test]
fn selection_survives_the_move_to_closure() {
    let mut editor = Editor::new(scene::sample_execution_detail());
    assert!(editor.select(2));
    let mut closed = editor.detail.clone();
    closed.state = "closure".to_string();
    editor.replace(closed);
    assert_eq!(editor.selected, Some(2));
    assert_eq!(editor.detail.state, "closure");
}
