//! **The named states a capture renders** — the operations app's side of Rune's `AppSpec::scenes`.
//!
//! A scene is `&'static [(&'static str, fn(&mut State))]`, exactly as on the wall and the desk. The
//! register, the brief, the chain editor and the commander picker are the screens so far; later
//! tickets add readiness, the batch and execution.

use arcons_cc::verify::Bounds;
use serde::Deserialize;

use crate::editor::Editor;
use crate::register::{RegisterRow, branch_name, branch_options};
use crate::ui::{Chain, CommanderPicker, CommanderTarget, Form, Screen, State};
use crate::wire::{Envelope, Helpers, OperationSummary, OperationType, UserSummary};

/// One scene: a name and the function that builds its state.
pub type Scene = (&'static str, fn(&mut State));

/// Every scene the binary can render, in the order `--scenes` prints them.
pub const SCENES: &[Scene] = &[
    ("register", register),
    ("new-operation", new_operation),
    ("editor", editor),
    ("chain-edited", chain_edited),
    ("commander-picker", commander_picker),
];

/// The fixture pinned to the Postman collection's operations examples. It is a **contract** fixture,
/// not a live recording: the backend was unavailable when this ticket was written, and
/// `fixtures/README.md` says so. A later ticket may re-record it from the wire without changing a
/// type.
const OPERATIONS: &str = include_str!("../../../fixtures/ops/operations.json");
const HELPERS: &str = include_str!("../../../fixtures/ops/helpers.json");
const TYPES: &str = include_str!("../../../fixtures/ops/operation-types.json");
const OPERATION_1: &str = include_str!("../../../fixtures/ops/operation-1.json");
const USERS: &str = include_str!("../../../fixtures/ops/users.json");

/// The scenes' fixed sample. Every value is a value, not a reading: the capture is the same picture on
/// every machine.
pub fn sample() -> State {
    let operations: Envelope<Vec<OperationSummary>> =
        serde_json::from_str(OPERATIONS).expect("the operations fixture is an envelope");
    let helpers: Envelope<Helpers> =
        serde_json::from_str(HELPERS).expect("the helpers fixture is an envelope");

    // `placed / rostered`, pinned beside the contract fixture. The real window reads each detail; this
    // capture uses the numbers the register is meant to show, not a second parser.
    let counts = [
        (1, (26, 31)),
        (2, (18, 18)),
        (3, (12, 12)),
        (4, (4, 9)),
        (5, (22, 22)),
        (6, (0, 14)),
    ];
    let rows: Vec<RegisterRow> = operations
        .data
        .into_iter()
        .map(|summary| {
            let placed = counts
                .iter()
                .find(|(id, _)| *id == summary.id)
                .map(|(_, counts)| *counts);
            RegisterRow {
                branch: branch_name(&summary, &helpers.data),
                summary,
                placed,
            }
        })
        .collect();

    let mut state = State::base();
    state.booted = true;
    state.status = crate::ui::Status::Ready;
    state.helpers = helpers.data;
    state.types = sample_types();
    state.branch_options = branch_options(&state.helpers);
    state.branch_choices = state.helpers.service_branches().to_vec();
    state.all = rows;
    state.refilter();
    state
}

/// The register at rest, with all six live operations and no filter.
fn register(state: &mut State) {
    *state = sample();
}

/// The brief, blank, with the type vocabulary loaded and the first (joint) type chosen. That is the
/// state an operator sees after pressing `New operation`: the branch is visibly absent, and the
/// preview says the new operation starts in planning with no force and no tree.
fn new_operation(state: &mut State) {
    *state = sample();
    state.screen = Screen::New;
    state.form = Form::new(state.viewpoint.as_ref());
    state.form.brief.id_operation_type = state.types.first().map(|kind| kind.id);
}

/// The editor at rest: the recorded detail's forest, the force, and the filled hull slot selected
/// so the inspector shows a commander inherited from `unit_commanders`.
fn editor(state: &mut State) {
    *state = sample();
    let detail = sample_detail();
    let id = detail.id;
    state.screen = Screen::Operation(id);
    state.chain = Chain::Ready(Box::new(Editor::new(detail)));
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(4);
    }
}

/// The editor after a placement and a re-parent: `KRI Z` fills the empty root slot, and `KRI X`
/// moves from `Gugus 1` to `Gugus 2`. The detail is still the fixture's; nothing here is a write.
fn chain_edited(state: &mut State) {
    *state = sample();
    let mut detail = sample_detail();
    crate::editor::place_unit(&mut detail, 6, 103).expect("KRI Z is on the roster");
    crate::editor::reparent_node(&mut detail.nodes, 4, 3).expect("KRI X may move under Gugus 2");
    let id = detail.id;
    state.screen = Screen::Operation(id);
    state.chain = Chain::Ready(Box::new(Editor::new(detail)));
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(6);
    }
}

/// The commander picker over `Gugus 1`, with the root's commander selected: the candidate commands
/// an ancestor, so the scene lights the line root → Gugus 1.
fn commander_picker(state: &mut State) {
    *state = sample();
    let detail = sample_detail();
    state.screen = Screen::Operation(1);
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(2);
    }
    let mut picker = CommanderPicker::new(CommanderTarget::Node(2), "Gugus 1".to_string());
    picker.users = sample_users();
    picker.selected = Some(11);
    state.picker_offset = arcons_cc::tokens::OPS_PICKER_OFFSET;
    state.commander_line = crate::editor::classify_commander(&detail.nodes, 2, 11).line;
    state.picker = Some(picker);
}

/// The user vocabulary the commander picker offers. Pinned to the contract like the operations.
pub fn sample_users() -> Vec<UserSummary> {
    let envelope: Envelope<Vec<UserSummary>> =
        serde_json::from_str(USERS).expect("the users fixture is an envelope");
    envelope.data
}

/// The current scene by name; a test can render one without a window.
pub fn state_for(name: &str) -> Option<State> {
    let scene = SCENES.iter().find(|(scene, _)| *scene == name)?;
    let mut state = State::base();
    (scene.1)(&mut state);
    Some(state)
}

/// The capture bounds for a scene. No ops scene has needed an exception yet, so all five take the
/// wall's ordinary defaults; when a CI run measures one, its number goes here beside the scene list
/// it describes.
pub fn bounds(_name: &str) -> Bounds {
    arcons_cc::verify::golden_bounds(_name)
}

/// The operation-types fixture, for the form ticket's tests and for a decode test now. Keeping the
/// parse here means the fixture is used by something, not merely committed.
pub fn sample_types() -> Vec<OperationType> {
    let envelope: Envelope<Vec<OperationType>> =
        serde_json::from_str(TYPES).expect("the operation-types fixture is an envelope");
    envelope.data
}

/// One detail fixture: the register's counts and the editor's forest are the same recording.
pub fn sample_detail() -> crate::wire::OperationDetail {
    #[derive(Deserialize)]
    struct DetailEnvelope {
        data: crate::wire::OperationDetail,
    }
    let envelope: DetailEnvelope =
        serde_json::from_str(OPERATION_1).expect("the operation fixture is an envelope");
    envelope.data
}
