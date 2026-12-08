//! #348's proof: the wire the register reads, the filters, the absence rules, the branch vocabulary,
//! the credential mode, and the one promise the source can check — every write is a named method.

#[cfg(unix)]
use std::path::PathBuf;

#[cfg(unix)]
use ops::deployment::{Deployment, Refused};
use ops::register::{branch_name, count_placed, visible};
use ops::scene;
use ops::wire::{Envelope, OperationSummary};

const OPERATIONS: &str = include_str!("../../../fixtures/ops/operations.json");

fn summaries() -> Vec<OperationSummary> {
    let envelope: Envelope<Vec<OperationSummary>> =
        serde_json::from_str(OPERATIONS).expect("the operations fixture is an envelope");
    envelope.data
}

#[test]
fn the_list_decodes_and_an_absent_end_stays_absent() {
    let rows = summaries();
    assert_eq!(rows.len(), 6, "the fixture holds six live operations");
    let natuna = rows.iter().find(|row| row.id == 1).expect("Natuna");
    assert_eq!(
        natuna.time_start.as_deref(),
        Some("2026-12-03T11:00:00+07:00")
    );
    assert!(natuna.time_end.is_some());
    let papua = rows.iter().find(|row| row.id == 6).expect("Papua");
    assert!(
        papua.time_end.is_none(),
        "a window still being planned has no end; it is not 1970"
    );
}

#[test]
fn the_detail_counts_only_the_hulls_actually_in_the_tree() {
    let detail = scene::sample_detail();
    assert_eq!(detail.units.len(), 4, "four hulls on the roster");
    assert_eq!(count_placed(&detail.nodes), 2, "two nodes carry a hull");
}

#[test]
fn the_register_filters_by_name_code_state_and_branch() {
    let state = scene::sample();
    assert_eq!(state.rows.len(), 6);

    let mut search = state;
    search.search.text = "natuna".to_string();
    search.refilter();
    assert_eq!(
        search
            .rows
            .iter()
            .map(|row| row.summary.id)
            .collect::<Vec<_>>(),
        vec![1, 3],
        "search reads the name and the code name, and keeps the wire order"
    );

    let mut execution = scene::sample();
    execution.state_filter = "execution".to_string();
    execution.refilter();
    assert_eq!(execution.rows.len(), 1);
    assert_eq!(execution.rows[0].summary.id, 3);

    let mut navy = scene::sample();
    navy.branch_filter = "TNI AL".to_string();
    navy.refilter();
    assert_eq!(
        navy.rows.len(),
        2,
        "Natuna Sea and Sulawesi are the AL rows"
    );

    let mut joint = scene::sample();
    joint.branch_filter = "Joint".to_string();
    joint.refilter();
    assert_eq!(joint.rows.len(), 3);
}

#[test]
fn a_branch_is_named_by_the_helper_not_by_its_id() {
    let state = scene::sample();
    let helpers = ops::wire::Helpers {
        helpers: std::collections::HashMap::new(),
    };
    let natuna = state
        .all
        .iter()
        .find(|row| row.summary.id == 1)
        .expect("Natuna");
    let natuna_sea = state
        .all
        .iter()
        .find(|row| row.summary.id == 3)
        .expect("Natuna Sea");
    assert_eq!(branch_name(&natuna.summary, &helpers), "Joint");
    assert_eq!(
        branch_name(&natuna_sea.summary, &helpers),
        "Branch 1",
        "a missing helper row names the id rather than lying with Joint"
    );
    assert_eq!(
        state
            .all
            .iter()
            .filter(|row| row.branch == "TNI AL")
            .count(),
        2
    );
}

#[test]
fn the_branch_filter_offers_joint_then_the_service_branches() {
    let state = scene::sample();
    assert_eq!(state.branch_options[0], "All branches");
    assert_eq!(state.branch_options[1], "Joint");
    assert!(state.branch_options.contains(&"TNI AL".to_string()));
    assert!(state.branch_options.contains(&"TNI AD".to_string()));
    assert!(state.branch_options.contains(&"TNI AU".to_string()));
}

#[test]
fn a_window_is_short_and_an_absent_end_is_a_dash() {
    let state = scene::sample();
    let natuna = state
        .all
        .iter()
        .find(|row| row.summary.id == 1)
        .expect("Natuna");
    assert_eq!(natuna.window_label(), "03 Dec 2026–05 Dec 2026");
    let papua = state
        .all
        .iter()
        .find(|row| row.summary.id == 6)
        .expect("Papua");
    assert_eq!(papua.window_label(), "20 Dec 2026–");
}

