//! #350's proof: the detail's forest, the three node drawings, the tidy-tree geometry, selection by
//! id across a rebuild, the keyboard map, and the force tray's counts.

use std::collections::HashSet;

use ops::editor::{self, Editor, Kind, Nav};
use ops::scene;
use ops::ui::{Chain, Screen};
use ops::wire::OperationDetail;

fn detail() -> OperationDetail {
    scene::sample_detail()
}

fn find_mut(
    nodes: &mut [ops::wire::OperationNodeSummary],
    id: i64,
) -> &mut ops::wire::OperationNodeSummary {
    fn walk(
        nodes: &mut [ops::wire::OperationNodeSummary],
        id: i64,
    ) -> Option<&mut ops::wire::OperationNodeSummary> {
        for node in nodes {
            if node.id == id {
                return Some(node);
            }
            if let Some(found) = walk(&mut node.children, id) {
                return Some(found);
            }
        }
        None
    }
    walk(nodes, id).unwrap_or_else(|| panic!("the fixture's node {id}"))
}

fn node(id: i64) -> &'static ops::wire::OperationNodeSummary {
    // The fixture lives for the whole test binary; a static makes the returned references simple and
    // still parsed from the wire's fixture rather than built in code.
    static DETAIL: std::sync::OnceLock<OperationDetail> = std::sync::OnceLock::new();
    let detail = DETAIL.get_or_init(detail);
    editor::find(&detail.nodes, id).expect("the fixture's node")
}

#[test]
fn the_fixture_is_a_forest_with_a_post_a_filled_slot_and_an_empty_slot() {
    let detail = detail();
    assert_eq!(detail.nodes.len(), 2, "two roots are a forest, not a hole");
    let root = &detail.nodes[0];
    assert_eq!(root.id, 1);
    assert_eq!(editor::kind(root), Kind::Post);
    assert_eq!(root.children.len(), 2);

    let filled = node(4);
    assert_eq!(editor::kind(filled), Kind::Hull);
    assert_eq!(filled.unit_name.as_deref(), Some("KRI X"));
    assert_eq!(filled.hull_number.as_deref(), Some("123"));

    let empty = node(6);
    assert_eq!(editor::kind(empty), Kind::Slot);
    assert!(
        empty.children.is_empty(),
        "an omitted leaf children is an array, not an Option"
    );
}

