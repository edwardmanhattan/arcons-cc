//! #353's proof: current appointments, the two readiness facts, the advance gate, an appointment
//! moving the count, and the register's readiness column.

use ops::readiness::{self, CommanderCache, CurrentCommander};
use ops::scene;
use ops::ui::Chain;
use ops::wire::{Envelope, UnitCommander};

fn history(unit: i64, user: i64, name: &str, open: bool) -> UnitCommander {
    UnitCommander {
        id_unit: unit,
        id_user: user,
        user_name: name.to_string(),
        from_at: Some("2026-12-01T08:00:00+07:00".to_string()),
        assigned_by: Some(11),
        note: None,
        to_at: (!open).then(|| "2026-12-02T08:00:00+07:00".to_string()),
    }
}

fn fixture_history(name: &str) -> Vec<UnitCommander> {
    let path = format!("{}/../../fixtures/ops/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("the commander fixture");
    let envelope: Envelope<Vec<UnitCommander>> =
        serde_json::from_str(&text).expect("a commander envelope");
    envelope.data
}

#[test]
fn a_current_appointment_is_the_entry_without_an_end_and_an_empty_list_is_none() {
    let open = fixture_history("unit-103-commander.json");
    assert_eq!(
        readiness::current(&open).map(|commander| commander.id_user),
        Some(16)
    );
    let empty = fixture_history("unit-104-commander.json");
    assert!(empty.is_empty());
    assert!(readiness::current(&empty).is_none());
    assert_eq!(
        readiness::current(&[history(1, 7, "Old", false)]).map(|c| c.id_user),
        None
    );
}

#[test]
fn readiness_keeps_blocking_and_advisory_apart() {
    let detail = scene::sample_detail();
    let readiness = scene::readiness_for(&detail);
    assert_eq!(readiness.rostered, 4);
    assert_eq!(readiness.placed, 2);
    assert_eq!(readiness.unplaced, 2);
    assert_eq!(
        readiness
            .blocking
            .iter()
            .map(|hull| hull.id_unit)
            .collect::<Vec<_>>(),
        vec![104],
        "KRI W has never been commanded"
    );
    assert_eq!(
        readiness
            .advisory
            .iter()
            .map(|hull| hull.id_unit)
            .collect::<Vec<_>>(),
        vec![103, 104],
        "the advisory list is every unplaced hull, blocking or not"
    );
    assert_eq!(readiness.chip_label(), "1 uncommanded");
    assert_eq!(readiness.fix_label(), "1 to fix");
}

#[test]
fn the_advance_is_disabled_by_the_right_gate() {
    assert!(!readiness::can_advance("planning", 1));
    assert!(readiness::can_advance("planning", 0));
    assert!(
        readiness::can_advance("preparation", 1),
        "preparation → execution has no commander gate"
    );
    assert!(!readiness::can_advance("execution", 0));
    assert!(!readiness::can_advance("closure", 0));
    assert_eq!(readiness::next_state("planning"), Some("preparation"));
    assert_eq!(readiness::next_state("preparation"), Some("execution"));
    assert_eq!(readiness::next_state("execution"), None);
}

#[test]
fn an_appointment_moves_the_blocking_count() {
    let detail = scene::sample_detail();
    let before = scene::readiness_for(&detail);
    assert_eq!(before.blocking_count(), 1);

    let mut cache = scene::sample_cache();
    cache.appointed(&history(104, 16, "Kapten F.", true));
    let after = readiness::from_cache(&detail, &cache);
    assert_eq!(after.blocking_count(), 0);
    assert_eq!(after.chip_label(), "Ready");
    assert_eq!(after.fix_label(), "Nothing to fix");
}

#[test]
fn the_register_column_is_the_same_blocking_fact() {
    let state = scene::sample();
    let row = |id: i64| {
        state
            .all
            .iter()
            .find(|row| row.summary.id == id)
            .expect("the row")
    };
    assert_eq!(row(1).readiness_label(), "2 to fix");
    assert_eq!(row(2).readiness_label(), "Ready");
    assert_eq!(row(6).readiness_label(), "3 to fix");
}

#[test]
fn the_readiness_scene_opens_the_panel_with_both_lists() {
    let state = scene::state_for("readiness").expect("the readiness scene");
    assert!(state.readiness_open);
    let readiness = state.readiness.as_ref().expect("readiness loaded");
    assert_eq!(readiness.blocking.len(), 1);
    assert_eq!(readiness.advisory.len(), 2);
    assert!(!state.can_advance(), "planning with KRI W uncommanded");
    let Chain::Ready(editor) = &state.chain else {
        panic!("the scene carries a detail");
    };
    assert_eq!(editor.detail.state, "planning");
}

#[test]
fn the_cache_distinguishes_unread_from_no_commander() {
    let mut cache = CommanderCache::default();
    assert!(cache.get(104).is_none(), "not read is not 'no commander'");
    cache.put(104, None);
    assert_eq!(cache.get(104), Some(&None));
    cache.put(
        104,
        Some(CurrentCommander {
            id_user: 16,
            name: Some("Kapten F.".to_string()),
        }),
    );
    assert_eq!(
        cache.get(104).and_then(|commander| commander.as_ref()),
        Some(&CurrentCommander {
            id_user: 16,
            name: Some("Kapten F.".to_string())
        })
    );
}
