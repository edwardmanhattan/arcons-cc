//! #352's proof: the rangkap line, the picker's three relations, the move pre-check, and the
//! commander-only PATCH body.

use ops::editor::{self, CommanderRelation};
use ops::scene;
use ops::ui::{Chain, CommanderTarget};
use ops::wire::{NodeCommander, OperationDetail, OperationNodeSummary};

fn fixture() -> OperationDetail {
    scene::sample_detail()
}

fn find(detail: &OperationDetail, id: i64) -> &OperationNodeSummary {
    editor::find(&detail.nodes, id).expect("the fixture's node")
}

fn find_mut(detail: &mut OperationDetail, id: i64) -> &mut OperationNodeSummary {
    editor::find_mut(&mut detail.nodes, id).expect("the fixture's node")
}

#[test]
fn a_free_person_may_be_appointed_anywhere_and_lights_only_the_target() {
    let detail = fixture();
    let rank = editor::classify_commander(&detail.nodes, 2, 99);
    assert_eq!(rank.relation, CommanderRelation::Free);
    assert_eq!(rank.line, vec![2]);
    assert!(rank.branch.is_none());
}

#[test]
fn an_ancestor_and_a_direct_child_are_on_the_same_chain() {
    let detail = fixture();
    let ancestor = editor::classify_commander(&detail.nodes, 2, 11);
    assert_eq!(ancestor.relation, CommanderRelation::OnChain);
    assert_eq!(
        ancestor.line,
        vec![1, 2],
        "the ancestor line includes the target"
    );

    let mut detail = fixture();
    find_mut(&mut detail, 2).id_commander = Some(13);
    find_mut(&mut detail, 2).commander_name = Some("Mayor C.".to_string());
    let child = editor::classify_commander(&detail.nodes, 2, 13);
    assert_eq!(child.relation, CommanderRelation::OnChain);
    assert_eq!(
        child.line,
        vec![2, 4],
        "the direct child line includes the target"
    );
}

#[test]
fn a_grandchild_is_refused_even_though_it_is_below_the_target() {
    let mut detail = fixture();
    editor::add_node(
        &mut detail.nodes,
        Some(4),
        90,
        "Gugus 4".to_string(),
        Some((13, "Mayor C.".to_string())),
    )
    .expect("a grandchild under KRI X");
    let rank = editor::classify_commander(&detail.nodes, 2, 13);
    assert_eq!(rank.relation, CommanderRelation::Elsewhere);
    assert_eq!(rank.branch.as_deref(), Some("Gugus 4"));
}

#[test]
fn two_siblings_and_an_unrelated_branch_are_second_lines() {
    let mut detail = fixture();
    find_mut(&mut detail, 4).id_commander = Some(99);
    find_mut(&mut detail, 4).commander_name = Some("Person 99".to_string());
    find_mut(&mut detail, 5).id_commander = Some(99);
    find_mut(&mut detail, 5).commander_name = Some("Person 99".to_string());
    let siblings = editor::classify_commander(&detail.nodes, 1, 99);
    assert_eq!(siblings.relation, CommanderRelation::Elsewhere);

    let mut with_target = fixture();
    find_mut(&mut with_target, 2).id_commander = Some(99);
    find_mut(&mut with_target, 3).id_commander = Some(99);
    let target_and_branch = editor::classify_commander(&with_target.nodes, 2, 99);
    assert_eq!(target_and_branch.relation, CommanderRelation::Elsewhere);
    assert_eq!(
        target_and_branch.branch.as_deref(),
        Some("Gugus 2"),
        "the branch is the other appointment, not the target"
    );

    let detail = fixture();
    let unrelated = editor::classify_commander(&detail.nodes, 2, 14);
    assert_eq!(unrelated.relation, CommanderRelation::Elsewhere);
    assert_eq!(unrelated.branch.as_deref(), Some("Gugus 2"));
}

#[test]
fn a_new_post_uses_the_parent_and_ancestors_as_its_chain() {
    let detail = fixture();
    let ancestor = editor::classify_new_post(&detail.nodes, Some(2), 11);
    assert_eq!(ancestor.relation, CommanderRelation::OnChain);
    assert!(ancestor.line.contains(&2));
    assert!(
        ancestor.line.iter().any(|id| *id < 0),
        "the virtual target is on the line"
    );

    let sibling = editor::classify_new_post(&detail.nodes, Some(2), 13);
    assert_eq!(sibling.relation, CommanderRelation::Elsewhere);
}

#[test]
fn replacing_a_commander_never_clears_one() {
    let mut detail = fixture();
    editor::set_commander(&mut detail, 2, (11, "Kol. A. S.".to_string())).expect("appoint");
    assert_eq!(find(&detail, 2).id_commander, Some(11));
    assert_eq!(
        find(&detail, 2).commander_name.as_deref(),
        Some("Kol. A. S.")
    );

    let body = NodeCommander { id_commander: 11 };
    let value = serde_json::to_value(&body).expect("a commander body");
    assert_eq!(value["id_commander"], 11);
    assert_eq!(value.as_object().map(|object| object.len()), Some(1));
}

#[test]
fn a_move_that_splits_a_commander_line_is_refused_before_the_call() {
    let mut detail = fixture();
    find_mut(&mut detail, 2).id_commander = Some(99);
    find_mut(&mut detail, 4).id_commander = Some(99);
    let reason = editor::reparent_reason(&detail.nodes, 4, 3)
        .expect("moving KRI X under Gugus 2 splits person 99's line");
    assert!(reason.to_lowercase().contains("commander"), "{reason}");
}

#[test]
fn the_picker_disables_an_elsewhere_candidate_and_names_the_branch() {
    let mut state = scene::state_for("commander-picker").expect("the commander-picker scene");
    let rank = state.commander_rank(14).expect("Mayor D.");
    assert_eq!(rank.relation, CommanderRelation::Elsewhere);
    assert_eq!(rank.branch.as_deref(), Some("Gugus 2"));
    state.preview_commander(14);
    assert_eq!(
        state.picker.as_ref().and_then(|picker| picker.selected),
        Some(11),
        "an elsewhere person cannot replace the selection"
    );
    let free = state.commander_rank(16).expect("Kapten F.");
    assert_eq!(free.relation, CommanderRelation::Free);
}

#[test]
fn the_picker_scene_lights_an_on_chain_candidate_and_the_target() {
    let state = scene::state_for("commander-picker").expect("the commander-picker scene");
    assert_eq!(state.screen, ops::ui::Screen::Operation(1));
    let Chain::Ready(editor) = &state.chain else {
        panic!("the scene carries a detail");
    };
    assert_eq!(editor.selected, Some(2));
    let picker = state.picker.as_ref().expect("the picker is open");
    assert_eq!(picker.target, CommanderTarget::Node(2));
    assert_eq!(picker.selected, Some(11));
    assert_eq!(state.commander_line, vec![1, 2]);
    assert_eq!(state.picker_candidates().len(), 6);
}