#[test]
fn children_is_an_array_and_null_is_not_one() {
    let leaf: ops::wire::OperationNodeSummary =
        serde_json::from_str(r#"{"id": 7, "name": "Gugus 4", "children": []}"#)
            .expect("the wire's array decodes");
    assert!(leaf.children.is_empty());

    let null = serde_json::from_str::<ops::wire::OperationNodeSummary>(
        r#"{"id": 7, "name": "Gugus 4", "children": null}"#,
    );
    assert!(null.is_err(), "children is an array, never null");
}

#[test]
fn every_absent_field_stays_absent_and_no_rank_defaults_to_zero() {
    let empty = node(6);
    assert_eq!(empty.parent_id, None, "a root has no parent_id");
    assert_eq!(empty.position_title, None);
    assert_eq!(empty.echelon_name, None);
    assert_eq!(empty.echelon_rank, None);
    assert_eq!(empty.id_unit, None);
    assert_eq!(empty.unit_name, None);
    assert_eq!(empty.hull_number, None);
    assert_eq!(empty.id_commander, None);
    assert_eq!(empty.commander_name, None);

    let post = node(3);
    assert_eq!(post.echelon_rank, Some(2));
    assert_eq!(editor::echelon_line(post).as_deref(), Some("Gugus · 2"));
}

#[test]
fn the_force_counts_the_roster_and_a_hull_without_a_commander_is_not_placed_with_one() {
    let mut detail = detail();
    let force = editor::force(&detail);
    assert_eq!(force.rostered, 4);
    assert_eq!(force.placed, 2);
    assert_eq!(force.unplaced, 2);
    assert_eq!(
        force
            .rows
            .iter()
            .find(|row| row.id_unit == 103)
            .map(|row| row.status),
        Some(editor::ForceStatus::Unplaced)
    );
    assert_eq!(
        force
            .rows
            .iter()
            .find(|row| row.id_unit == 101)
            .map(|row| row.commander.as_deref()),
        Some(Some("Mayor C."))
    );

    // The same hull in the tree, with its commander absent, is placed but has no commander.
    let hull = find_mut(&mut detail.nodes, 4);
    hull.commander_name = None;
    hull.id_commander = None;
    let force = editor::force(&detail);
    assert_eq!(force.placed, 2, "a placed hull is still in the tree");
    assert_eq!(
        force
            .rows
            .iter()
            .find(|row| row.id_unit == 101)
            .map(|row| row.status),
        Some(editor::ForceStatus::NoCommander)
    );
}

#[test]
fn the_layout_centres_a_parent_over_its_children_and_never_overlaps_siblings() {
    let tree = editor::layout(&detail().nodes);
    assert_eq!(tree.nodes.len(), 6);

    let root = tree.node(1).expect("root 1");
    let first = tree.node(2).expect("Gugus 1");
    let second = tree.node(3).expect("Gugus 2");
    let root_centre = root.rect.x + root.rect.w / 2.0;
    let child_centre =
        (first.rect.x + first.rect.w / 2.0 + second.rect.x + second.rect.w / 2.0) / 2.0;
    assert!(
        (root_centre - child_centre).abs() < 0.01,
        "a parent sits over the middle of its children"
    );

    let hull = tree.node(4).expect("KRI X");
    let group = tree.node(2).expect("Gugus 1");
    assert!(
        ((group.rect.x + group.rect.w / 2.0) - (hull.rect.x + hull.rect.w / 2.0)).abs() < 0.01,
        "a single child sits under its parent's centre"
    );

    let roots: Vec<_> = tree.nodes.iter().filter(|node| node.depth == 0).collect();
    assert_eq!(roots.len(), 2);
    assert!(
        roots[0].rect.right() <= roots[1].rect.x,
        "roots sit side by side, never under an invented super-root"
    );

    let mut by_depth: std::collections::BTreeMap<usize, Vec<_>> = Default::default();
    for placed in &tree.nodes {
        by_depth.entry(placed.depth).or_default().push(placed);
    }
    for (depth, row) in by_depth {
        for (i, a) in row.iter().enumerate() {
            for b in &row[i + 1..] {
                assert!(
                    a.rect.right() <= b.rect.x || b.rect.right() <= a.rect.x,
                    "two cards overlap at depth {depth}: {:?} and {:?}",
                    a.rect,
                    b.rect
                );
            }
        }
    }
}

#[test]
fn a_plate_is_as_tall_as_the_lines_it_draws() {
    let root = node(1);
    assert_eq!(
        editor::line_count(root),
        4,
        "name, title, commander, echelon"
    );
    let expected = arcons_cc::tokens::GAP * 2.0
        + 4.0 * arcons_cc::tokens::TREE_LINE
        + 3.0 * arcons_cc::tokens::CARD_GAP;
    assert!((editor::plate_height(root) - expected).abs() < 0.01);

    assert_eq!(
        editor::line_count(node(4)),
        3,
        "the hull, its commander and its hull line"
    );
    assert_eq!(editor::line_count(node(6)), 2, "the name and 'Empty slot'");
}

#[test]
fn selection_is_kept_by_id_across_a_rebuild_that_reorders_the_forest() {
    let mut editor = Editor::new(detail());
    assert_eq!(editor.selected, Some(1));
    assert!(editor.select(4));

    let mut reordered = detail();
    reordered.nodes.reverse();
    reordered.nodes[1].children.reverse();
    editor.replace(reordered);
    assert_eq!(
        editor.selected,
        Some(4),
        "a reload that moves the nodes keeps the same node selected"
    );

    let mut gone = detail();
    gone.nodes.clear();
    editor.replace(gone);
    assert_eq!(editor.selected, None);
}

#[test]
fn the_keyboard_walks_siblings_the_parent_and_the_children() {
    let nodes = &detail().nodes;
    assert_eq!(editor::step(nodes, 1, Nav::Down), Some(6));
    assert_eq!(editor::step(nodes, 6, Nav::Up), Some(1));
    assert_eq!(editor::step(nodes, 1, Nav::Home), Some(1));
    assert_eq!(editor::step(nodes, 1, Nav::End), Some(6));
    assert_eq!(editor::step(nodes, 1, Nav::Right), Some(2));
    assert_eq!(editor::step(nodes, 2, Nav::Right), Some(4));
    assert_eq!(editor::step(nodes, 4, Nav::Left), Some(2));
    assert_eq!(editor::step(nodes, 2, Nav::Down), Some(3));
    assert_eq!(editor::step(nodes, 3, Nav::Home), Some(2));
    assert_eq!(
        editor::step(nodes, 4, Nav::Right),
        None,
        "a leaf has no child"
    );
    assert_eq!(
        editor::step(nodes, 1, Nav::Up),
        None,
        "the first root is an end"
    );
}

#[test]
fn hit_testing_finds_the_card_under_the_point() {
    let tree = editor::layout(&detail().nodes);
    let mut seen = HashSet::new();
    for placed in &tree.nodes {
        let centre = [
            placed.rect.x + placed.rect.w / 2.0,
            placed.rect.y + placed.rect.h / 2.0,
        ];
        assert_eq!(tree.at(centre), Some(placed.id));
        seen.insert(placed.id);
    }
    assert_eq!(seen.len(), 6);
    assert_eq!(tree.at([-100.0, -100.0]), None);
}

#[test]
fn an_empty_forest_still_has_a_non_zero_box() {
    let tree = editor::layout(&[]);
    assert!(tree.nodes.is_empty());
    assert!(tree.width >= arcons_cc::tokens::TREE_NODE_W);
    assert!(tree.height > 0.0);
}

#[test]
fn opening_the_same_operation_keeps_its_detail_and_another_starts_a_read() {
    let mut state = scene::state_for("editor").expect("the editor scene");
    state.open_operation(1);
    let Chain::Ready(editor) = &state.chain else {
        panic!("the detail already in hand is kept");
    };
    assert_eq!(editor.selected, Some(4));
    state.open_operation(2);
    assert!(
        matches!(state.chain, Chain::Reading),
        "a different operation is read afresh"
    );
}

#[test]
fn the_editor_scene_selects_the_filled_hull_slot() {
    assert_eq!(scene::SCENES.len(), 9);
    assert_eq!(scene::SCENES[2].0, "editor");
    assert_eq!(scene::SCENES[3].0, "chain-edited");
    assert_eq!(scene::SCENES[4].0, "commander-picker");
    assert_eq!(scene::SCENES[5].0, "readiness");
    assert_eq!(scene::SCENES[6].0, "add-hulls");
    assert_eq!(scene::SCENES[7].0, "add-results");
    assert_eq!(scene::SCENES[8].0, "execution");
    let state = scene::state_for("editor").expect("the editor scene");
    assert_eq!(state.screen, Screen::Operation(1));
    assert!(state.booted, "a capture must not start a network thread");
    let Chain::Ready(editor) = state.chain else {
        panic!("the editor scene carries a detail");
    };
    assert_eq!(editor.detail.id, 1);
    assert_eq!(editor.selected, Some(4));
}
