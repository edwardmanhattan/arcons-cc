//! **The named states a capture renders** — the operations app's side of Rune's `AppSpec::scenes`.
//!
//! A scene is `&'static [(&'static str, fn(&mut State))]`, exactly as on the wall and the desk. The
//! register, the brief, the chain editor, the commander picker, readiness, the batch and the
//! read-only execution surface are the screens so far.

use arcons_cc::verify::Bounds;
use serde::Deserialize;

use crate::batch::{self, FleetPage, PlacementResult, PlannedUnit, Selection};
use crate::editor::Editor;
use crate::readiness::{self, CommanderCache};
use crate::register::{RegisterRow, branch_name, branch_options};
use crate::ui::{Chain, CommanderPicker, CommanderTarget, FleetSheet, Form, Screen, State};
use crate::wire::{
    Envelope, FleetUnit, Helpers, OperationSummary, OperationType, PagedEnvelope, RosterEnvelope,
    RosterReceipt, UnitClassRef, UserSummary,
};

/// One scene: a name and the function that builds its state.
pub type Scene = (&'static str, fn(&mut State));

/// Every scene the binary can render, in the order `--scenes` prints them.
pub const SCENES: &[Scene] = &[
    ("register", register),
    ("new-operation", new_operation),
    ("editor", editor),
    ("chain-edited", chain_edited),
    ("commander-picker", commander_picker),
    ("readiness", readiness_scene),
    ("add-hulls", add_hulls),
    ("add-results", add_results),
    ("execution", execution_scene),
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
const COMMANDER_103: &str = include_str!("../../../fixtures/ops/unit-103-commander.json");
const COMMANDER_104: &str = include_str!("../../../fixtures/ops/unit-104-commander.json");
const UNITS_PAGE_1: &str = include_str!("../../../fixtures/ops/units-page-1.json");
const UNIT_CLASSES: &str = include_str!("../../../fixtures/ops/unit-classes.json");
const BATCH_ADDED: &str = include_str!("../../../fixtures/ops/batch-added.json");
const OPERATION_EXECUTION: &str = include_str!("../../../fixtures/ops/operation-execution.json");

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
        (1, (26, 31), 2),
        (2, (18, 18), 0),
        (3, (12, 12), 1),
        (4, (4, 9), 0),
        (5, (22, 22), 0),
        (6, (0, 14), 3),
    ];
    let rows: Vec<RegisterRow> = operations
        .data
        .into_iter()
        .map(|summary| {
            let (placed, blocking) = counts
                .iter()
                .find(|(id, _, _)| *id == summary.id)
                .map(|(_, counts, blocking)| (Some(*counts), Some(*blocking)))
                .unwrap_or((None, None));
            RegisterRow {
                branch: branch_name(&summary, &helpers.data),
                summary,
                placed,
                blocking,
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
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    state.readiness = Some(readiness_for(&detail));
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
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    state.readiness = Some(readiness_for(&detail));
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
    state.readiness = Some(readiness_for(&detail));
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

/// The readiness panel over the recorded detail: KRI W is uncommanded and unplaced, KRI Z is
/// unplaced but commanded. The panel shows both facts in their own lists.
fn readiness_scene(state: &mut State) {
    *state = sample();
    let detail = sample_detail();
    state.screen = Screen::Operation(1);
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    state.readiness = Some(readiness_for(&detail));
    state.readiness_open = true;
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(1);
    }
}

/// The fleet sheet over the recorded detail: the four rostered hulls are dashed and disabled, two
/// available hulls are checked, and the destination is `Gugus 1`. The primary says what it will do:
/// add the two and place them.
fn add_hulls(state: &mut State) {
    *state = sample();
    let detail = sample_detail();
    state.screen = Screen::Operation(1);
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    state.readiness = Some(readiness_for(&detail));
    state.fleet_classes = sample_classes();
    let page = sample_fleet_page();
    let mut sheet = FleetSheet::new();
    sheet.units = page.units;
    sheet.page = page.pagination.current_page;
    sheet.pagination = Some(page.pagination);
    for id in [105, 106] {
        if let Some(unit) = sheet.units.iter().find(|unit| unit.id == id).cloned() {
            sheet
                .toggle(&unit)
                .expect("two hulls are well under the cap");
        }
    }
    sheet.under_post = true;
    sheet.post = Some(2);
    sheet.post_name = Some("Gugus 1".to_string());
    state.fleet = Some(sheet);
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(2);
    }
}

/// The same sheet after a partial run: KRI V is placed, KRI U was refused, and KRI Y was already in
/// the tree under `Gugus 2`, so its row offers Show. The roster add is kept; the counts behind the
/// sheet are the post-batch operation's.
fn add_results(state: &mut State) {
    *state = sample();
    let (detail, receipt) = sample_batch();
    let id = detail.id;
    state.screen = Screen::Operation(id);
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    state.readiness = Some(readiness_for(&detail));
    state.fleet_classes = sample_classes();
    let chosen = [102, 105, 106]
        .into_iter()
        .map(|id| {
            let unit = detail
                .units
                .iter()
                .find(|unit| unit.id_unit == id)
                .expect("the fixture's roster");
            PlannedUnit {
                id_unit: unit.id_unit,
                name: unit.name.clone(),
            }
        })
        .collect::<Vec<_>>();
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
                reason: "the request was refused (409)".to_string(),
            },
        ),
    ];
    let mut sheet = FleetSheet::new();
    sheet.units = sample_fleet_page().units;
    sheet.pagination = Some(sample_fleet_page().pagination);
    sheet.chosen = chosen.clone();
    sheet.selected = Selection::from_ids(chosen.iter().map(|unit| unit.id_unit));
    sheet.rows = batch::rows(&chosen, &receipt, &placements);
    sheet.receipt = Some(receipt);
    sheet.results = true;
    sheet.under_post = true;
    sheet.post = Some(2);
    sheet.post_name = Some("Gugus 1".to_string());
    state.fleet = Some(sheet);
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(7);
    }
}