#[test]
fn the_operation_types_fixture_is_the_seven_joint_types() {
    let types = scene::sample_types();
    assert_eq!(types.len(), 7);
    assert!(types.iter().all(|kind| kind.is_joint));
    assert!(!types.iter().any(|kind| kind.id_name.as_deref() == Some("")));
}

#[test]
fn the_scene_lists_the_register_and_builds_six_rows() {
    assert_eq!(scene::SCENES.len(), 9);
    assert_eq!(scene::SCENES[0].0, "register");
    assert_eq!(scene::SCENES[1].0, "new-operation");
    assert_eq!(scene::SCENES[2].0, "editor");
    assert_eq!(scene::SCENES[3].0, "chain-edited");
    assert_eq!(scene::SCENES[4].0, "commander-picker");
    assert_eq!(scene::SCENES[5].0, "readiness");
    assert_eq!(scene::SCENES[6].0, "add-hulls");
    assert_eq!(scene::SCENES[7].0, "add-results");
    assert_eq!(scene::SCENES[8].0, "execution");
    let state = scene::state_for("register").expect("the register scene");
    assert_eq!(state.rows.len(), 6);
    assert!(state.booted, "a capture must not start a network thread");
    assert_eq!(state.status, ops::ui::Status::Ready);
}

#[test]
fn saved_rows_are_selectable_and_the_detail_returns() {
    let mut state = scene::sample();
    state.open_operation(3);
    assert_eq!(state.screen, ops::ui::Screen::Operation(3));
    state.back();
    assert_eq!(state.screen, ops::ui::Screen::Register);
}

#[test]
fn the_ops_client_has_only_the_named_write() {
    let source = include_str!("../src/http.rs");
    for forbidden in [
        "pub fn post(",
        "pub fn put(",
        "pub fn patch(",
        "pub fn delete(",
    ] {
        assert!(
            !source.contains(forbidden),
            "the ops client names its operations; {forbidden} is a generic write"
        );
    }
    for present in [
        "pub fn operations(",
        "pub fn operation(",
        "pub fn operation_types(",
        "pub fn helpers(",
        "pub fn viewpoint(",
        "pub fn create_operation(",
        "pub fn create_node(",
        "pub fn patch_node(",
        "pub fn delete_node(",
        "pub fn reparent_node(",
        "pub fn lift_node(",
        "pub fn place_unit(",
        "pub fn detach_unit(",
        "pub fn add_units(",
        "pub fn remove_units(",
        "pub fn remove_unit(",
        "pub fn users(",
        "pub fn unit_commanders(",
        "pub fn appoint_unit_commander(",
        "pub fn advance_operation(",
    ] {
        assert!(
            source.contains(present),
            "the ops client must expose {present}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_world_readable_credential_is_refused_before_it_is_read() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("credential-mode");
    fs::write(
        dir.join("config.toml"),
        "minos_url = \"https://minos.example.test/api/v1\"\n",
    )
    .expect("a config");
    let credential = dir.join("ops-credentials.toml");
    fs::write(&credential, "refresh_token = \"do-not-print-me\"\n").expect("a credential");
    fs::set_permissions(&credential, fs::Permissions::from_mode(0o644)).expect("mode 0644");

    match Deployment::resolve(|_| None, &dir) {
        Err(Refused::Credential(_)) => {}
        other => panic!("a 0644 credential must be refused, got {other:?}"),
    }

    fs::set_permissions(&credential, fs::Permissions::from_mode(0o600)).expect("mode 0600");
    let deployment = Deployment::resolve(|_| None, &dir).expect("a 0600 credential");
    assert!(!format!("{deployment:?}").contains("do-not-print-me"));
    assert!(
        deployment
            .minos
            .base_url()
            .starts_with("https://minos.example.test")
    );
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ops-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

#[test]
fn the_filter_keeps_the_rows_it_returns_in_wire_order() {
    let rows = scene::sample().all;
    let filtered = visible(&rows, "", "All states", "All branches");
    let ids: Vec<i64> = filtered.iter().map(|row| row.summary.id).collect();
    assert_eq!(ids, vec![1, 2, 3, 4, 5, 6]);
}