/// One recorded fleet page: the CMS register's rows and its pagination block.
pub fn sample_fleet_page() -> FleetPage {
    let envelope: PagedEnvelope<Vec<FleetUnit>> =
        serde_json::from_str(UNITS_PAGE_1).expect("the fleet page fixture");
    FleetPage {
        units: envelope.data,
        pagination: envelope.metadata.expect("the fleet page describes itself"),
    }
}

/// The class vocabulary the fleet filter offers.
pub fn sample_classes() -> Vec<UnitClassRef> {
    let envelope: PagedEnvelope<Vec<UnitClassRef>> =
        serde_json::from_str(UNIT_CLASSES).expect("the class fixture");
    envelope.data
}

/// The batch's recorded answer: the operation after the roster add and the receipt the rows read.
pub fn sample_batch() -> (crate::wire::OperationDetail, RosterReceipt) {
    let envelope: RosterEnvelope = serde_json::from_str(BATCH_ADDED).expect("the batch fixture");
    (
        envelope.data,
        envelope.metadata.expect("the batch answer's receipt"),
    )
}

/// The execution surface: the same recorded operation at `execution`, with the tree and roster
/// readable and every editing affordance absent. The header's chip is `Running`, and the banner
/// carries no timestamp because the payload carries none.
fn execution_scene(state: &mut State) {
    *state = sample();
    let detail = sample_execution_detail();
    state.screen = Screen::Operation(detail.id);
    state.chain = Chain::Ready(Box::new(Editor::new(detail.clone())));
    state.readiness = Some(readiness_for(&detail));
    if let Chain::Ready(editor) = &mut state.chain {
        editor.select(2);
    }
}

/// The execution fixture: `operation-1.json` at `execution`, so the read-only scene reads the same
/// forest and roster as every other editor scene.
pub fn sample_execution_detail() -> crate::wire::OperationDetail {
    #[derive(Deserialize)]
    struct DetailEnvelope {
        data: crate::wire::OperationDetail,
    }
    let envelope: DetailEnvelope =
        serde_json::from_str(OPERATION_EXECUTION).expect("the execution fixture is an envelope");
    envelope.data
}

/// The fixture's commander cache: 103 has a current appointment, 104 has never been commanded.
pub fn sample_cache() -> CommanderCache {
    let history_103: Envelope<Vec<crate::wire::UnitCommander>> =
        serde_json::from_str(COMMANDER_103).expect("the 103 commander fixture is an envelope");
    let history_104: Envelope<Vec<crate::wire::UnitCommander>> =
        serde_json::from_str(COMMANDER_104).expect("the 104 commander fixture is an envelope");
    let mut cache = CommanderCache::default();
    cache.put(103, readiness::current(&history_103.data));
    cache.put(104, readiness::current(&history_104.data));
    cache
}

/// Readiness for a fixture detail through [`sample_cache`].
pub fn readiness_for(detail: &crate::wire::OperationDetail) -> readiness::Readiness {
    readiness::from_cache(detail, &sample_cache())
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

/// The capture bounds for a scene. No ops scene has needed an exception yet, so all nine take the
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
