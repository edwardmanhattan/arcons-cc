//! **The operations screen** — the register, the brief, the chain editor, the fleet sheet and the
//! read-only execution surface.
//!
//! The screen composes elements; it does not filter (that is [`crate::register::visible`]), it does not
//! read the wire (that is [`crate::http`]), and it reads no clock. A scene fixes the rows, which is what
//! makes the capture the same picture on every machine.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use arcons_cc::tokens;
use rune::{
    Align, Cx, DragPayload, El, Key, KeyEvent, PayloadHover, ScrollSpec, TextEdit, Tx, col, el,
    row, shape::Shape, spacer, text,
};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, Canvas, Card, Checkbox, DateTimeField, Dialog,
    Field, Kit, Palette, PaletteSeed, Popover, Radius, Select, Table, TableColumn, TableState,
    TableStyle, TextInput, Type, ZoomPan, root,
};

use crate::batch::{
    self, BatchRow, Destination, FleetQuery, PlacementResult, PlannedUnit, Selection,
};
use crate::brief::Brief;
use crate::editor::{self, Card as NodeCard, Editor, Kind, Nav};
use crate::execution;
use crate::http::WriteError;
use crate::readiness::{self, CommanderCache, Readiness};
use crate::register::{self, Loaded, RegisterRow, STATES};
use crate::scene::Scene;
use crate::wire::{
    CreateNode, FleetUnit, HelperRow, Helpers, OperationDetail, OperationType, Pagination,
    PatchNode, RosterReceipt, UnitClassRef, UserSummary, Viewpoint,
};

/// The window title: one window, one application, one name.
pub const TITLE: &str = "Arcons Operations";

/// Where the register's read is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// A worker is reading the list; the table is empty until it answers.
    Reading,
    /// The rows on screen are the answer.
    Ready,
    /// The read failed; the sentence is the operator's.
    Failed(String),
}

/// The app's one workspace: the register, one operation, or the brief.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Register,
    Operation(i64),
    New,
}

/// Where the open operation's chain is.
pub enum Chain {
    /// A worker is reading the detail, or the screen has just opened.
    Reading,
    /// The detail is on screen. Boxed because the detail is much larger than the other two states
    /// and the screen holds one `Chain` at a time.
    Ready(Box<Editor>),
    /// The read failed; the sentence is the operator's, and Retry asks again.
    Failed(String),
}

/// A detail read's answer, tagged with the operation it belongs to so a late answer for another
/// operation is discarded rather than drawn.
type DetailAnswer = Result<(i64, OperationDetail), (i64, String)>;

/// Which add form the inspector is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeFormKind {
    Post,
    Slot,
    Root,
}

impl NodeFormKind {
    fn title(self) -> &'static str {
        match self {
            NodeFormKind::Post => "Add post",
            NodeFormKind::Slot => "Add hull slot",
            NodeFormKind::Root => "Add root",
        }
    }
}

/// The add dialog: a name, a commander for a post, and the parent the selection fixes.
pub struct AddForm {
    pub kind: NodeFormKind,
    pub parent: Option<i64>,
    pub parent_name: String,
    pub name: TextEdit,
    pub commander: Option<i64>,
    pub commander_name: Option<String>,
    pub error: Option<String>,
    pub fields: BTreeMap<String, String>,
}

impl AddForm {
    pub fn new(kind: NodeFormKind, parent: Option<i64>, parent_name: String) -> Self {
        Self {
            kind,
            parent,
            parent_name,
            name: TextEdit::default(),
            commander: None,
            commander_name: None,
            error: None,
            fields: BTreeMap::new(),
        }
    }
}

/// What a commander picker is appointing to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommanderTarget {
    /// Replace the commander of an existing post.
    Node(i64),
    /// Choose the commander for a post the add dialog is about to create.
    NewPost { parent: Option<i64> },
    /// A hull's standing appointment, read from `unit_commanders`. The tree's rangkap rule does
    /// not apply here.
    Unit(i64),
}

/// The commander dialog: a search, the candidates and their relationship to the target.
pub struct CommanderPicker {
    pub target: CommanderTarget,
    pub target_name: String,
    pub search: TextEdit,
    pub users: Vec<UserSummary>,
    pub selected: Option<i64>,
    pub loading: bool,
    pub error: Option<String>,
    pub fields: BTreeMap<String, String>,
    inbox: Option<Receiver<Result<Vec<UserSummary>, String>>>,
}

impl CommanderPicker {
    pub fn new(target: CommanderTarget, target_name: String) -> Self {
        Self {
            target,
            target_name,
            search: TextEdit::default(),
            users: Vec::new(),
            selected: None,
            loading: false,
            error: None,
            fields: BTreeMap::new(),
            inbox: None,
        }
    }
}

/// The fleet sheet: the CMS register one page at a time, the selection across those pages, the
/// destination, and the per-hull answer. The results are the same screen, not a second dialog: a
/// partial run must keep its receipt and its rows together.
pub struct FleetSheet {
    pub search: TextEdit,
    pub branch: String,
    pub branch_id: Option<i64>,
    pub class: String,
    pub class_id: Option<i64>,
    pub branch_open: bool,
    pub class_open: bool,
    pub under_post: bool,
    pub post: Option<i64>,
    pub post_name: Option<String>,
    pub post_open: bool,
    pub units: Vec<FleetUnit>,
    pub page: u32,
    pub pagination: Option<Pagination>,
    /// The ids, for the cap and the body.
    pub selected: Selection,
    /// The selected hulls' names, across pages, in the order they were checked.
    pub chosen: Vec<PlannedUnit>,
    pub loading: bool,
    pub error: Option<String>,
    pub running: bool,
    pub retrying: Option<i64>,
    pub rows: Vec<BatchRow>,
    pub receipt: Option<RosterReceipt>,
    pub results: bool,
    pub run_error: Option<String>,
    inbox: Option<Receiver<Result<batch::FleetPage, String>>>,
    run_inbox: Option<Receiver<Result<batch::BatchRun, WriteError>>>,
    retry_inbox: Option<Receiver<Result<batch::RetryRun, WriteError>>>,
}

impl Default for FleetSheet {
    fn default() -> Self {
        Self::new()
    }
}

impl FleetSheet {
    pub fn new() -> Self {
        Self {
            search: TextEdit::default(),
            branch: "All branches".to_string(),
            branch_id: None,
            class: "All classes".to_string(),
            class_id: None,
            branch_open: false,
            class_open: false,
            under_post: false,
            post: None,
            post_name: None,
            post_open: false,
            units: Vec::new(),
            page: 1,
            pagination: None,
            selected: Selection::default(),
            chosen: Vec::new(),
            loading: false,
            error: None,
            running: false,
            retrying: None,
            rows: Vec::new(),
            receipt: None,
            results: false,
            run_error: None,
            inbox: None,
            run_inbox: None,
            retry_inbox: None,
        }
    }

    /// Where the batch will put the hulls. Under a post is only answered once a post is chosen.
    pub fn destination(&self) -> Option<Destination> {
        if !self.under_post {
            return Some(Destination::RosterOnly);
        }
        let node = self.post?;
        let name = self.post_name.clone()?;
        Some(Destination::UnderPost { node, name })
    }

    /// Check or uncheck a hull, keeping the names across pages and the 500 cap.
    pub fn toggle(&mut self, unit: &FleetUnit) -> Result<(), String> {
        self.selected.toggle(unit.id)?;
        if self.selected.contains(unit.id) {
            self.chosen.push(PlannedUnit::from(unit));
        } else {
            self.chosen.retain(|chosen| chosen.id_unit != unit.id);
        }
        Ok(())
    }

    pub fn chosen_ids(&self) -> Vec<i64> {
        self.chosen.iter().map(|unit| unit.id_unit).collect()
    }
}

/// The edit dialog: the two optional fields and the name, and nothing else.
pub struct EditForm {
    pub node: i64,
    pub name: TextEdit,
    pub icon: TextEdit,
    pub note: TextEdit,
    pub error: Option<String>,
    pub fields: BTreeMap<String, String>,
}

/// One node being dragged, by id. The id is the payload's whole identity: a stale drag for a
/// node the operation no longer holds is refused by the target, not applied to a neighbour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeDrag {
    pub id: i64,
}

/// One hull being dragged out of the force tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HullDrag {
    pub id_unit: i64,
}

/// A drop target the pointer can be over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget {
    Node(i64),
    Root,
    Tray,
}

/// What the hover phase is saying: the target, and why the drop would be refused.
#[derive(Debug, Clone, PartialEq)]
pub struct DropHover {
    pub target: DropTarget,
    pub reason: Option<String>,
}

/// Why a write is in flight, so a failed add/edit can keep its form and its field sentences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteOrigin {
    Add,
    Edit,
    Commander,
    Advance,
    Close,
    Canvas,
}

/// The operation before a write, and what it was doing. The camera is never in here: it lives on
/// the screen and a whole-operation response must not reset it.
struct PendingWrite {
    operation: i64,
    previous: OperationDetail,
    selected: Option<i64>,
    add_name: Option<String>,
    origin: WriteOrigin,
}

/// One typed write. The body types are the contract's; there is no generic value anywhere.
enum WriteRequest {
    Add {
        operation: i64,
        body: CreateNode,
    },
    Patch {
        operation: i64,
        node: i64,
        body: PatchNode,
    },
    Commander {
        operation: i64,
        node: i64,
        commander: i64,
    },
    Delete {
        operation: i64,
        node: i64,
    },
    Reparent {
        operation: i64,
        node: i64,
        parent: i64,
    },
    Lift {
        operation: i64,
        node: i64,
    },
    Place {
        operation: i64,
        node: i64,
        unit: i64,
    },
    Detach {
        operation: i64,
        node: i64,
    },
    RemoveUnit {
        operation: i64,
        unit: i64,
    },
    Advance {
        operation: i64,
        state: String,
    },
}

impl WriteRequest {
    fn send(self, client: &mut crate::http::Client) -> Result<OperationDetail, WriteError> {
        match self {
            WriteRequest::Add { operation, body } => client.create_node(operation, &body),
            WriteRequest::Patch {
                operation,
                node,
                body,
            } => client.patch_node(operation, node, &body),
            WriteRequest::Commander {
                operation,
                node,
                commander,
            } => client.set_commander(operation, node, commander),
            WriteRequest::Delete { operation, node } => client.delete_node(operation, node),
            WriteRequest::Reparent {
                operation,
                node,
                parent,
            } => client.reparent_node(operation, node, parent),
            WriteRequest::Lift { operation, node } => client.lift_node(operation, node),
            WriteRequest::Place {
                operation,
                node,
                unit,
            } => client.place_unit(operation, node, unit),
            WriteRequest::Detach { operation, node } => client.detach_unit(operation, node),
            WriteRequest::RemoveUnit { operation, unit } => client.remove_unit(operation, unit),
            WriteRequest::Advance { operation, state } => {
                client.advance_operation(operation, &state)
            }
        }
    }
}

/// The new-operation form's widget state: the values, the two open selects, the sentences Minos sent
/// back, and the worker that is creating it.
pub struct Form {
    pub brief: Brief,
    pub type_open: bool,
    pub branch_open: bool,
    pub error: Option<String>,
    pub errors: BTreeMap<String, String>,
    pub saving: bool,
    inbox: Option<Receiver<Result<OperationDetail, WriteError>>>,
}

impl Form {
    pub fn new(viewpoint: Option<&Viewpoint>) -> Self {
        Self {
            brief: Brief::new(viewpoint),
            type_open: false,
            branch_open: false,
            error: None,
            errors: BTreeMap::new(),
            saving: false,
            inbox: None,
        }
    }

    /// Validate and send on a worker. A local refusal never starts the thread; a server refusal comes
    /// back through [`Form::answered`] with the fields it named.
    fn start_create(&mut self, types: &[OperationType]) {
        if self.saving {
            return;
        }
        self.error = None;
        self.errors.clear();
        let body = match self.brief.body(types) {
            Ok(body) => body,
            Err(error) => {
                self.error = Some(error.message);
                self.errors = error.fields;
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        self.inbox = Some(rx);
        self.saving = true;
        std::thread::spawn(move || {
            let result = match crate::http::Client::connect() {
                Ok(mut client) => client.create_operation(&body),
                Err(error) => Err(WriteError::from(error)),
            };
            let _ = tx.send(result);
        });
    }

    /// The worker's answer, if it has one. The caller applies it to the screen.
    fn answered(&mut self) -> Option<Result<OperationDetail, WriteError>> {
        let inbox = self.inbox.as_ref()?;
        match inbox.try_recv() {
            Ok(result) => {
                self.inbox = None;
                self.saving = false;
                Some(result)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.inbox = None;
                self.saving = false;
                Some(Err(WriteError::new("the create ended without an answer")))
            }
        }
    }
}

/// Everything the screen draws from. A scene fixes it; the view only reads it.
pub struct State {
    pub kit: Kit,
    pub table: TableState,
    pub search: TextEdit,
    pub state_filter: String,
    pub branch_filter: String,
    pub state_open: bool,
    pub branch_open: bool,
    pub branch_options: Vec<String>,
    /// Every loaded row, before the filters.
    pub all: Vec<RegisterRow>,
    /// The rows the table draws.
    pub rows: Vec<RegisterRow>,
    pub status: Status,
    pub screen: Screen,
    /// The branch vocabulary the register and the brief share.
    pub helpers: Helpers,
    pub types: Vec<OperationType>,
    pub viewpoint: Option<Viewpoint>,
    pub branch_choices: Vec<HelperRow>,
    pub form: Form,
    /// The open operation's detail, or the read that will fill it.
    pub chain: Chain,
    /// The chain canvas' pan and zoom. It belongs to the screen, not to one detail: opening another
    /// operation starts fitted again.
    pub chain_zoom: ZoomPan,
    /// What the last layout pass measured for the canvas. A capture starts with a roomy default and
    /// the first real frame corrects it before the snapshot.
    pub chain_size: [f32; 2],
    /// The add and edit dialogs; at most one is open.
    pub add: Option<AddForm>,
    pub edit: Option<EditForm>,
    /// The commander picker over the editor.
    pub picker: Option<CommanderPicker>,
    /// The picker's movable offset; the scene shifts it right so the lit line is visible.
    pub picker_offset: [f32; 2],
    /// The open operation's readiness, the cache it was read through, and the panel's state.
    pub readiness: Option<Readiness>,
    pub commander_cache: CommanderCache,
    pub readiness_error: Option<String>,
    pub readiness_open: bool,
    pub advance_error: Option<WriteError>,
    /// The closure confirm, its refusal, and the state the confirm is about.
    pub close_open: bool,
    pub close_error: Option<WriteError>,
    /// A hull appointment's answer, off the UI thread.
    appointment_pending: bool,
    appointment_inbox: Option<Receiver<Result<crate::wire::UnitCommander, WriteError>>>,
    readiness_inbox: Option<Receiver<Result<(Readiness, CommanderCache), String>>>,
    /// The fleet sheet, the classes its filter offers, and the class read's state.
    pub fleet: Option<FleetSheet>,
    pub fleet_classes: Vec<UnitClassRef>,
    pub fleet_classes_error: Option<String>,
    fleet_classes_inbox: Option<Receiver<Result<Vec<UnitClassRef>, String>>>,
    /// The line the selected candidate lights through the tree.
    pub commander_line: Vec<i64>,
    /// The force row whose menu is open.
    pub remove_menu: Option<i64>,
    /// What the pointer is over while a typed payload is in flight.
    pub drop: Option<DropHover>,
    /// The last write's sentence, or its field sentences.
    pub write_error: Option<WriteError>,
    pending_write: Option<PendingWrite>,
    write_inbox: Option<Receiver<Result<OperationDetail, WriteError>>>,
    /// A capture is built from a fixture and must not start a network thread.
    pub booted: bool,
    inbox: Option<Receiver<Result<Loaded, String>>>,
    detail_inbox: Option<Receiver<DetailAnswer>>,
}

impl State {
    /// The state every scene and window starts from, with no rows.
    pub fn base() -> Self {
        Self {
            kit: kit(),
            table: TableState::new(),
            search: TextEdit::default(),
            state_filter: "All states".to_string(),
            branch_filter: "All branches".to_string(),
            state_open: false,
            branch_open: false,
            branch_options: vec!["All branches".to_string(), "Joint".to_string()],
            all: Vec::new(),
            rows: Vec::new(),
            status: Status::Reading,
            screen: Screen::Register,
            helpers: Helpers::default(),
            types: Vec::new(),
            viewpoint: None,
            branch_choices: Vec::new(),
            form: Form::new(None),
            chain: Chain::Reading,
            chain_zoom: ZoomPan::new(),
            chain_size: [900.0, 600.0],
            add: None,
            edit: None,
            picker: None,
            picker_offset: [0.0, 0.0],
            readiness: None,
            commander_cache: CommanderCache::default(),
            readiness_error: None,
            readiness_open: false,
            advance_error: None,
            close_open: false,
            close_error: None,
            appointment_pending: false,
            appointment_inbox: None,
            readiness_inbox: None,
            fleet: None,
            fleet_classes: Vec::new(),
            fleet_classes_error: None,
            fleet_classes_inbox: None,
            commander_line: Vec::new(),
            remove_menu: None,
            drop: None,
            write_error: None,
            pending_write: None,
            write_inbox: None,
            booted: false,
            inbox: None,
            detail_inbox: None,
        }
    }

    /// The window's first state. The first frame paints "reading" and the poll after it starts the
    /// worker, so the UI thread never makes the request.
    pub fn open() -> Self {
        let mut state = Self::base();
        state.status = Status::Reading;
        state
    }

    /// Apply the filters to the loaded rows.
    pub fn refilter(&mut self) {
        self.rows = register::visible(
            &self.all,
            &self.search.text,
            &self.state_filter,
            &self.branch_filter,
        );
    }

    /// Open one operation's chain. A detail already in hand is kept; otherwise `poll` starts the
    /// read off the UI thread.
    pub fn open_operation(&mut self, id: i64) {
        let already = matches!(&self.chain, Chain::Ready(editor) if editor.detail.id == id);
        self.screen = Screen::Operation(id);
        if !already {
            self.chain = Chain::Reading;
            self.chain_zoom = ZoomPan::new();
        }
        self.add = None;
        self.edit = None;
        self.picker = None;
        self.picker_offset = [0.0, 0.0];
        self.commander_line.clear();
        self.readiness = None;
        self.commander_cache = CommanderCache::default();
        self.readiness_error = None;
        self.readiness_open = false;
        self.advance_error = None;
        self.close_open = false;
        self.close_error = None;
        self.fleet = None;
        self.remove_menu = None;
        self.drop = None;
    }

    /// Ask for the detail again after a failed read.
    pub fn retry_detail(&mut self) {
        self.chain = Chain::Reading;
        self.chain_zoom = ZoomPan::new();
    }

    /// Has the open operation asked for readiness and no worker is reading it?
    fn readiness_if_needed(&mut self) -> bool {
        if self.readiness.is_some()
            || self.readiness_error.is_some()
            || self.readiness_inbox.is_some()
        {
            return false;
        }
        let Some(editor) = self.editor() else {
            return false;
        };
        let detail = editor.detail.clone();
        let (tx, rx) = mpsc::channel();
        self.readiness_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .and_then(|mut client| {
                    let mut cache = CommanderCache::default();
                    let readiness = readiness::read(&mut client, &detail, &mut cache)?;
                    Ok((readiness, cache))
                })
                .map_err(|error| error.message);
            let _ = tx.send(result);
        });
        true
    }

    fn readiness_answered(&mut self) -> bool {
        let Some(inbox) = &self.readiness_inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok((readiness, cache))) => {
                self.readiness = Some(readiness);
                self.commander_cache = cache;
                self.readiness_error = None;
                self.readiness_inbox = None;
                true
            }
            Ok(Err(message)) => {
                self.readiness_error = Some(message);
                self.readiness_inbox = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.readiness_error =
                    Some("the readiness read ended without an answer".to_string());
                self.readiness_inbox = None;
                true
            }
        }
    }

    pub fn open_readiness(&mut self) {
        if self.read_only() {
            return;
        }
        self.readiness_open = true;
        self.advance_error = None;
    }

    pub fn close_readiness(&mut self) {
        self.readiness_open = false;
        self.advance_error = None;
    }

    /// The next rung, with the state that unlocks it.
    pub fn next_state(&self) -> Option<&'static str> {
        self.editor()
            .and_then(|editor| readiness::next_state(&editor.detail.state))
    }

    /// Can the panel's Advance be pressed?
    pub fn can_advance(&self) -> bool {
        let Some(editor) = self.editor() else {
            return false;
        };
        let Some(readiness) = &self.readiness else {
            return false;
        };
        readiness::can_advance(&editor.detail.state, readiness.blocking_count())
    }

    /// Move one rung. The server decides; this only offers the next state.
    pub fn advance(&mut self) {
        if self.pending_write.is_some() || !self.can_advance() {
            return;
        }
        let Some(editor) = self.editor() else {
            return;
        };
        let operation = editor.detail.id;
        let Some(state) = readiness::next_state(&editor.detail.state) else {
            return;
        };
        self.advance_error = None;
        self.start_write(
            WriteRequest::Advance {
                operation,
                state: state.to_string(),
            },
            WriteOrigin::Advance,
            None,
            |_| {},
        );
    }

    /// Whether the open operation is past the editable rungs.
    fn read_only(&self) -> bool {
        self.editor()
            .is_some_and(|editor| execution::read_only(&editor.detail.state))
    }

    /// Open the closure confirm from execution. The contract offers no other move at this rung.
    pub fn open_close(&mut self) {
        if self.pending_write.is_some() {
            return;
        }
        let can = self
            .editor()
            .is_some_and(|editor| execution::can_close(&editor.detail.state));
        if !can {
            return;
        }
        self.close_open = true;
        self.close_error = None;
    }

    pub fn close_close(&mut self) {
        if self.pending_write.is_some() {
            return;
        }
        self.close_open = false;
        self.close_error = None;
    }

    /// `POST /operations/{id}/state {state: "closure"}`. A 200 replaces the whole operation; a 400 or
    /// 409 stays in the confirm with its sentence.
    pub fn confirm_close(&mut self) {
        if self.pending_write.is_some() {
            return;
        }
        let Some(editor) = self.editor() else {
            return;
        };
        if !execution::can_close(&editor.detail.state) {
            return;
        }
        let operation = editor.detail.id;
        self.close_error = None;
        self.start_write(
            WriteRequest::Advance {
                operation,
                state: "closure".to_string(),
            },
            WriteOrigin::Close,
            None,
            |_| {},
        );
    }

    /// Open the people picker for a hull's standing appointment. It is not the post picker's
    /// rangkap rule; the two are different routes and different rules.
    pub fn appoint_hull(&mut self, unit: i64, name: String) {
        self.open_commander(CommanderTarget::Unit(unit), format!("{name}'s commander"));
    }

    fn start_unit_appointment(&mut self, unit: i64, user: i64) {
        if self.appointment_pending {
            return;
        }
        self.appointment_pending = true;
        if let Some(picker) = &mut self.picker {
            picker.error = None;
            picker.fields.clear();
        }
        let (tx, rx) = mpsc::channel();
        self.appointment_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .map_err(WriteError::from)
                .and_then(|mut client| client.appoint_unit_commander(unit, user, ""));
            let _ = tx.send(result);
        });
    }

    fn appointment_answered(&mut self) -> bool {
        let Some(inbox) = &self.appointment_inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(commander)) => {
                self.appointment_pending = false;
                self.appointment_inbox = None;
                self.commander_cache.appointed(&commander);
                let detail = if let Some(editor) = self.editor_mut() {
                    if let Some(node) =
                        editor::find_unit_mut(&mut editor.detail.nodes, commander.id_unit)
                    {
                        node.id_commander = Some(commander.id_user);
                        node.commander_name = Some(commander.user_name.clone());
                    }
                    Some(editor.detail.clone())
                } else {
                    None
                };
                if let Some(detail) = detail {
                    self.readiness = Some(readiness::from_cache(&detail, &self.commander_cache));
                }
                self.picker = None;
                self.commander_line.clear();
                self.readiness_error = None;
                self.advance_error = None;
                true
            }
            Ok(Err(error)) => {
                self.appointment_pending = false;
                self.appointment_inbox = None;
                if let Some(picker) = &mut self.picker {
                    picker.error = Some(error.message.clone());
                    picker.fields = error.fields.clone();
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.appointment_pending = false;
                self.appointment_inbox = None;
                if let Some(picker) = &mut self.picker {
                    picker.error = Some("the appointment ended without an answer".to_string());
                }
                true
            }
        }
    }

    /// The open editor, if the detail has answered.
    fn editor(&self) -> Option<&Editor> {
        match &self.chain {
            Chain::Ready(editor) => Some(editor),
            _ => None,
        }
    }

    fn editor_mut(&mut self) -> Option<&mut Editor> {
        match &mut self.chain {
            Chain::Ready(editor) => Some(editor),
            _ => None,
        }
    }

    /// Start an add. A post or a slot hangs under the selected node; a root has no parent.
    pub fn open_add(&mut self, kind: NodeFormKind) {
        if self.read_only() {
            return;
        }
        let (parent, parent_name) = match kind {
            NodeFormKind::Root => (None, "Top level".to_string()),
            _ => match self.editor().and_then(Editor::selected_node) {
                Some(node) => (Some(node.id), node.name.clone()),
                None => {
                    self.refuse("Select the parent node first.");
                    return;
                }
            },
        };
        self.add = Some(AddForm::new(kind, parent, parent_name));
        self.edit = None;
        self.write_error = None;
    }

    pub fn close_add(&mut self) {
        self.add = None;
    }

    /// Open the commander picker for an existing post or for the post the add dialog is making.
    pub fn open_commander(&mut self, target: CommanderTarget, target_name: String) {
        if self.read_only() {
            return;
        }
        self.picker = Some(CommanderPicker::new(target, target_name));
        self.picker_offset = [0.0, 0.0];
        self.commander_line.clear();
        self.write_error = None;
        self.start_user_search("");
    }

    pub fn close_commander(&mut self) {
        self.picker = None;
        self.commander_line.clear();
    }

    /// Open the fleet sheet. The force is fixed once execution begins, so the button is refused
    /// before the request rather than explained after it.
    pub fn open_fleet(&mut self) {
        if self.read_only() {
            return;
        }
        let Some(editor) = self.editor() else {
            return;
        };
        if !matches!(editor.detail.state.as_str(), "planning" | "preparation") {
            self.refuse("The force is fixed once execution begins.");
            return;
        }
        self.fleet = Some(FleetSheet::new());
        self.write_error = None;
        self.start_fleet_read(1);
        if self.fleet_classes.is_empty() && self.fleet_classes_inbox.is_none() {
            self.start_fleet_class_read();
        }
    }

    pub fn close_fleet(&mut self) {
        if self
            .fleet
            .as_ref()
            .is_some_and(|sheet| sheet.running || sheet.retrying.is_some())
        {
            return;
        }
        self.fleet = None;
    }

    /// Read one fleet page off the UI thread. The query is the sheet's own filters.
    fn start_fleet_read(&mut self, page: u32) {
        let Some(sheet) = &mut self.fleet else {
            return;
        };
        sheet.page = page.max(1);
        sheet.loading = true;
        sheet.error = None;
        let query = FleetQuery {
            search: sheet.search.text.clone(),
            branch: sheet.branch_id,
            class: sheet.class_id,
            page: sheet.page,
        };
        let (tx, rx) = mpsc::channel();
        sheet.inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .and_then(|mut client| client.fleet(&query))
                .map_err(|error| error.message);
            let _ = tx.send(result);
        });
    }

    pub fn search_fleet(&mut self) {
        self.start_fleet_read(1);
    }

    pub fn fleet_page(&mut self, delta: i32) {
        let Some(sheet) = &self.fleet else {
            return;
        };
        let page = if delta < 0 {
            sheet.page.saturating_sub(1).max(1)
        } else {
            sheet.page + 1
        };
        self.start_fleet_read(page);
    }

    pub fn fleet_branch(&mut self, value: &str) {
        let (name, id) = if value == "All branches" {
            ("All branches".to_string(), None)
        } else {
            match self.branch_choices.iter().find(|row| row.name == value) {
                Some(branch) => (branch.name.clone(), Some(branch.id)),
                None => ("All branches".to_string(), None),
            }
        };
        if let Some(sheet) = &mut self.fleet {
            sheet.branch = name;
            sheet.branch_id = id;
            sheet.branch_open = false;
        }
        self.start_fleet_read(1);
    }

    pub fn fleet_class(&mut self, value: &str) {
        let (name, id) = if value == "All classes" {
            ("All classes".to_string(), None)
        } else {
            match self.fleet_classes.iter().find(|class| class.name == value) {
                Some(class) => (class.name.clone(), Some(class.id)),
                None => ("All classes".to_string(), None),
            }
        };
        if let Some(sheet) = &mut self.fleet {
            sheet.class = name;
            sheet.class_id = id;
            sheet.class_open = false;
        }
        self.start_fleet_read(1);
    }

    /// Check one hull. A hull already on the roster is never offered, so it never reaches here.
    pub fn toggle_fleet_unit(&mut self, unit: FleetUnit) {
        let Some(sheet) = &mut self.fleet else {
            return;
        };
        if let Err(message) = sheet.toggle(&unit) {
            sheet.error = Some(message);
        }
    }

    pub fn fleet_destination(&mut self, under_post: bool) {
        let Some(sheet) = &mut self.fleet else {
            return;
        };
        sheet.under_post = under_post;
        if !under_post {
            sheet.post = None;
            sheet.post_name = None;
        }
    }

    /// Choose a post by its name. Two posts that share a name are still two nodes; the first in the
    /// tree's order wins, and the select's value is the name the operator read.
    pub fn fleet_post(&mut self, value: &str) {
        let Some(detail) = self.editor().map(|editor| editor.detail.clone()) else {
            return;
        };
        let post = batch::posts(&detail)
            .into_iter()
            .find(|post| post.name == value);
        if let Some(sheet) = &mut self.fleet {
            sheet.post_open = false;
            sheet.post = post.as_ref().map(|post| post.node);
            sheet.post_name = post.map(|post| post.name);
        }
    }

    /// Send the roster add and then the placements. One worker; the UI thread never blocks.
    pub fn submit_fleet(&mut self) {
        let Some(editor) = self.editor() else {
            return;
        };
        let operation = editor.detail.id;
        let detail = editor.detail.clone();
        let Some((destination, selected)) = self.fleet.as_ref().and_then(|sheet| {
            if sheet.running || sheet.retrying.is_some() || sheet.selected.is_empty() {
                return None;
            }
            sheet
                .destination()
                .map(|destination| (destination, sheet.chosen.clone()))
        }) else {
            return;
        };
        let sheet = self.fleet.as_mut().expect("the sheet");
        sheet.running = true;
        sheet.run_error = None;
        let (tx, rx) = mpsc::channel();
        sheet.run_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .map_err(WriteError::from)
                .and_then(|mut client| {
                    let _ = operation;
                    batch::run(&mut client, &detail, &selected, &destination)
                });
            let _ = tx.send(result);
        });
    }

    /// Apply the batch's answer: the receipt, one row per selected hull, and the operation as the
    /// last successful write left it. A roster change invalidates readiness.
    fn fleet_run_answered(&mut self) -> bool {
        let Some(inbox) = self
            .fleet
            .as_ref()
            .and_then(|sheet| sheet.run_inbox.as_ref())
        else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(run)) => {
                let chosen = self
                    .fleet
                    .as_ref()
                    .map(|sheet| sheet.chosen.clone())
                    .unwrap_or_default();
                if let Some(sheet) = &mut self.fleet {
                    sheet.running = false;
                    sheet.run_inbox = None;
                    sheet.receipt = Some(run.receipt.clone());
                    sheet.rows = batch::rows(&chosen, &run.receipt, &run.placements);
                    sheet.results = true;
                    sheet.run_error = None;
                }
                if let Some(editor) = self.editor_mut() {
                    editor.replace(run.detail);
                }
                self.readiness = None;
                self.readiness_error = None;
                true
            }
            Ok(Err(error)) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.running = false;
                    sheet.run_inbox = None;
                    sheet.run_error = Some(error.message);
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.running = false;
                    sheet.run_inbox = None;
                    sheet.run_error = Some(
                        "the batch ended without an answer; the roster is as it was".to_string(),
                    );
                }
                true
            }
        }
    }

    /// Retry one unconfirmed placement. The worker re-reads the operation first; the roster add is
    /// never repeated.
    pub fn retry_fleet(&mut self, unit: i64) {
        let Some(editor) = self.editor() else {
            return;
        };
        let operation = editor.detail.id;
        let Some(sheet) = &self.fleet else {
            return;
        };
        if sheet.running || sheet.retrying.is_some() {
            return;
        }
        let Some(row) = sheet.rows.iter().find(|row| row.id_unit == unit) else {
            return;
        };
        if !row.can_retry() {
            return;
        }
        let created = row.retry_node();
        let Some(planned) = sheet
            .chosen
            .iter()
            .find(|chosen| chosen.id_unit == unit)
            .cloned()
        else {
            return;
        };
        let Some(destination) = sheet.destination() else {
            return;
        };
        let sheet = self.fleet.as_mut().expect("the sheet");
        sheet.retrying = Some(unit);
        let (tx, rx) = mpsc::channel();
        sheet.retry_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .map_err(WriteError::from)
                .and_then(|mut client| {
                    batch::retry(&mut client, operation, &planned, &destination, created)
                });
            let _ = tx.send(result);
        });
    }

    fn fleet_retry_answered(&mut self) -> bool {
        let Some(inbox) = self
            .fleet
            .as_ref()
            .and_then(|sheet| sheet.retry_inbox.as_ref())
        else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(run)) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.retrying = None;
                    sheet.retry_inbox = None;
                    if let Some(row) = sheet.rows.iter_mut().find(|row| row.id_unit == run.unit) {
                        row.result = run.result;
                    }
                }
                if let Some(editor) = self.editor_mut() {
                    editor.replace(run.detail);
                }
                self.readiness = None;
                self.readiness_error = None;
                true
            }
            Ok(Err(error)) => {
                let unit = self.fleet.as_ref().and_then(|sheet| sheet.retrying);
                if let Some(sheet) = &mut self.fleet {
                    sheet.retrying = None;
                    sheet.retry_inbox = None;
                    if let Some(row) =
                        unit.and_then(|unit| sheet.rows.iter_mut().find(|row| row.id_unit == unit))
                    {
                        row.result = PlacementResult::Unconfirmed {
                            reason: error.message.clone(),
                            node: row.retry_node(),
                        };
                    }
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.retrying = None;
                    sheet.retry_inbox = None;
                    sheet.run_error = Some("the retry ended without an answer".to_string());
                }
                true
            }
        }
    }

    /// Select the node a conflict named and put the sheet away.
    pub fn show_fleet_node(&mut self, node: i64) {
        let Some(editor) = self.editor_mut() else {
            return;
        };
        if editor.select(node) {
            self.fleet = None;
        }
    }

    fn fleet_answered(&mut self) -> bool {
        let Some(inbox) = self.fleet.as_ref().and_then(|sheet| sheet.inbox.as_ref()) else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(page)) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.loading = false;
                    sheet.inbox = None;
                    sheet.page = page.pagination.current_page;
                    sheet.pagination = Some(page.pagination);
                    sheet.units = page.units;
                    sheet.error = None;
                }
                true
            }
            Ok(Err(message)) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.loading = false;
                    sheet.inbox = None;
                    sheet.error = Some(message);
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                if let Some(sheet) = &mut self.fleet {
                    sheet.loading = false;
                    sheet.inbox = None;
                    sheet.error = Some("the fleet read ended without an answer".to_string());
                }
                true
            }
        }
    }

    fn start_fleet_class_read(&mut self) {
        if self.fleet_classes_inbox.is_some() {
            return;
        }
        self.fleet_classes_error = None;
        let (tx, rx) = mpsc::channel();
        self.fleet_classes_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .and_then(|mut client| client.unit_classes())
                .map_err(|error| error.message);
            let _ = tx.send(result);
        });
    }

    fn fleet_classes_answered(&mut self) -> bool {
        let Some(inbox) = &self.fleet_classes_inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(classes)) => {
                self.fleet_classes = classes;
                self.fleet_classes_error = None;
                self.fleet_classes_inbox = None;
                true
            }
            Ok(Err(message)) => {
                self.fleet_classes_error = Some(message);
                self.fleet_classes_inbox = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.fleet_classes_error =
                    Some("the class read ended without an answer".to_string());
                self.fleet_classes_inbox = None;
                true
            }
        }
    }

    /// Fetch people for the commander picker, off the UI thread.
    fn start_user_search(&mut self, query: &str) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        picker.loading = true;
        picker.error = None;
        let (tx, rx) = mpsc::channel();
        picker.inbox = Some(rx);
        let query = query.to_string();
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .and_then(|mut client| client.users(&query))
                .map_err(|error| error.message);
            let _ = tx.send(result);
        });
    }

    pub fn search_users(&mut self) {
        let Some(picker) = &self.picker else {
            return;
        };
        let query = picker.search.text.clone();
        self.start_user_search(&query);
    }

    /// The current search's people with the rank the picker shows for each.
    pub fn picker_candidates(&self) -> Vec<(UserSummary, editor::CommanderRank)> {
        let Some(picker) = &self.picker else {
            return Vec::new();
        };
        picker
            .users
            .iter()
            .filter_map(|user| {
                self.commander_rank(user.id)
                    .map(|rank| (user.clone(), rank))
            })
            .collect()
    }

    /// The picker's answer for one person, against its target.
    pub fn commander_rank(&self, person: i64) -> Option<editor::CommanderRank> {
        let editor = self.editor()?;
        let picker = self.picker.as_ref()?;
        Some(match picker.target {
            CommanderTarget::Node(node) => {
                editor::classify_commander(&editor.detail.nodes, node, person)
            }
            CommanderTarget::NewPost { parent } => {
                editor::classify_new_post(&editor.detail.nodes, parent, person)
            }
            CommanderTarget::Unit(_) => return None,
        })
    }

    /// Preview a candidate: the tree lights the person's line and the target on it.
    pub fn preview_commander(&mut self, person: i64) {
        if self
            .picker
            .as_ref()
            .is_some_and(|picker| matches!(picker.target, CommanderTarget::Unit(_)))
        {
            if let Some(picker) = &mut self.picker {
                picker.selected = Some(person);
            }
            self.commander_line.clear();
            return;
        }
        let Some(rank) = self.commander_rank(person) else {
            return;
        };
        if rank.relation == editor::CommanderRelation::Elsewhere {
            return;
        }
        let Some(picker) = &mut self.picker else {
            return;
        };
        picker.selected = Some(person);
        self.commander_line = rank.line;
    }

    /// Has the picker's search answered?
    fn users_answered(&mut self) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };
        let Some(inbox) = &picker.inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(users)) => {
                picker.users = users;
                picker.loading = false;
                picker.error = None;
                picker.inbox = None;
                if picker
                    .selected
                    .is_some_and(|id| !picker.users.iter().any(|user| user.id == id))
                {
                    picker.selected = None;
                    self.commander_line.clear();
                }
                true
            }
            Ok(Err(message)) => {
                picker.loading = false;
                picker.error = Some(message);
                picker.inbox = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                picker.loading = false;
                picker.error = Some("the user search ended without an answer".to_string());
                picker.inbox = None;
                true
            }
        }
    }

    /// Appoint the selected candidate. For the add dialog, this only fills its commander; the
    /// create call happens when the operator presses Add.
    pub fn appoint_selected(&mut self) {
        if self.pending_write.is_some() {
            return;
        }
        let Some(picker) = &self.picker else {
            return;
        };
        let Some(person) = picker.selected else {
            return;
        };
        let Some(user) = picker.users.iter().find(|user| user.id == person).cloned() else {
            return;
        };
        if self
            .commander_rank(person)
            .is_some_and(|rank| rank.relation == editor::CommanderRelation::Elsewhere)
        {
            return;
        }
        match picker.target {
            CommanderTarget::NewPost { .. } => {
                if let Some(form) = &mut self.add {
                    form.commander = Some(user.id);
                    form.commander_name = Some(user.name);
                    form.fields.remove("id_commander");
                }
                self.close_commander();
            }
            CommanderTarget::Unit(unit) => {
                self.start_unit_appointment(unit, user.id);
            }
            CommanderTarget::Node(node) => {
                let Some(editor) = self.editor() else {
                    return;
                };
                let operation = editor.detail.id;
                if let Some(picker) = &mut self.picker {
                    picker.error = None;
                    picker.fields.clear();
                }
                self.start_write(
                    WriteRequest::Commander {
                        operation,
                        node,
                        commander: user.id,
                    },
                    WriteOrigin::Commander,
                    None,
                    move |editor| {
                        let _ =
                            editor::set_commander(&mut editor.detail, node, (user.id, user.name));
                        editor.selected = Some(node);
                    },
                );
            }
        }
    }

    /// Add the node the dialog describes. A post must name a commander; a slot must not.    /// Add the node the dialog describes. A post must name a commander; a slot must not.
    pub fn submit_add(&mut self) {
        if self.pending_write.is_some() {
            return;
        }
        let Some(mut form) = self.add.take() else {
            return;
        };
        form.fields.clear();
        form.error = None;
        let name = form.name.text.trim().to_string();
        if name.is_empty() {
            form.fields
                .insert("name".to_string(), "A node needs a name.".to_string());
            self.add = Some(form);
            return;
        }
        if form.kind == NodeFormKind::Post
            && (form.commander.is_none() || form.commander_name.is_none())
        {
            form.fields.insert(
                "id_commander".to_string(),
                "A post needs a commander.".to_string(),
            );
            self.add = Some(form);
            return;
        }
        let Some(editor) = self.editor() else {
            self.add = Some(form);
            return;
        };
        let operation = editor.detail.id;
        let temp = editor::next_temp_id(&editor.detail.nodes);
        let commander = form.commander.zip(form.commander_name.clone());
        let parent = form.parent;
        let body = CreateNode {
            name: name.clone(),
            parent_id: parent,
            id_commander: commander.as_ref().map(|(id, _)| *id),
            ..CreateNode::default()
        };
        self.start_write(
            WriteRequest::Add { operation, body },
            WriteOrigin::Add,
            Some(name.clone()),
            move |editor| {
                let _ = editor::add_node(&mut editor.detail.nodes, parent, temp, name, commander);
                editor.selected = Some(temp);
            },
        );
    }

    /// Open the inspector's edit form for the selected node.
    pub fn open_edit(&mut self) {
        if self.read_only() {
            return;
        }
        let Some(node) = self.editor().and_then(Editor::selected_node) else {
            return;
        };
        self.edit = Some(EditForm {
            node: node.id,
            name: TextEdit::new(node.name.clone()),
            icon: TextEdit::new(node.icon.clone().unwrap_or_default()),
            note: TextEdit::new(node.note.clone().unwrap_or_default()),
            error: None,
            fields: BTreeMap::new(),
        });
        self.add = None;
        self.write_error = None;
    }

    pub fn close_edit(&mut self) {
        self.edit = None;
    }

    /// PATCH a node's name, icon and note. Never `id_commander`: the commander has its own route.
    pub fn submit_edit(&mut self) {
        if self.pending_write.is_some() {
            return;
        }
        let Some(mut form) = self.edit.take() else {
            return;
        };
        form.fields.clear();
        form.error = None;
        let name = form.name.text.trim().to_string();
        if name.is_empty() {
            form.fields
                .insert("name".to_string(), "A node needs a name.".to_string());
            self.edit = Some(form);
            return;
        }
        let icon = form.icon.text.trim().to_string();
        let note = form.note.text.trim().to_string();
        let node = form.node;
        let Some(operation) = self.editor().map(|editor| editor.detail.id) else {
            self.edit = Some(form);
            return;
        };
        let body = PatchNode {
            name: Some(name.clone()),
            icon: Some(icon.clone()),
            note: Some(note.clone()),
        };
        self.start_write(
            WriteRequest::Patch {
                operation,
                node,
                body,
            },
            WriteOrigin::Edit,
            None,
            move |editor| {
                let _ = editor::patch_node(&mut editor.detail.nodes, node, &name, &icon, &note);
                editor.selected = Some(node);
            },
        );
    }

    /// Delete the selected leaf. A node with children is refused before the request.
    pub fn delete_selected(&mut self) {
        if self.read_only() {
            return;
        }
        let Some(editor) = self.editor() else {
            return;
        };
        let Some(node) = editor
            .selected
            .filter(|id| editor::find(&editor.detail.nodes, *id).is_some())
        else {
            return;
        };
        if let Some(reason) = editor::delete_reason(&editor.detail.nodes, node) {
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.start_write(
            WriteRequest::Delete { operation, node },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::delete_node(&mut editor.detail.nodes, node);
            },
        );
    }

    /// Lift the selected node to a root.
    pub fn lift_selected(&mut self) {
        if self.read_only() {
            return;
        }
        let Some(editor) = self.editor() else {
            return;
        };
        let Some(node) = editor
            .selected
            .filter(|id| editor::find(&editor.detail.nodes, *id).is_some())
        else {
            return;
        };
        if let Some(reason) = editor::lift_reason(&editor.detail.nodes, node) {
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.start_write(
            WriteRequest::Lift { operation, node },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::lift_node(&mut editor.detail.nodes, node);
                editor.selected = Some(node);
            },
        );
    }

    pub fn toggle_remove_menu(&mut self, unit: i64) {
        self.remove_menu = (self.remove_menu != Some(unit)).then_some(unit);
    }

    /// Take a hull off the roster. A placed hull is refused before the request.
    pub fn remove_from_roster(&mut self, unit: i64) {
        if self.read_only() {
            return;
        }
        let Some(editor) = self.editor() else {
            return;
        };
        if let Some(reason) = editor::remove_unit_reason(&editor.detail, unit) {
            self.remove_menu = None;
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.remove_menu = None;
        self.start_write(
            WriteRequest::RemoveUnit { operation, unit },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::remove_unit(&mut editor.detail, unit);
            },
        );
    }

    fn refuse(&mut self, reason: impl Into<String>) {
        self.write_error = Some(WriteError::new(reason));
        self.drop = None;
    }

    pub fn dismiss_write_error(&mut self) {
        self.write_error = None;
    }

    /// Save the operation, apply the change optimistically, and send on a worker.
    fn start_write(
        &mut self,
        request: WriteRequest,
        origin: WriteOrigin,
        add_name: Option<String>,
        apply: impl FnOnce(&mut Editor),
    ) {
        if self.pending_write.is_some() {
            return;
        }
        let Some(editor) = self.editor_mut() else {
            return;
        };
        let operation = editor.detail.id;
        let previous = editor.detail.clone();
        let selected = editor.selected;
        apply(editor);
        self.pending_write = Some(PendingWrite {
            operation,
            previous,
            selected,
            add_name,
            origin,
        });
        self.write_error = None;
        let (tx, rx) = mpsc::channel();
        self.write_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .map_err(WriteError::from)
                .and_then(|mut client| request.send(&mut client));
            let _ = tx.send(result);
        });
    }

    /// Apply the write's answer: the server's whole operation on success, the previous one on a
    /// refusal. The camera is never touched.
    fn write_answered(&mut self) -> bool {
        let Some(inbox) = &self.write_inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(detail)) => {
                self.write_inbox = None;
                let pending = self.pending_write.take();
                if let Some(pending) = pending {
                    let applies = self
                        .editor()
                        .is_some_and(|editor| editor.detail.id == pending.operation);
                    if applies {
                        if let Some(editor) = self.editor_mut() {
                            let add_name = pending.add_name.clone();
                            editor.replace(detail);
                            if let Some(node) = add_name
                                .as_deref()
                                .and_then(|name| editor::find_by_name(&editor.detail.nodes, name))
                            {
                                editor.selected = Some(node.id);
                            }
                        }
                        self.add = None;
                        self.edit = None;
                        if pending.origin == WriteOrigin::Commander {
                            self.picker = None;
                            self.commander_line.clear();
                        }
                        self.advance_error = None;
                        if pending.origin == WriteOrigin::Close {
                            self.close_open = false;
                            self.close_error = None;
                        }
                        if pending.origin != WriteOrigin::Advance {
                            // A tree/roster write can move a hull, place it, or remove it.
                            self.readiness = None;
                            self.readiness_error = None;
                        }
                    }
                }
                if self.read_only() {
                    // Nothing editable survives the rung: the add/edit/commander/fleet dialogs and
                    // every drag are gone, not disabled.
                    self.add = None;
                    self.edit = None;
                    self.picker = None;
                    self.commander_line.clear();
                    self.fleet = None;
                    self.readiness_open = false;
                    self.remove_menu = None;
                    self.drop = None;
                }
                self.write_error = None;
                true
            }
            Ok(Err(error)) => {
                self.write_inbox = None;
                let pending = self.pending_write.take();
                let applies = pending.as_ref().is_some_and(|pending| {
                    self.editor()
                        .is_some_and(|editor| editor.detail.id == pending.operation)
                });
                if applies && let Some(pending) = pending {
                    if let Some(editor) = self.editor_mut() {
                        let keep = editor
                            .selected
                            .filter(|id| editor::find(&pending.previous.nodes, *id).is_some())
                            .or(pending.selected);
                        editor.restore(pending.previous, keep);
                    }
                    match pending.origin {
                        WriteOrigin::Add => {
                            if let Some(form) = &mut self.add {
                                form.error = Some(error.message.clone());
                                form.fields = error.fields.clone();
                            }
                        }
                        WriteOrigin::Edit => {
                            if let Some(form) = &mut self.edit {
                                form.error = Some(error.message.clone());
                                form.fields = error.fields.clone();
                            }
                        }
                        WriteOrigin::Commander => {
                            if let Some(picker) = &mut self.picker {
                                picker.error = Some(error.message.clone());
                                picker.fields = error.fields.clone();
                            }
                        }
                        WriteOrigin::Advance => {
                            self.advance_error = Some(error.clone());
                        }
                        WriteOrigin::Close => {
                            self.close_error = Some(error.clone());
                        }
                        WriteOrigin::Canvas => {}
                    }
                }
                if applies {
                    self.write_error = Some(error);
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.write_inbox = None;
                let pending = self.pending_write.take();
                let applies = pending.as_ref().is_some_and(|pending| {
                    self.editor()
                        .is_some_and(|editor| editor.detail.id == pending.operation)
                });
                if applies && let Some(pending) = pending {
                    if let Some(editor) = self.editor_mut() {
                        let keep = editor
                            .selected
                            .filter(|id| editor::find(&pending.previous.nodes, *id).is_some())
                            .or(pending.selected);
                        editor.restore(pending.previous, keep);
                    }
                    self.write_error = Some(WriteError::new(
                        "the change ended without an answer; the plan is as it was",
                    ));
                }
                true
            }
        }
    }

    /// The reason a payload cannot be dropped on a target, or `None`. Public so the proof can ask
    /// the same question the hover phase does.
    pub fn drop_decision(&self, payload: &DragPayload, target: DropTarget) -> Option<String> {
        let editor = self.editor()?;
        match target {
            DropTarget::Node(node) => {
                if let Some(drag) = payload.downcast_ref::<NodeDrag>() {
                    editor::reparent_reason(&editor.detail.nodes, drag.id, node)
                } else if let Some(drag) = payload.downcast_ref::<HullDrag>() {
                    editor::place_reason(&editor.detail, node, drag.id_unit)
                } else {
                    Some("That is not something this node accepts.".to_string())
                }
            }
            DropTarget::Root => {
                if let Some(drag) = payload.downcast_ref::<NodeDrag>() {
                    editor::lift_reason(&editor.detail.nodes, drag.id)
                } else {
                    Some("Only a node can be lifted to a root.".to_string())
                }
            }
            DropTarget::Tray => {
                if let Some(drag) = payload.downcast_ref::<NodeDrag>() {
                    editor::detach_reason(&editor.detail, drag.id)
                } else {
                    Some("That hull is already on the roster.".to_string())
                }
            }
        }
    }

    pub fn hover_drop(&mut self, hover: &PayloadHover, target: DropTarget) {
        if hover.left() {
            if self.drop.as_ref().is_some_and(|drop| drop.target == target) {
                self.drop = None;
            }
            return;
        }
        let reason = self.drop_decision(hover.payload(), target);
        let next = DropHover { target, reason };
        if self.drop.as_ref() == Some(&next) {
            return;
        }
        self.drop = Some(next);
    }

    pub fn drop_payload(&mut self, payload: &DragPayload, target: DropTarget) {
        if self.read_only() {
            return;
        }
        if self.pending_write.is_some() {
            self.refuse("A change is still saving.");
            return;
        }
        let reason = self.drop_decision(payload, target);
        self.drop = None;
        if let Some(reason) = reason {
            self.refuse(reason);
            return;
        }
        let node = payload.downcast_ref::<NodeDrag>().map(|drag| drag.id);
        let hull = payload.downcast_ref::<HullDrag>().map(|drag| drag.id_unit);
        match (target, node, hull) {
            (DropTarget::Node(parent), Some(node), _) => self.reparent(node, parent),
            (DropTarget::Node(node), None, Some(unit)) => self.place(node, unit),
            (DropTarget::Root, Some(node), _) => self.lift(node),
            (DropTarget::Tray, Some(node), _) => self.detach(node),
            _ => {}
        }
    }

    fn reparent(&mut self, node: i64, parent: i64) {
        let Some(editor) = self.editor() else {
            return;
        };
        if let Some(reason) = editor::reparent_reason(&editor.detail.nodes, node, parent) {
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.start_write(
            WriteRequest::Reparent {
                operation,
                node,
                parent,
            },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::reparent_node(&mut editor.detail.nodes, node, parent);
                editor.selected = Some(node);
            },
        );
    }

    fn lift(&mut self, node: i64) {
        let Some(editor) = self.editor() else {
            return;
        };
        if let Some(reason) = editor::lift_reason(&editor.detail.nodes, node) {
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.start_write(
            WriteRequest::Lift { operation, node },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::lift_node(&mut editor.detail.nodes, node);
                editor.selected = Some(node);
            },
        );
    }

    fn place(&mut self, node: i64, unit: i64) {
        let Some(editor) = self.editor() else {
            return;
        };
        if let Some(reason) = editor::place_reason(&editor.detail, node, unit) {
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.start_write(
            WriteRequest::Place {
                operation,
                node,
                unit,
            },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::place_unit(&mut editor.detail, node, unit);
                editor.selected = Some(node);
            },
        );
    }

    fn detach(&mut self, node: i64) {
        let Some(editor) = self.editor() else {
            return;
        };
        if let Some(reason) = editor::detach_reason(&editor.detail, node) {
            self.refuse(reason);
            return;
        }
        let operation = editor.detail.id;
        self.start_write(
            WriteRequest::Detach { operation, node },
            WriteOrigin::Canvas,
            None,
            move |editor| {
                let _ = editor::detach_unit(&mut editor.detail, node);
                editor.selected = Some(node);
            },
        );
    }

    /// Open the brief. The button is disabled until the type vocabulary is loaded.
    pub fn open_new(&mut self) {
        let mut form = Form::new(self.viewpoint.as_ref());
        form.brief.id_operation_type = self.types.first().map(|kind| kind.id);
        self.form = form;
        self.screen = Screen::New;
    }

    /// Validate and send the brief. The type list is cloned so the form's mutable borrow and the
    /// immutable vocabulary do not meet in the view.
    pub fn create(&mut self) {
        let types = self.types.clone();
        self.form.start_create(&types);
    }

    /// Back to the register. A dialog over the operation closes with it.
    pub fn back(&mut self) {
        self.screen = Screen::Register;
        self.add = None;
        self.edit = None;
        self.picker = None;
        self.commander_line.clear();
        self.readiness = None;
        self.commander_cache = CommanderCache::default();
        self.readiness_error = None;
        self.readiness_open = false;
        self.advance_error = None;
        self.close_open = false;
        self.close_error = None;
        self.fleet = None;
        self.remove_menu = None;
        self.drop = None;
    }

    /// Start the register read on a worker. A failed connect is an answer, not a panic.
    fn start_read(&mut self) {
        if self.inbox.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .and_then(|mut client| register::read(&mut client))
                .map_err(|error| error.message);
            let _ = tx.send(result);
        });
    }

    /// Has the worker answered? Asked every frame, the way the desk's send is.
    fn read_answered(&mut self) -> bool {
        let Some(inbox) = &self.inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok(loaded)) => {
                self.all = loaded.rows;
                self.helpers = loaded.helpers;
                self.types = loaded.types;
                self.viewpoint = loaded.viewpoint;
                self.branch_options = register::branch_options(&self.helpers);
                self.branch_choices = self.helpers.service_branches().to_vec();
                self.refilter();
                self.status = Status::Ready;
                self.inbox = None;
                true
            }
            Ok(Err(message)) => {
                self.status = Status::Failed(message);
                self.inbox = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.status =
                    Status::Failed("the register read ended without an answer".to_string());
                self.inbox = None;
                true
            }
        }
    }

    /// Start the open operation's detail read, once. The UI thread never makes the request.
    fn start_detail(&mut self, id: i64) {
        let (tx, rx) = mpsc::channel();
        self.detail_inbox = Some(rx);
        std::thread::spawn(move || {
            let result = crate::http::Client::connect()
                .and_then(|mut client| client.operation(id))
                .map_err(|error| error.message);
            let _ = tx.send(
                result
                    .map(|detail| (id, detail))
                    .map_err(|message| (id, message)),
            );
        });
    }

    /// Has the screen asked for a detail that no worker is reading? Called every frame.
    fn read_detail_if_needed(&mut self) -> bool {
        let Screen::Operation(id) = self.screen else {
            return false;
        };
        if self.detail_inbox.is_some() || !matches!(self.chain, Chain::Reading) {
            return false;
        }
        self.start_detail(id);
        true
    }

    /// Apply the detail's answer, if it is still the operation on screen.
    fn detail_answered(&mut self) -> bool {
        let Some(inbox) = &self.detail_inbox else {
            return false;
        };
        match inbox.try_recv() {
            Ok(Ok((id, detail))) => {
                self.detail_inbox = None;
                if self.screen == Screen::Operation(id) {
                    self.chain = Chain::Ready(Box::new(Editor::new(detail)));
                    self.chain_zoom = ZoomPan::new();
                    self.readiness = None;
                    self.commander_cache = CommanderCache::default();
                    self.readiness_error = None;
                    self.advance_error = None;
                }
                true
            }
            Ok(Err((id, message))) => {
                self.detail_inbox = None;
                if self.screen == Screen::Operation(id) {
                    self.chain = Chain::Failed(message);
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.detail_inbox = None;
                if let Screen::Operation(_) = self.screen {
                    self.chain =
                        Chain::Failed("the chain read ended without an answer".to_string());
                }
                true
            }
        }
    }

    /// Apply a create's answer. A success adds the row and opens it; a refusal stays on the brief.
    fn create_answered(&mut self) -> bool {
        let Some(result) = self.form.answered() else {
            return false;
        };
        match result {
            Ok(detail) => {
                let id = detail.id;
                self.all
                    .push(register::row_from_detail(detail.clone(), &self.helpers));
                self.refilter();
                self.form = Form::new(self.viewpoint.as_ref());
                self.readiness = Some(readiness::from_cache(&detail, &CommanderCache::default()));
                self.commander_cache = CommanderCache::default();
                self.readiness_error = None;
                self.chain = Chain::Ready(Box::new(Editor::new(detail)));
                self.chain_zoom = ZoomPan::new();
                self.screen = Screen::Operation(id);
            }
            Err(error) => {
                self.form.error = Some(error.message);
                self.form.errors = error.fields;
            }
        }
        true
    }
}

/// The kit, seeded from the wall's tokens. One palette for the application; no colour literal here.
fn kit() -> Kit {
    Kit::from_palette(PaletteSeed {
        bg: tokens::bg(),
        fg: tokens::ink(),
        accent: tokens::accent(),
    })
}

/// Open the display and run until it closes. Rune's own flags (`--snap`, `--scene`, ...) pass through
/// untouched; a capture that swallowed them would succeed at producing nothing.
pub fn run(
    passthrough: Vec<String>,
    capture: fn() -> State,
    scenes: &'static [Scene],
) -> std::process::ExitCode {
    let is_capture = passthrough
        .iter()
        .any(|arg| arg == "--snap" || arg == "--scene");
    let constructor: fn() -> State = if is_capture { capture } else { State::open };
    let spec = rune::AppSpec::<State> {
        min_size: Some(tokens::MIN_WINDOW),
        scenes,
        poll: Some(poll),
        ..rune::AppSpec::new(TITLE, tokens::OPS_WINDOW, constructor, view)
    };
    let result = rune::try_run_windows_with_args(
        rune::RunOptions::default(),
        passthrough,
        move |_displays| [rune::WindowSpec::from_app("main", rune::App::new(spec))],
    );
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("ops: cannot open a window: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// The first frame starts the read; every later frame asks whether it answered.
fn poll(state: &mut State, _elapsed: f64, _tx: &mut rune::Tx) -> bool {
    if !state.booted {
        state.booted = true;
        state.start_read();
        return true;
    }
    let asked = state.read_detail_if_needed();
    let read = state.read_answered();
    let created = state.create_answered();
    let detail = state.detail_answered();
    let users = state.users_answered();
    let wrote = state.write_answered();
    let readiness = state.readiness_if_needed();
    let ready = state.readiness_answered();
    let appointment = state.appointment_answered();
    let fleet = state.fleet_answered();
    let classes = state.fleet_classes_answered();
    let ran = state.fleet_run_answered();
    let retried = state.fleet_retry_answered();
    asked
        || read
        || created
        || detail
        || users
        || wrote
        || readiness
        || ready
        || appointment
        || fleet
        || classes
        || ran
        || retried
}

/// One screen or the other.
pub fn view(state: &State, _cx: &mut Cx<State>) -> El {
    match state.screen {
        Screen::Operation(id) => detail(state, id),
        Screen::New => new_operation(state),
        Screen::Register => register(state),
    }
}

/// The register: header, filters, table, footer.
fn register(state: &State) -> El {
    let k = &state.kit;
    let mut layer = Vec::new();

    let header = row()
        .w_full()
        .items_center()
        .child(
            col()
                .gap(tokens::CARD_GAP)
                .child(
                    text("Arcons Operations")
                        .font(tokens::DESK_HEADING)
                        .color(k.c.text_base),
                )
                .child(
                    text("The operation register")
                        .font(tokens::LABEL)
                        .color(k.c.text_muted),
                ),
        )
        .child(spacer())
        .child(
            Button::new("New operation")
                .variant(ButtonVariant::Contrast)
                .disabled(state.types.is_empty())
                .help("Set the identity and the brief")
                .on_press(|s: &mut State| s.open_new())
                .build(k),
        );

    let search = col()
        .w(tokens::OPS_SEARCH_W)
        .gap(tokens::CARD_GAP)
        .child(text("Search").font(tokens::LABEL).color(k.c.text_muted))
        .child(
            TextInput::new(&state.search)
                .label("Search")
                .placeholder("Search operations")
                .width(Some(tokens::OPS_SEARCH_W))
                .on_edit(|s: &mut State| &mut s.search)
                .on_change(|s: &mut State, _tx| s.refilter())
                .build(k),
        );

    let states = Select::new("state", STATES)
        .label("State")
        .width(tokens::OPS_FILTER_W)
        .current(Some(&state.state_filter))
        .open(state.state_open)
        .on_toggle(|s: &mut State| {
            s.state_open = !s.state_open;
            s.branch_open = false;
        })
        .on_close(|s: &mut State| s.state_open = false)
        .on_choose(|s: &mut State, value: &str, _tx| {
            s.state_filter = value.to_string();
            s.state_open = false;
            s.refilter();
        })
        .build(k, &mut layer);
    let states = col()
        .w(tokens::OPS_FILTER_W)
        .gap(tokens::CARD_GAP)
        .child(text("State").font(tokens::LABEL).color(k.c.text_muted))
        .child(states);

    let branches = Select::new("branch", &state.branch_options)
        .label("Branch")
        .width(tokens::OPS_FILTER_W)
        .current(Some(&state.branch_filter))
        .open(state.branch_open)
        .on_toggle(|s: &mut State| {
            s.branch_open = !s.branch_open;
            s.state_open = false;
        })
        .on_close(|s: &mut State| s.branch_open = false)
        .on_choose(|s: &mut State, value: &str, _tx| {
            s.branch_filter = value.to_string();
            s.branch_open = false;
            s.refilter();
        })
        .build(k, &mut layer);
    let branches = col()
        .w(tokens::OPS_FILTER_W)
        .gap(tokens::CARD_GAP)
        .child(text("Branch").font(tokens::LABEL).color(k.c.text_muted))
        .child(branches);

    let filters = row()
        .w_full()
        .items_end()
        .gap(tokens::OPS_GAP)
        .child(search)
        .child(states)
        .child(branches)
        .child(spacer());

    let table = Table::new(
        |s: &State| &s.table,
        |s: &mut State| &mut s.table,
        |s: &State| s.rows.len(),
        |s: &State, i| s.rows[i].summary.id.to_string().into(),
    )
    .column(TableColumn::new("operation", "OPERATION").flex(2.4))
    .column(TableColumn::new("type", "TYPE").flex(0.9))
    .column(TableColumn::new("state", "STATE").flex(0.7))
    .column(TableColumn::new("window", "WINDOW").flex(1.3))
    .column(
        TableColumn::new("ready", "READY")
            .flex(0.8)
            .align(Align::End),
    )
    .column(
        TableColumn::new("placed", "PLACED")
            .flex(0.5)
            .align(Align::End),
    )
    .style(TableStyle {
        row_height: tokens::OPS_ROW_H,
        ..TableStyle::from_kit(k)
    })
    .cell(|s: &State, i, column| {
        let row = &s.rows[i];
        let k = &s.kit;
        match column {
            "operation" => rune_kit::Cell::el(
                col()
                    .gap(tokens::CARD_GAP)
                    .child(
                        text(row.summary.name.clone())
                            .font(k.ty.body_medium)
                            .color(k.c.text_base),
                    )
                    .child(
                        text(row.summary.code_name.clone())
                            .font(k.ty.small)
                            .color(k.c.text_muted),
                    ),
            ),
            "type" => {
                rune_kit::Cell::el(text(row.branch.clone()).font(k.ty.ui).color(k.c.text_base))
            }
            "state" => rune_kit::Cell::el(
                Badge::new(row.summary.state.clone())
                    .variant(state_badge(&row.summary.state))
                    .build(k),
            ),
            "window" => rune_kit::Cell::text(row.window_label()),
            "ready" => {
                let variant = match row.blocking {
                    Some(0) => BadgeVariant::Success,
                    Some(_) => BadgeVariant::Warning,
                    None => BadgeVariant::Subtle,
                };
                rune_kit::Cell::el(Badge::new(row.readiness_label()).variant(variant).build(k))
            }
            "placed" => rune_kit::Cell::text(row.placed_label()),
            _ => rune_kit::Cell::text(""),
        }
    })
    .on_open(|s: &mut State, id: &str, _tx| {
        if let Ok(id) = id.parse() {
            s.open_operation(id);
        }
    })
    .build(state, k)
    .grow(1.0)
    .min_h(0.0);

    let (status, color) = match &state.status {
        Status::Reading => ("Reading the register…".to_string(), k.c.text_muted),
        Status::Ready => (
            format!(
                "{} live operations · ordered by start time",
                state.all.len()
            ),
            k.c.text_muted,
        ),
        Status::Failed(message) => (message.clone(), k.c.danger.fg),
    };
    let footer = row()
        .w_full()
        .items_center()
        .child(text(status).font(tokens::LABEL).color(color))
        .child(spacer())
        .child(
            text("/system/operations")
                .font(k.ty.small)
                .color(k.c.text_faint),
        );

    let base = el().w_full().h_full().fill(k.c.bg_base).child(
        col()
            .w_full()
            .h_full()
            .padding(tokens::OPS_PAD)
            .gap(tokens::OPS_GAP)
            .child(header)
            .child(filters)
            .child(table)
            .child(footer),
    );
    root(base, layer)
}

/// The brief: identity, type and branch, the text fields, the window and the viewpoint, with the
/// consequence in a preview beside it. The form is a screen, not a modal; `Cancel` returns to the
/// register and `Create operation` is the one write.
fn new_operation(state: &State) -> El {
    let k = &state.kit;
    let mut layer = Vec::new();
    let brief = &state.form.brief;
    let errors = &state.form.errors;
    let joint = brief.is_joint(&state.types);

    let back = Button::new("‹ Register")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.back())
        .build(k);
    let cancel = Button::new("Cancel")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.back())
        .build(k);
    let create = Button::new("Create operation")
        .variant(ButtonVariant::Contrast)
        .disabled(state.form.saving || state.types.is_empty())
        .on_press(|s: &mut State| s.create())
        .build(k);

    let header = row()
        .w_full()
        .items_center()
        .gap(tokens::OPS_GAP)
        .child(back)
        .child(
            col()
                .gap(tokens::OPS_TITLE_GAP)
                .child(
                    text("New operation")
                        .font(tokens::DESK_HEADING)
                        .color(k.c.text_base),
                )
                .child(
                    text("Set the identity and the brief. Build the force next.")
                        .font(tokens::LABEL)
                        .color(k.c.text_muted),
                ),
        )
        .child(spacer())
        .child(cancel)
        .child(create);

    let name = text_field(
        k,
        "Name",
        &brief.name,
        errors.contains_key("name"),
        |s: &mut State| &mut s.form.brief.name,
    );
    let code = text_field(
        k,
        "Code name",
        &brief.code_name,
        errors.contains_key("code_name"),
        |s: &mut State| &mut s.form.brief.code_name,
    );

    let type_options: Vec<String> = state.types.iter().map(|kind| kind.name.clone()).collect();
    let type_current = brief.type_label(&state.types);
    let type_select = Select::new("type", &type_options)
        .label("Type")
        .width(tokens::OPS_FILTER_W)
        .current(Some(type_current.as_str()))
        .open(state.form.type_open)
        .disabled(state.types.is_empty())
        .on_toggle(|s: &mut State| {
            s.form.type_open = !s.form.type_open;
            s.form.branch_open = false;
        })
        .on_close(|s: &mut State| s.form.type_open = false)
        .on_choose(|s: &mut State, value: &str, _tx| {
            s.form.brief.id_operation_type = s
                .types
                .iter()
                .find(|kind| kind.name == value)
                .map(|kind| kind.id);
            s.form.brief.id_service_branch = None;
            s.form.type_open = false;
        })
        .build(k, &mut layer);
    let type_field = col()
        .gap(tokens::CARD_GAP)
        .child(text("Type").font(tokens::LABEL).color(k.c.text_muted))
        .child(type_select);

    let branch_names: Vec<String> = state
        .branch_choices
        .iter()
        .map(|branch| branch.name.clone())
        .collect();
    let branch_current = brief.branch_label(&state.helpers);
    let branch_select = Select::new("branch", &branch_names)
        .label("Service branch")
        .width(tokens::OPS_FILTER_W)
        .current(Some(branch_current.as_str()))
        .open(state.form.branch_open)
        .disabled(joint)
        .on_toggle(|s: &mut State| {
            if s.form.brief.is_joint(&s.types) {
                return;
            }
            s.form.branch_open = !s.form.branch_open;
            s.form.type_open = false;
        })
        .on_close(|s: &mut State| s.form.branch_open = false)
        .on_choose(|s: &mut State, value: &str, _tx| {
            s.form.brief.id_service_branch = s
                .branch_choices
                .iter()
                .find(|branch| branch.name == value)
                .map(|branch| branch.id);
            s.form.branch_open = false;
        })
        .build(k, &mut layer);
    let branch_field = col()
        .gap(tokens::CARD_GAP)
        .child(
            text(if joint {
                "Branch · none for a joint operation"
            } else {
                "Branch"
            })
            .font(tokens::LABEL)
            .color(k.c.text_muted),
        )
        .child(branch_select);

    let description = text_field(
        k,
        "Description",
        &brief.description,
        errors.contains_key("description"),
        |s: &mut State| &mut s.form.brief.description,
    );
    let purpose = text_field(
        k,
        "Purpose",
        &brief.purpose,
        errors.contains_key("purpose"),
        |s: &mut State| &mut s.form.brief.purpose,
    );
    let target = text_field(
        k,
        "Target",
        &brief.target,
        errors.contains_key("target"),
        |s: &mut State| &mut s.form.brief.target,
    );
    let area = text_field(
        k,
        "Area",
        &brief.area,
        errors.contains_key("area"),
        |s: &mut State| &mut s.form.brief.area,
    );
    let map_tag = text_field(
        k,
        "Map tag",
        &brief.map_tag,
        errors.contains_key("map_tag"),
        |s: &mut State| &mut s.form.brief.map_tag,
    );
    let overlay = text_field(
        k,
        "Overlay text",
        &brief.overlay_text,
        errors.contains_key("overlay_text"),
        |s: &mut State| &mut s.form.brief.overlay_text,
    );

    let start = DateTimeField::new(&brief.start)
        .label("Window start")
        .width(Some(tokens::OPS_DATETIME_W))
        .invalid(errors.contains_key("time_start"))
        .on_edit(|s: &mut State| &mut s.form.brief.start)
        .build_with_picker(k, &mut layer);
    let mut start_field = col()
        .gap(tokens::CARD_GAP)
        .child(
            text("Window start")
                .font(tokens::LABEL)
                .color(k.c.text_muted),
        )
        .child(start);
    if let Some(utc) = brief.utc_start() {
        start_field = start_field.child(text(utc).font(k.ty.small).color(k.c.text_muted));
    }
    if let Some(error) = errors.get("time_start") {
        start_field = start_field.child(text(error.clone()).font(k.ty.small).color(k.c.danger.fg));
    }

    let end = DateTimeField::new(&brief.end)
        .label("Window end")
        .width(Some(tokens::OPS_DATETIME_W))
        .invalid(errors.contains_key("time_end"))
        .on_edit(|s: &mut State| &mut s.form.brief.end)
        .build_with_picker(k, &mut layer);
    let mut end_field = col()
        .gap(tokens::CARD_GAP)
        .child(text("Window end").font(tokens::LABEL).color(k.c.text_muted))
        .child(end);
    if let Some(utc) = brief.utc_end() {
        end_field = end_field.child(text(utc).font(k.ty.small).color(k.c.text_muted));
    }
    if let Some(error) = errors.get("time_end") {
        end_field = end_field.child(text(error.clone()).font(k.ty.small).color(k.c.danger.fg));
    }

    let latitude = text_field(
        k,
        "Latitude",
        &brief.latitude,
        errors.contains_key("viewpoint"),
        |s: &mut State| &mut s.form.brief.latitude,
    );
    let longitude = text_field(
        k,
        "Longitude",
        &brief.longitude,
        errors.contains_key("viewpoint"),
        |s: &mut State| &mut s.form.brief.longitude,
    );
    let mut viewpoint = col()
        .w_full()
        .gap(tokens::CARD_GAP)
        .child(
            text("Viewpoint · from the installation")
                .font(tokens::LABEL)
                .color(k.c.text_muted),
        )
        .child(
            row()
                .w_full()
                .gap(tokens::OPS_GAP)
                .items_start()
                .child(latitude.grow(1.0))
                .child(longitude.grow(1.0)),
        );
    if let Some(error) = errors.get("viewpoint") {
        viewpoint = viewpoint.child(text(error.clone()).font(k.ty.small).color(k.c.danger.fg));
    }

    let mut form = col()
        .grow(1.0)
        .gap(tokens::OPS_GAP)
        .child(
            row()
                .w_full()
                .gap(tokens::OPS_GAP)
                .items_start()
                .child(shell(k, errors.get("name"), name).grow(1.0))
                .child(shell(k, errors.get("code_name"), code).grow(1.0)),
        )
        .child(
            row()
                .w_full()
                .gap(tokens::OPS_GAP)
                .items_start()
                .child(shell(k, errors.get("id_operation_type"), type_field).grow(1.0))
                .child(shell(k, errors.get("id_service_branch"), branch_field).grow(1.0)),
        )
        .child(shell(k, errors.get("description"), description))
        .child(
            row()
                .w_full()
                .gap(tokens::OPS_GAP)
                .items_start()
                .child(shell(k, errors.get("purpose"), purpose).grow(1.0))
                .child(shell(k, errors.get("target"), target).grow(1.0)),
        )
        .child(
            row()
                .w_full()
                .gap(tokens::OPS_GAP)
                .items_start()
                .child(shell(k, errors.get("area"), area).grow(1.0))
                .child(shell(k, errors.get("map_tag"), map_tag).grow(1.0)),
        )
        .child(shell(k, errors.get("overlay_text"), overlay))
        .child(
            col()
                .w_full()
                .gap(tokens::CARD_GAP)
                .child(
                    text("Window · WIB (UTC+7) · either end may be set later")
                        .font(tokens::LABEL)
                        .color(k.c.text_muted),
                )
                .child(
                    row()
                        .w_full()
                        .gap(tokens::OPS_GAP)
                        .items_start()
                        .child(start_field.grow(1.0))
                        .child(end_field.grow(1.0)),
                ),
        )
        .child(viewpoint);
    if let Some(error) = &state.form.error {
        form = form.child(text(error.clone()).font(tokens::LABEL).color(k.c.danger.fg));
    }

    let preview_name = if brief.name.text.trim().is_empty() {
        "Untitled operation".to_string()
    } else {
        brief.name.text.trim().to_string()
    };
    let preview_code = if brief.code_name.text.trim().is_empty() {
        "code —".to_string()
    } else {
        format!("code {}", brief.code_name.text.trim())
    };
    let preview = col()
        .w(tokens::OPS_PREVIEW_W)
        .gap(tokens::OPS_GAP)
        .child(
            Card::new()
                .title("NEW OPERATION", None)
                .child(
                    text(preview_name)
                        .font(k.ty.body_medium)
                        .color(k.c.text_base),
                )
                .child(text(preview_code).font(k.ty.small).color(k.c.text_muted))
                .child(
                    text(brief.type_label(&state.types))
                        .font(k.ty.ui)
                        .color(k.c.text_base),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .child(
                            Badge::new("planning")
                                .variant(BadgeVariant::Neutral)
                                .build(k),
                        )
                        .child(spacer()),
                )
                .child(
                    text("Force: none yet")
                        .font(k.ty.small)
                        .color(k.c.text_muted),
                )
                .child(
                    text("Tree: none yet")
                        .font(k.ty.small)
                        .color(k.c.text_muted),
                )
                .build(k)
                .w_full(),
        )
        .child(
            col()
                .gap(tokens::CARD_GAP)
                .child(
                    text("AFTER CREATION")
                        .font(tokens::LABEL)
                        .color(k.c.text_muted),
                )
                .child(text("1   Add the force").font(k.ty.ui))
                .child(text("2   Build the chain").font(k.ty.ui))
                .child(text("3   Appoint commanders").font(k.ty.ui))
                .child(text("4   Advance to preparation").font(k.ty.ui))
                .child(
                    text("Starts in planning. The tree and roster stay editable until execution.")
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap(),
                ),
        );

    let body = row()
        .w_full()
        .grow(1.0)
        .items_start()
        .gap(tokens::OPS_GAP)
        .child(form)
        .child(preview);

    let base = el().w_full().h_full().fill(k.c.bg_base).child(
        col()
            .w_full()
            .h_full()
            .padding(tokens::OPS_PAD)
            .gap(tokens::OPS_GAP)
            .child(header)
            .child(body),
    );
    root(base, layer)
}

/// One text input with a visible label, the invalid outline when its field failed, and its error
/// sentence under it. The on-edit closure is per field so the form has one owner: the state.
fn text_field(
    k: &Kit,
    label: &str,
    edit: &TextEdit,
    invalid: bool,
    on_edit: impl for<'a> Fn(&'a mut State) -> &'a mut TextEdit + 'static,
) -> El {
    Field::new()
        .label(label)
        .control(
            TextInput::new(edit)
                .label(label)
                .width(None)
                .invalid(invalid)
                .on_edit(on_edit)
                .build(k),
        )
        .build(k)
        .w_full()
}

/// A field and its error sentence, as one column.
fn shell(k: &Kit, error: Option<&String>, field: El) -> El {
    let mut column = col().gap(tokens::CARD_GAP).child(field);
    if let Some(message) = error {
        column = column.child(text(message.clone()).font(k.ty.small).color(k.c.danger.fg));
    }
    column
}

/// The operation's chain: the force on the left, the forest in the middle, the selected node on
/// the right. The header is the operation's identity; the body is the three panes.
fn detail(state: &State, id: i64) -> El {
    let k = &state.kit;
    let summary = state.all.iter().find(|row| row.summary.id == id);
    let (name, code, state_name) = match &state.chain {
        Chain::Ready(editor) if editor.detail.id == id => (
            editor.detail.name.clone(),
            editor.detail.code_name.clone(),
            editor.detail.state.clone(),
        ),
        _ => match summary {
            Some(row) => (
                row.summary.name.clone(),
                row.summary.code_name.clone(),
                row.summary.state.clone(),
            ),
            None => return register(state),
        },
    };

    let back = Button::new("‹ Register")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.back())
        .build(k);
    let read_only = execution::read_only(&state_name);
    let can_close = execution::can_close(&state_name);
    let pending = state.pending_write.is_some();
    let chip = readiness_chip(state, state_badge_name(state, id));
    // At execution and closure the chip is a state statement, not a door to a gate that cannot open.
    let chip = if read_only {
        Badge::new(chip).variant(state_badge(&state_name)).build(k)
    } else {
        Button::new(chip)
            .variant(ButtonVariant::GhostMuted)
            .help("Readiness")
            .on_press(|s: &mut State| s.open_readiness())
            .build(k)
    };
    let mut header = row()
        .w_full()
        .items_center()
        .gap(tokens::OPS_GAP)
        .child(back)
        .child(
            col()
                .gap(tokens::CARD_GAP)
                .child(text(name).font(tokens::DESK_HEADING).color(k.c.text_base))
                .child(text(code).font(tokens::LABEL).color(k.c.text_muted)),
        )
        .child(spacer())
        .child(chip)
        .child(
            Badge::new(state_name)
                .variant(state_badge(state_badge_name(state, id)))
                .build(k),
        );
    if can_close {
        header = header.child(
            Button::new("Close…")
                .variant(ButtonVariant::Neutral)
                .disabled(pending)
                .help("Close the operation; closure is final")
                .on_press(|s: &mut State| s.open_close())
                .build(k),
        );
    }

    let mut layer = Vec::new();
    let body = match &state.chain {
        Chain::Ready(editor) if editor.detail.id == id => editor_body(state, editor, &mut layer),
        Chain::Failed(message) => failed_chain(k, message),
        _ => reading_chain(k),
    };

    let mut column = col()
        .w_full()
        .h_full()
        .padding(tokens::OPS_PAD)
        .gap(tokens::OPS_GAP)
        .child(header);
    if read_only {
        column = column.child(fixed_banner(k));
    }
    if let Some(error) = &state.write_error {
        column = column.child(refusal_banner(state, error));
    }
    let base = el()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(column.child(body));

    if state.add.is_some() {
        add_dialog(state, k, &mut layer);
    }
    if state.edit.is_some() {
        edit_dialog(state, k, &mut layer);
    }
    if state.close_open {
        close_dialog(state, k, &mut layer);
    }
    if state.readiness_open {
        readiness_dialog(state, k, &mut layer);
    }
    if state.fleet.is_some() {
        fleet_dialog(state, k, &mut layer);
    }
    if state.picker.is_some() {
        commander_dialog(state, k, &mut layer);
    }
    root(base, layer)
}

/// A state badge read from a state that is already on screen.
fn state_badge_name(state: &State, id: i64) -> &str {
    match &state.chain {
        Chain::Ready(editor) if editor.detail.id == id => editor.detail.state.as_str(),
        _ => state
            .all
            .iter()
            .find(|row| row.summary.id == id)
            .map(|row| row.summary.state.as_str())
            .unwrap_or(""),
    }
}

/// The three panes, side by side. The chain takes the room the force and the inspector do not.
fn editor_body(state: &State, editor: &Editor, layer: &mut Vec<El>) -> El {
    let k = &state.kit;
    let read_only = execution::read_only(&editor.detail.state);
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(tokens::OPS_GAP)
        .child(force_pane(state, &editor.detail, layer, read_only))
        .child(chain_pane(state, editor, k, read_only))
        .child(inspector_pane(state, editor, k, read_only))
}

/// The force tray: every rostered hull, its hull number and its place in the operation. A row is
/// a `HullDrag` source; the tray accepts a `NodeDrag` so a hull card can be dragged back to detach.
fn force_pane(state: &State, detail: &OperationDetail, layer: &mut Vec<El>, read_only: bool) -> El {
    let k = &state.kit;
    let force = editor::force(detail);
    let pending = state.pending_write.is_some();
    let mut list = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(tokens::CARD_GAP)
        .scroll(ScrollSpec::default())
        .focusable(true)
        .role("list")
        .label("Force roster");
    if !read_only {
        list = list
            .accepts_payload(|_: &State, payload: &DragPayload| payload.is::<NodeDrag>())
            .on_payload_hover(|s: &mut State, hover: &PayloadHover, _tx| {
                s.hover_drop(hover, DropTarget::Tray);
            })
            .on_payload_drop(|s: &mut State, payload: &DragPayload, _point, _tx| {
                s.drop_payload(payload, DropTarget::Tray);
            });
    }
    for entry in &force.rows {
        let id_unit = entry.id_unit;
        let badge = match entry.status {
            editor::ForceStatus::Placed => BadgeVariant::Neutral,
            editor::ForceStatus::Unplaced => BadgeVariant::Subtle,
            editor::ForceStatus::NoCommander => BadgeVariant::Warning,
        };
        let menu = (!read_only).then(|| {
            Popover::new(format!("force-menu-{id_unit}"))
                .trigger(
                    Button::new("…")
                        .variant(ButtonVariant::GhostMuted)
                        .disabled(pending)
                        .help("Roster")
                        .on_press(move |s: &mut State| s.toggle_remove_menu(id_unit))
                        .build(k),
                )
                .width(tokens::OPS_MENU_W)
                .padding(tokens::GAP)
                .child(
                    col()
                        .w_full()
                        .gap(tokens::CARD_GAP)
                        .child(
                            text(format!("Hull {}", entry.hull_label()))
                                .font(k.ty.caption())
                                .color(k.c.text_muted),
                        )
                        .child(
                            Button::new("Remove from roster")
                                .variant(ButtonVariant::Neutral)
                                .on_press(move |s: &mut State| s.remove_from_roster(id_unit))
                                .build(k),
                        ),
                )
                .open(state.remove_menu == Some(id_unit))
                .on_close(|s: &mut State| s.remove_menu = None)
                .build(k, layer)
        });
        let mut line = col()
            .w_full()
            .gap(tokens::OPS_LINE_GAP)
            .padding(tokens::GAP)
            .radius(k.radius.sm)
            .fill(k.c.layer_02)
            .role("listitem")
            .label(format!(
                "{}, hull {}, {}",
                entry.name,
                entry.hull_label(),
                entry.status.label()
            ));
        if !read_only {
            line = line
                .draggable(move |_: &State| Some(DragPayload::new(HullDrag { id_unit })))
                .drag_preview_label(format!("{} · Hull {}", entry.name, entry.hull_label()))
                .on_payload_drag_end(|s: &mut State, _outcome, _tx| s.drop = None);
        }
        let mut top = row()
            .w_full()
            .items_center()
            .gap(tokens::CARD_GAP)
            .child(
                text(entry.name.clone())
                    .font(k.ty.ui)
                    .color(k.c.text_base)
                    .grow(1.0)
                    .truncate(),
            )
            .child(Badge::new(entry.status.label()).variant(badge).build(k));
        if let Some(menu) = menu {
            top = top.child(menu);
        }
        line = line.child(top).child(
            text(format!("Hull {}", entry.hull_label()))
                .font(k.ty.caption())
                .color(k.c.text_muted),
        );
        list = list.child(line);
    }
    let wash = if !read_only
        && state
            .drop
            .as_ref()
            .is_some_and(|drop| drop.target == DropTarget::Tray)
    {
        k.c.layer_03
    } else {
        k.c.layer_01
    };
    let mut head = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(pane_head(k, "Force", &force.counts_label()))
        .child(spacer());
    if !read_only {
        let can_add = matches!(detail.state.as_str(), "planning" | "preparation") && !pending;
        head = head.child(
            Button::new("+ Add hulls")
                .variant(ButtonVariant::Neutral)
                .disabled(!can_add)
                .help(if can_add {
                    "Add hulls from the fleet register"
                } else {
                    "The force is fixed once execution begins"
                })
                .on_press(|s: &mut State| s.open_fleet())
                .build(k),
        );
    }
    side_pane(k, tokens::OPS_FORCE_W)
        .fill(wash)
        .child(head)
        .child(list)
}

/// The chain canvas and its one focus stop. Pan, zoom, double-click fit and the arrow keys are the
/// kit's canvas and this screen's map; a press maps into the tree's own points and selects the node
/// under it.
fn chain_pane(state: &State, editor: &Editor, k: &Kit, read_only: bool) -> El {
    let tree = editor::layout(&editor.detail.nodes);
    let cards = editor::cards(&editor.detail.nodes);
    let selected = editor.selected;
    let hover = if read_only { None } else { state.drop.clone() };
    let commander_line = state.commander_line.clone();
    let note = format!(
        "{} roots · {} nodes",
        editor::count_roots(&editor.detail.nodes),
        editor::count_nodes(&editor.detail.nodes)
    );
    let content_tree = tree.clone();
    let content_cards = cards.clone();
    let style = ChainStyle {
        palette: k.c,
        typography: k.ty,
        radius: k.radius,
        read_only,
    };
    let canvas = Canvas::scaled(
        |s: &mut State| &mut s.chain_zoom,
        [tree.width.max(1.0), tree.height.max(1.0)],
        move |scale| {
            chain_content(
                &content_tree,
                &content_cards,
                selected,
                hover.as_ref(),
                &commander_line,
                scale,
                style,
            )
        },
    )
    .key("chain-canvas")
    .label("Chain of command")
    .padding(tokens::TREE_PAD)
    .min_scale(tokens::TREE_ZOOM_MIN)
    .max_scale(tokens::TREE_ZOOM_MAX)
    .build(&state.chain_zoom, state.chain_size);

    let pending = state.pending_write.is_some();
    let has_selection = editor.selected.is_some();
    let toolbar = (!read_only).then(|| {
        row()
            .items_center()
            .gap(tokens::CARD_GAP)
            .child(
                Button::new("+ Post")
                    .variant(ButtonVariant::GhostMuted)
                    .disabled(pending || !has_selection)
                    .help("Add a post under the selected node")
                    .on_press(|s: &mut State| s.open_add(NodeFormKind::Post))
                    .build(k),
            )
            .child(
                Button::new("+ Slot")
                    .variant(ButtonVariant::GhostMuted)
                    .disabled(pending || !has_selection)
                    .help("Add a hull slot under the selected node")
                    .on_press(|s: &mut State| s.open_add(NodeFormKind::Slot))
                    .build(k),
            )
            .child(
                Button::new("+ Root")
                    .variant(ButtonVariant::GhostMuted)
                    .disabled(pending)
                    .help("Add another root")
                    .on_press(|s: &mut State| s.open_add(NodeFormKind::Root))
                    .build(k),
            )
    });

    let root_hot = state
        .drop
        .as_ref()
        .is_some_and(|drop| drop.target == DropTarget::Root);
    let root_reason = state
        .drop
        .as_ref()
        .filter(|drop| drop.target == DropTarget::Root)
        .and_then(|drop| drop.reason.as_deref());
    let root_strip = (!read_only).then(|| {
        el().w_full()
            .h(tokens::OPS_ROOT_STRIP_H)
            .px(tokens::GAP)
            .items_center()
            .justify_center()
            .radius(k.radius.sm)
            .fill(if root_hot { k.c.layer_03 } else { k.c.layer_01 })
            .border(
                tokens::HAIRLINE,
                root_reason.map(|_| k.c.danger.fg).unwrap_or(if root_hot {
                    k.c.border_focus
                } else {
                    k.c.border_base
                }),
            )
            .border_dash(tokens::OPS_SLOT_DASH.0, tokens::OPS_SLOT_DASH.1)
            .accepts_payload(|_: &State, payload: &DragPayload| {
                payload.is::<NodeDrag>() || payload.is::<HullDrag>()
            })
            .on_payload_hover(|s: &mut State, hover: &PayloadHover, _tx| {
                s.hover_drop(hover, DropTarget::Root);
            })
            .on_payload_drop(|s: &mut State, payload: &DragPayload, _point, _tx| {
                s.drop_payload(payload, DropTarget::Root);
            })
            .role("group")
            .label("Drop a node here to lift it to the top level")
            .child(
                text(root_reason.unwrap_or("Drop here to lift a node to the top level"))
                    .font(k.ty.caption())
                    .color(if root_reason.is_some() {
                        k.c.danger.fg
                    } else {
                        k.c.text_muted
                    }),
            )
    });

    let reason = (!read_only)
        .then(|| state.drop.as_ref().and_then(|drop| drop.reason.clone()))
        .flatten()
        .or_else(|| {
            state
                .write_error
                .as_ref()
                .map(|error| error.message.clone())
        });
    let hint = reason.unwrap_or_else(|| {
        if read_only {
            "Drag to pan · double-click to fit · +/− zoom".to_string()
        } else {
            "Drag to pan · double-click to fit · +/− zoom · drag a node onto another to re-parent it"
                .to_string()
        }
    });
    let hint_color = if state
        .drop
        .as_ref()
        .is_some_and(|drop| drop.reason.is_some())
        || state.write_error.is_some()
    {
        k.c.danger.fg
    } else {
        k.c.text_faint
    };

    let mut head = row()
        .w_full()
        .items_center()
        .gap(tokens::OPS_GAP)
        .child(pane_head(k, "Chain of command", &note))
        .child(spacer());
    if let Some(toolbar) = toolbar {
        head = head.child(toolbar);
    }
    let mut pane = side_pane(k, 0.0).grow(1.0).min_w(0.0).child(head);
    if let Some(root_strip) = root_strip {
        pane = pane.child(root_strip);
    }
    pane.child(
        el().w_full()
            .grow(1.0)
            .min_h(0.0)
            .on_layout(|s: &mut State, [_, _, w, h]| {
                if (s.chain_size[0] - w).abs() > 0.5 || (s.chain_size[1] - h).abs() > 0.5 {
                    s.chain_size = [w, h];
                }
            })
            .on_press_tx(|s: &mut State, tx: &mut Tx| {
                let Some(point) = tx.press_point() else {
                    return;
                };
                tx.focus("chain-canvas", false);
                let at = s.chain_zoom.to_content([point.x, point.y]);
                let hit = match &s.chain {
                    Chain::Ready(editor) => editor::layout(&editor.detail.nodes).at(at),
                    _ => None,
                };
                if let (Some(id), Chain::Ready(editor)) = (hit, &mut s.chain) {
                    editor.select(id);
                }
            })
            .on_key(|s: &mut State, event: &KeyEvent, tx: &mut Tx| chain_key(s, event, tx))
            .role("group")
            .label("Chain of command")
            .child(canvas),
    )
    .child(text(hint).font(k.ty.caption()).color(hint_color))
}

/// The chain canvas and its one focus stop. Pan, zoom, double-click fit and the arrow keys are the
/// kit's canvas and this screen's map; a press maps into the tree's own points and selects the node
/// under it.
/// The keyboard map the wall's tree already uses: arrows walk the chain, Home and End go to the ends
/// of one sibling run, and Return puts the keyboard in the inspector, which is always on screen in
/// this ticket.
fn chain_key(state: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let nav = match event.key {
        Key::Up => Nav::Up,
        Key::Down => Nav::Down,
        Key::Left => Nav::Left,
        Key::Right => Nav::Right,
        Key::Home => Nav::Home,
        Key::End => Nav::End,
        Key::Enter => {
            if let Chain::Ready(editor) = &mut state.chain
                && editor.selected.is_none()
            {
                editor.selected = editor::first_root(&editor.detail.nodes);
            }
            // The inspector is always drawn in this ticket; Return takes the keyboard there, and
            // Escape or Left gives it back to the chain.
            tx.focus("chain-inspector", false);
            return true;
        }
        _ => return false,
    };
    if let Chain::Ready(editor) = &mut state.chain {
        editor.navigate(nav);
    }
    true
}

/// The inspector: the selected node's fields, read-only. A hull's commander is marked as inherited
/// from `unit_commanders`; nothing here is a `Change` or a `Delete`.
fn inspector_pane(state: &State, editor: &Editor, k: &Kit, read_only: bool) -> El {
    let mut pane = side_pane(k, tokens::OPS_INSPECTOR_W)
        .key("chain-inspector")
        .role("region")
        .label("Inspector")
        .focusable(true)
        .on_key(
            |_: &mut State, event: &KeyEvent, tx: &mut Tx| match event.key {
                Key::Escape | Key::Left => {
                    tx.focus("chain-canvas", false);
                    true
                }
                _ => false,
            },
        );
    let Some(node) = editor.selected_node() else {
        return pane
            .child(pane_head(k, "Inspector", "No node selected"))
            .child(
                text("Select a node in the chain to read its fields.")
                    .font(k.ty.ui)
                    .color(k.c.text_muted),
            );
    };
    let kind = editor::kind(node);
    let variant = match kind {
        Kind::Post => BadgeVariant::Neutral,
        Kind::Hull => BadgeVariant::Subtle,
        Kind::Slot => BadgeVariant::Warning,
    };
    pane = pane.child(pane_head(k, "Inspector", "Read-only")).child(
        row()
            .w_full()
            .items_center()
            .child(Badge::new(kind.label()).variant(variant).build(k))
            .child(spacer()),
    );
    if !read_only {
        pane = pane.child(
            row()
                .w_full()
                .gap(tokens::CARD_GAP)
                .child(
                    Button::new("Edit")
                        .variant(ButtonVariant::Neutral)
                        .disabled(state.pending_write.is_some())
                        .on_press(|s: &mut State| s.open_edit())
                        .build(k),
                )
                .child(
                    Button::new("Commander…")
                        .variant(ButtonVariant::GhostMuted)
                        .disabled(state.pending_write.is_some() || kind != Kind::Post)
                        .help("Appoint a commander on the same vertical line")
                        .on_press(|s: &mut State| {
                            if let Some(node) = s.editor().and_then(Editor::selected_node) {
                                let id = node.id;
                                let name = node.name.clone();
                                s.open_commander(CommanderTarget::Node(id), name);
                            }
                        })
                        .build(k),
                )
                .child(
                    Button::new("Lift")
                        .variant(ButtonVariant::GhostMuted)
                        .disabled(
                            state.pending_write.is_some()
                                || editor::lift_reason(&editor.detail.nodes, node.id).is_some(),
                        )
                        .on_press(|s: &mut State| s.lift_selected())
                        .build(k),
                )
                .child(
                    Button::new("Delete")
                        .variant(ButtonVariant::Danger)
                        .disabled(state.pending_write.is_some())
                        .on_press(|s: &mut State| s.delete_selected())
                        .build(k),
                ),
        );
    }
    pane = pane
        .child(inspector_field(k, "Name", &node.name))
        .child(inspector_field(
            k,
            "Icon",
            node.icon.as_deref().unwrap_or("—"),
        ))
        .child(inspector_field(
            k,
            "Note",
            node.note.as_deref().unwrap_or("—"),
        ))
        .child(inspector_field(
            k,
            "Position title",
            node.position_title.as_deref().unwrap_or("—"),
        ))
        .child(inspector_field(
            k,
            "Echelon",
            &editor::echelon_line(node).unwrap_or_else(|| "—".to_string()),
        ))
        .child(inspector_field(
            k,
            "Commander",
            node.commander_name.as_deref().unwrap_or("—"),
        ));
    if kind == Kind::Hull && node.commander_name.is_some() {
        pane = pane.child(
            text("Inherited from unit_commanders")
                .font(k.ty.caption())
                .color(k.c.text_faint),
        );
    }
    pane = pane
        .child(inspector_field(
            k,
            "Unit",
            node.unit_name.as_deref().unwrap_or("—"),
        ))
        .child(inspector_field(
            k,
            "Hull number",
            node.hull_number.as_deref().unwrap_or("—"),
        ));
    if kind == Kind::Slot {
        pane = pane.child(
            text("No hull and no commander in this slot")
                .font(k.ty.caption())
                .color(k.c.text_faint),
        );
    }
    pane
}

/// A panel that shares the editor's material and rhythm.
fn side_pane(k: &Kit, width: f32) -> El {
    let pane = col()
        .h_full()
        .min_h(0.0)
        .padding(tokens::OPS_GAP)
        .gap(tokens::CARD_GAP)
        .fill(k.c.layer_01)
        .border(tokens::HAIRLINE, k.c.border_base)
        .radius(k.radius.md);
    if width > 0.0 { pane.w(width) } else { pane }
}

/// A pane's title and its one-line note.
fn pane_head(k: &Kit, title: &str, note: &str) -> El {
    col()
        .gap(tokens::OPS_LINE_GAP)
        .child(
            text(title.to_string())
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            text(note.to_string())
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
}

/// One read-only inspector field: its label, its value, and absence as a dash rather than a blank.
fn inspector_field(k: &Kit, label: &str, value: &str) -> El {
    col()
        .w_full()
        .gap(tokens::OPS_LINE_GAP)
        .child(
            text(label.to_string())
                .font(k.ty.small)
                .color(k.c.text_muted),
        )
        .child(
            text(value.to_string())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap(),
        )
}

/// The chain's content at one drawing scale: the connectors first, then the cards. Below
/// `TREE_SECONDARY_MIN` a card keeps its name and its kind word and drops the lines that would be
/// unreadable at that zoom.
#[derive(Clone, Copy)]
struct ChainStyle {
    palette: Palette,
    typography: Type,
    radius: Radius,
    /// Execution and closure draw the tree, not its edits.
    read_only: bool,
}

fn chain_content(
    tree: &editor::Tree,
    cards: &std::collections::HashMap<i64, NodeCard>,
    selected: Option<i64>,
    hover: Option<&DropHover>,
    commander_line: &[i64],
    scale: f32,
    style: ChainStyle,
) -> El {
    let mut content = el();
    for link in &tree.links {
        let lit = commander_line.contains(&link.from) && commander_line.contains(&link.to);
        content = content.child(chain_link(link, lit, style.palette));
    }
    for placed in &tree.nodes {
        let Some(card) = cards.get(&placed.id) else {
            continue;
        };
        content = content.child(chain_card(
            card,
            placed,
            selected == Some(card.id),
            hover.filter(|drop| drop.target == DropTarget::Node(card.id)),
            commander_line.contains(&card.id),
            scale,
            style,
        ));
    }
    content
}

/// One connector, as a shape in the tree's own points.
fn chain_link(link: &editor::Link, lit: bool, palette: Palette) -> El {
    let (mut left, mut top) = (f32::MAX, f32::MAX);
    let (mut right, mut bottom) = (f32::MIN, f32::MIN);
    for [x, y] in &link.points {
        left = left.min(*x);
        top = top.min(*y);
        right = right.max(*x);
        bottom = bottom.max(*y);
    }
    let w = (right - left).max(1.0);
    let h = (bottom - top).max(1.0);
    let points: Vec<[f32; 2]> = link
        .points
        .iter()
        .map(|[x, y]| [x - left, y - top])
        .collect();
    let shape = Shape::new().view_box(w, h).stroke(
        points,
        if lit {
            tokens::TREE_LINK_W * 2.0
        } else {
            tokens::TREE_LINK_W
        },
        if lit {
            palette.bg_accent
        } else {
            palette.border_strong
        },
    );
    el().key(format!("chain-link-{}-{}", link.from, link.to))
        .absolute(left, top)
        .size(w, h)
        .shape(shape)
}

/// One card in the canvas. The plate's height was computed from the lines this function draws, so
/// the last line is never clipped to keep a constant.
fn chain_card(
    card: &NodeCard,
    placed: &editor::Placed,
    selected: bool,
    hover: Option<&DropHover>,
    in_line: bool,
    scale: f32,
    style: ChainStyle,
) -> El {
    let ChainStyle {
        palette,
        typography,
        radius,
        read_only,
    } = style;
    let (fill, edge, ink) = match card.kind {
        Kind::Post => (palette.layer_02, palette.border_strong, palette.text_base),
        Kind::Hull => (palette.layer_03, palette.border_strong, palette.text_base),
        Kind::Slot => (palette.layer_01, palette.border_muted, palette.text_muted),
    };
    let mut body = col()
        .key(format!("chain-node-{}", card.id))
        .absolute(placed.rect.x, placed.rect.y)
        .size(placed.rect.w, placed.rect.h)
        .padding(tokens::GAP)
        .gap(tokens::CARD_GAP)
        .justify_start()
        .radius(radius.sm)
        .fill(fill)
        .border(tokens::HAIRLINE, edge)
        .role("group")
        .label(card.accessible.clone());
    if card.kind == Kind::Slot {
        body = body.border_dash(tokens::OPS_SLOT_DASH.0, tokens::OPS_SLOT_DASH.1);
    }
    if selected {
        body = body.outline(
            tokens::OPS_SELECT_RING,
            tokens::OPS_SELECT_RING,
            palette.border_focus,
        );
    }
    if in_line {
        body = body
            .border(tokens::OPS_SELECT_RING, palette.bg_accent)
            .outline(0.0, 0.0, palette.bg_accent);
    }
    if let Some(hover) = hover {
        body = body.outline(
            2.0,
            2.0,
            if hover.reason.is_some() {
                palette.danger.fg
            } else {
                palette.success.fg
            },
        );
    }
    let id = card.id;
    if !read_only {
        body = body
            .draggable(move |_: &State| Some(DragPayload::new(NodeDrag { id })))
            .drag_preview_label(card.name.clone())
            .on_payload_drag_end(|s: &mut State, _outcome, _tx| s.drop = None)
            .accepts_payload(|_: &State, payload: &DragPayload| {
                payload.is::<NodeDrag>() || payload.is::<HullDrag>()
            })
            .on_payload_hover(move |s: &mut State, hover: &PayloadHover, _tx| {
                s.hover_drop(hover, DropTarget::Node(id));
            })
            .on_payload_drop(move |s: &mut State, payload: &DragPayload, _point, _tx| {
                s.drop_payload(payload, DropTarget::Node(id));
            });
    }
    let mut header = row().w_full().gap(tokens::CARD_GAP).items_center().child(
        text(card.name.clone())
            .font(tokens::LABEL)
            .color(ink)
            .grow(1.0)
            .truncate(),
    );
    if !card.tag().is_empty() {
        header = header.child(
            text(card.tag())
                .font(typography.small)
                .color(palette.text_faint),
        );
    }
    body = body.child(header);

    if scale >= tokens::TREE_SECONDARY_MIN {
        if let Some(title) = &card.title {
            body = body.child(
                text(title.clone())
                    .font(tokens::LABEL)
                    .color(palette.text_muted)
                    .truncate(),
            );
        }
        if let Some(commander) = &card.commander {
            body = body.child(
                text(commander.clone())
                    .font(tokens::LABEL)
                    .color(palette.text_muted)
                    .truncate(),
            );
        }
        if let Some(echelon) = &card.echelon {
            body = body.child(
                text(echelon.clone())
                    .font(tokens::LABEL)
                    .color(palette.text_faint)
                    .truncate(),
            );
        }
        if let Some(hull) = &card.hull {
            body = body.child(
                text(hull.clone())
                    .font(tokens::LABEL)
                    .color(palette.text_faint)
                    .truncate(),
            );
        }
        if card.kind == Kind::Slot {
            body = body.child(
                text("Empty slot")
                    .font(tokens::LABEL)
                    .color(palette.text_faint),
            );
        }
    }
    body
}

fn reading_chain(k: &Kit) -> El {
    el().w_full().grow(1.0).min_h(0.0).child(
        col()
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .gap(tokens::CARD_GAP)
            .child(
                text("Reading the chain…")
                    .font(k.ty.ui)
                    .color(k.c.text_base),
            )
            .child(
                text("The force and the chain arrive from Minos.")
                    .font(k.ty.caption())
                    .color(k.c.text_muted),
            ),
    )
}

fn failed_chain(k: &Kit, message: &str) -> El {
    el().w_full().grow(1.0).min_h(0.0).child(
        col()
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .gap(tokens::OPS_GAP)
            .child(
                text("The chain could not be read")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base),
            )
            .child(text(message.to_string()).font(k.ty.ui).color(k.c.danger.fg))
            .child(
                Button::new("Retry")
                    .variant(ButtonVariant::Neutral)
                    .on_press(|s: &mut State| s.retry_detail())
                    .build(k),
            ),
    )
}

/// The commander picker. Every candidate says whether they are free, already on this chain, or
/// command another branch; selecting a free/on-chain candidate lights their line through the tree.
/// An `elsewhere` candidate is disabled, and no path here can send a clear.
/// The fleet sheet: pick hulls from the CMS register, say where they go, and read each hull's own
/// answer. The results replace the picking body in the same dialog — a partial run is not a toast.
fn fleet_dialog(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(sheet) = &state.fleet else {
        return;
    };
    let pending = sheet.running || sheet.retrying.is_some();
    let detail = state.editor().map(|editor| &editor.detail);
    // Select menus mount as layers of their own; they are appended after the dialog so the list is
    // above the panel that anchors it.
    let mut menus = Vec::new();

    let close = |s: &mut State| {
        if !s
            .fleet
            .as_ref()
            .is_some_and(|sheet| sheet.running || sheet.retrying.is_some())
        {
            s.close_fleet();
        }
    };

    if sheet.results {
        let summary = batch::summary(&sheet.rows);
        let mut list = col()
            .w_full()
            .max_h(tokens::OPS_FLEET_LIST_H)
            .gap(tokens::CARD_GAP)
            .scroll(ScrollSpec::default())
            .focusable(true)
            .role("list")
            .label("Batch results");
        for entry in &sheet.rows {
            let color = match &entry.result {
                PlacementResult::Placed { .. } => k.c.success.fg,
                PlacementResult::NotPlaced { .. } => k.c.danger.fg,
                PlacementResult::Unconfirmed { .. } => k.c.danger.fg,
                PlacementResult::AlreadyInTree { .. } => k.c.text_muted,
                PlacementResult::NotAttempted => k.c.text_muted,
            };
            let id = entry.id_unit;
            let can_retry = entry.can_retry();
            let show = entry.show_node();
            let mut line = row()
                .w_full()
                .items_center()
                .gap(tokens::CARD_GAP)
                .padding(tokens::GAP)
                .radius(k.radius.sm)
                .fill(k.c.layer_02)
                .role("listitem")
                .label(format!("{}, {}", entry.name, entry.label()))
                .child(
                    col()
                        .gap(tokens::OPS_LINE_GAP)
                        .grow(1.0)
                        .child(
                            text(entry.name.clone())
                                .font(k.ty.ui_medium)
                                .color(k.c.text_base),
                        )
                        .child(text(entry.label()).font(k.ty.caption()).color(color)),
                );
            if let Some(node) = show {
                line = line.child(
                    Button::new("Show")
                        .variant(ButtonVariant::GhostMuted)
                        .help("Select the node in the tree")
                        .on_press(move |s: &mut State| s.show_fleet_node(node))
                        .build(k),
                );
            }
            if can_retry {
                line = line.child(
                    Button::new("Retry")
                        .variant(ButtonVariant::Neutral)
                        .disabled(pending)
                        .help("Re-read the operation, then place it once")
                        .on_press(move |s: &mut State| s.retry_fleet(id))
                        .build(k),
                );
            }
            list = list.child(line);
        }
        let mut body = col()
            .w_full()
            .gap(tokens::OPS_GAP)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(tokens::CARD_GAP)
                    .child(
                        text("Result")
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base)
                            .grow(1.0),
                    )
                    .child(
                        Badge::new(format!("{} rows", sheet.rows.len()))
                            .variant(BadgeVariant::Subtle)
                            .build(k),
                    ),
            )
            .child(
                text("The roster add is kept; each hull's placement is its own result.")
                    .font(k.ty.caption())
                    .color(k.c.text_muted),
            )
            .child(list);
        if let Some(error) = &sheet.run_error {
            body = body.child(
                text(error.clone())
                    .font(k.ty.ui_medium)
                    .color(k.c.danger.fg),
            );
        }
        let footer = row()
            .w_full()
            .items_center()
            .gap(tokens::CARD_GAP)
            .child(
                text(summary.label())
                    .font(k.ty.caption())
                    .color(k.c.text_muted),
            )
            .child(spacer())
            .child(
                Button::new("Done")
                    .variant(ButtonVariant::Contrast)
                    .on_press(|s: &mut State| s.close_fleet())
                    .build(k),
            );
        Dialog::new("add-hulls", "Add hulls")
            .open(true)
            .width(tokens::OPS_FLEET_W)
            .fit()
            .on_close(close)
            .child(body)
            .footer(footer)
            .build(k, layer);
        layer.extend(menus);
        return;
    }

    let search = col()
        .w(tokens::OPS_SEARCH_W)
        .gap(tokens::CARD_GAP)
        .child(text("Search").font(tokens::LABEL).color(k.c.text_muted))
        .child(
            TextInput::new(&sheet.search)
                .label("Search hulls")
                .placeholder("Name or hull number")
                .width(Some(tokens::OPS_SEARCH_W))
                .on_edit(|s: &mut State| &mut s.fleet.as_mut().expect("the fleet sheet").search)
                .on_submit(|s: &mut State, _tx| s.search_fleet())
                .build(k),
        );
    let search = row().items_end().gap(tokens::CARD_GAP).child(search).child(
        Button::new("Search")
            .variant(ButtonVariant::Neutral)
            .on_press(|s: &mut State| s.search_fleet())
            .build(k),
    );

    let mut branch_options = vec!["All branches".to_string()];
    branch_options.extend(
        state
            .branch_choices
            .iter()
            .map(|branch| branch.name.clone()),
    );
    let branches = Select::new("fleet-branch", &branch_options)
        .label("Branch")
        .width(tokens::OPS_FILTER_W)
        .current(Some(&sheet.branch))
        .open(sheet.branch_open)
        .on_toggle(|s: &mut State| {
            if let Some(sheet) = &mut s.fleet {
                sheet.branch_open = !sheet.branch_open;
                sheet.class_open = false;
                sheet.post_open = false;
            }
        })
        .on_close(|s: &mut State| {
            if let Some(sheet) = &mut s.fleet {
                sheet.branch_open = false;
            }
        })
        .on_choose(|s: &mut State, value: &str, _tx| s.fleet_branch(value))
        .build(k, &mut menus);
    let branches = col()
        .w(tokens::OPS_FILTER_W)
        .gap(tokens::CARD_GAP)
        .child(text("Branch").font(tokens::LABEL).color(k.c.text_muted))
        .child(branches);

    let mut class_options = vec!["All classes".to_string()];
    class_options.extend(state.fleet_classes.iter().map(|class| class.name.clone()));
    let classes = Select::new("fleet-class", &class_options)
        .label("Class")
        .width(tokens::OPS_FILTER_W)
        .current(Some(&sheet.class))
        .open(sheet.class_open)
        .on_toggle(|s: &mut State| {
            if let Some(sheet) = &mut s.fleet {
                sheet.class_open = !sheet.class_open;
                sheet.branch_open = false;
                sheet.post_open = false;
            }
        })
        .on_close(|s: &mut State| {
            if let Some(sheet) = &mut s.fleet {
                sheet.class_open = false;
            }
        })
        .on_choose(|s: &mut State, value: &str, _tx| s.fleet_class(value))
        .build(k, &mut menus);
    let classes = col()
        .w(tokens::OPS_FILTER_W)
        .gap(tokens::CARD_GAP)
        .child(text("Class").font(tokens::LABEL).color(k.c.text_muted))
        .child(classes);

    let filters = row()
        .w_full()
        .items_end()
        .gap(tokens::OPS_GAP)
        .child(search)
        .child(branches)
        .child(classes)
        .child(spacer());

    let mut list = col()
        .w_full()
        .max_h(tokens::OPS_FLEET_LIST_H)
        .gap(tokens::CARD_GAP)
        .scroll(ScrollSpec::default())
        .focusable(true)
        .role("list")
        .label("Fleet hulls");
    if sheet.loading && sheet.units.is_empty() {
        list = list.child(
            text("Reading the fleet…")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    }
    if let Some(error) = &sheet.error {
        list = list.child(text(error.clone()).font(k.ty.ui).color(k.c.danger.fg));
    }
    if !sheet.loading && sheet.error.is_none() && sheet.units.is_empty() {
        list = list.child(
            text("No hulls match these filters.")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    }
    for unit in &sheet.units {
        let on_roster = detail.is_some_and(|detail| batch::on_roster(detail, unit.id));
        let checked = sheet.selected.contains(unit.id);
        let checkbox = Checkbox::new(checked)
            .label(format!("Add {}", unit.name))
            .hide_label()
            .disabled(on_roster || pending)
            .on_toggle({
                let unit = unit.clone();
                move |s: &mut State| s.toggle_fleet_unit(unit.clone())
            })
            .build(k);
        let mut line = row()
            .w_full()
            .items_center()
            .gap(tokens::CARD_GAP)
            .padding(tokens::CARD_GAP)
            .radius(k.radius.sm)
            .fill(if on_roster {
                k.c.layer_01
            } else {
                k.c.layer_02
            })
            .role("listitem")
            .label(format!(
                "{}, hull {}, {}, {}",
                unit.name,
                unit.hull_label(),
                unit.class_branch_label(),
                if on_roster { "On roster" } else { "Available" }
            ))
            .child(checkbox)
            .child(
                col()
                    .gap(tokens::OPS_LINE_GAP)
                    .grow(1.0)
                    .child(
                        text(unit.name.clone())
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base),
                    )
                    .child(
                        text(format!(
                            "Hull {} · {}",
                            unit.hull_label(),
                            unit.class_branch_label()
                        ))
                        .font(k.ty.caption())
                        .color(k.c.text_muted),
                    ),
            )
            .child(if on_roster {
                Badge::new("On roster")
                    .variant(BadgeVariant::Subtle)
                    .build(k)
            } else {
                Badge::new("Available")
                    .variant(BadgeVariant::Success)
                    .build(k)
            });
        if on_roster {
            line = line
                .border_dash(tokens::OPS_SLOT_DASH.0, tokens::OPS_SLOT_DASH.1)
                .layer_opacity(0.65);
        }
        list = list.child(line);
    }

    let pagination = sheet.pagination;
    let pages = pagination.map(|page| page.total_pages).unwrap_or(1);
    let total = pagination.map(|page| page.total_records);
    let page_row = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(
            Button::new("Previous")
                .variant(ButtonVariant::GhostMuted)
                .disabled(pending || sheet.page <= 1)
                .on_press(|s: &mut State| s.fleet_page(-1))
                .build(k),
        )
        .child(
            text(format!("Page {} of {}", sheet.page, pages.max(1)))
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(
            Button::new("Next")
                .variant(ButtonVariant::GhostMuted)
                .disabled(pending || pagination.is_none_or(|page| !page.has_next_page))
                .on_press(|s: &mut State| s.fleet_page(1))
                .build(k),
        )
        .child(spacer())
        .child(
            text(match total {
                Some(total) => format!("{total} hulls"),
                None => String::new(),
            })
            .font(k.ty.caption())
            .color(k.c.text_faint),
        );

    let posts = detail.map(batch::posts).unwrap_or_default();
    let mut destination = col()
        .w_full()
        .gap(tokens::CARD_GAP)
        .child(text("Destination").font(k.ty.small).color(k.c.text_muted))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(tokens::CARD_GAP)
                .child(
                    Button::new("Roster only")
                        .variant(if sheet.under_post {
                            ButtonVariant::Neutral
                        } else {
                            ButtonVariant::Contrast
                        })
                        .disabled(pending)
                        .on_press(|s: &mut State| s.fleet_destination(false))
                        .build(k),
                )
                .child(
                    Button::new("Under a post")
                        .variant(if sheet.under_post {
                            ButtonVariant::Contrast
                        } else {
                            ButtonVariant::Neutral
                        })
                        .disabled(pending || posts.is_empty())
                        .help(if posts.is_empty() {
                            "No post in this tree has a commander yet"
                        } else {
                            "Give every hull a slot under one post"
                        })
                        .on_press(|s: &mut State| s.fleet_destination(true))
                        .build(k),
                ),
        );
    if sheet.under_post {
        if posts.is_empty() {
            destination = destination.child(
                text(
                    "No post in this tree has a commander yet; add one first, or use Roster only.",
                )
                .font(k.ty.caption())
                .color(k.c.text_muted),
            );
        } else {
            let names = posts
                .iter()
                .map(|post| post.name.clone())
                .collect::<Vec<_>>();
            let post = Select::new("fleet-post", &names)
                .label("Post")
                .width(tokens::OPS_FILTER_W)
                .placeholder("Choose a post")
                .current(sheet.post_name.as_deref())
                .open(sheet.post_open)
                .on_toggle(|s: &mut State| {
                    if let Some(sheet) = &mut s.fleet {
                        sheet.post_open = !sheet.post_open;
                        sheet.branch_open = false;
                        sheet.class_open = false;
                    }
                })
                .on_close(|s: &mut State| {
                    if let Some(sheet) = &mut s.fleet {
                        sheet.post_open = false;
                    }
                })
                .on_choose(|s: &mut State, value: &str, _tx| s.fleet_post(value))
                .build(k, &mut menus);
            let post = col()
                .w(tokens::OPS_FILTER_W)
                .gap(tokens::CARD_GAP)
                .child(text("Post").font(tokens::LABEL).color(k.c.text_muted))
                .child(post);
            destination = destination.child(post).child(
                text("Each hull gets a slot under this post; the slot takes the hull's name.")
                    .font(k.ty.caption())
                    .color(k.c.text_muted),
            );
        }
    }
    destination = destination.child(
        text("Hulls without a commander can be added now; preparation will wait for them.")
            .font(k.ty.caption())
            .color(k.c.text_faint),
    );

    let mut body = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(
            text("The fleet is the CMS register; a hull that has never reported still belongs.")
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(filters)
        .child(list)
        .child(page_row)
        .child(destination);
    if let Some(error) = &sheet.run_error {
        body = body.child(
            text(error.clone())
                .font(k.ty.ui_medium)
                .color(k.c.danger.fg),
        );
    }
    if let Some(error) = &state.fleet_classes_error {
        body = body.child(
            text(format!("Class filter unavailable: {error}"))
                .font(k.ty.caption())
                .color(k.c.text_muted),
        );
    }
    if sheet.running {
        body = body.child(
            text("Writing the roster, then placing each hull…")
                .font(k.ty.caption())
                .color(k.c.text_muted),
        );
    }

    let count = sheet.selected.len();
    let primary = if sheet.under_post {
        format!("Add {count} and place")
    } else {
        format!("Add {count}")
    };
    let can = !pending && count > 0 && sheet.destination().is_some();
    let footer = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(
            text(format!("{count} of {} selected", batch::MAX_SELECTED))
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(spacer())
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .disabled(pending)
                .on_press(|s: &mut State| s.close_fleet())
                .build(k),
        )
        .child(
            Button::new(primary)
                .variant(ButtonVariant::Contrast)
                .disabled(!can)
                .on_press(|s: &mut State| s.submit_fleet())
                .build(k),
        );

    Dialog::new("add-hulls", "Add hulls")
        .open(true)
        .width(tokens::OPS_FLEET_W)
        .fit()
        .on_close(close)
        .child(body)
        .footer(footer)
        .build(k, layer);
    layer.extend(menus);
}

fn commander_dialog(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(picker) = &state.picker else {
        return;
    };
    let pending = state.pending_write.is_some();
    let search = row()
        .w_full()
        .items_end()
        .gap(tokens::CARD_GAP)
        .child(
            TextInput::new(&picker.search)
                .label("Search people")
                .placeholder("Search people")
                .width(Some(tokens::OPS_SEARCH_W))
                .on_edit(|s: &mut State| {
                    &mut s.picker.as_mut().expect("the commander picker").search
                })
                .build(k),
        )
        .child(
            Button::new("Search")
                .variant(ButtonVariant::Neutral)
                .on_press(|s: &mut State| s.search_users())
                .build(k),
        );

    let mut list = col()
        .w_full()
        .h(tokens::OPS_PICKER_LIST_H)
        .gap(tokens::CARD_GAP)
        .scroll(ScrollSpec::default())
        .focusable(true)
        .role("list")
        .label("Commander candidates");
    let unit_target = matches!(picker.target, CommanderTarget::Unit(_));
    for user in &picker.users {
        let rank = state.commander_rank(user.id);
        let elsewhere = rank
            .as_ref()
            .is_some_and(|rank| rank.relation == editor::CommanderRelation::Elsewhere);
        let selected = picker.selected == Some(user.id);
        let id = user.id;
        let meta = [user.pangkat.clone(), user.nrp.clone(), user.jabatan.clone()]
            .into_iter()
            .flatten()
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let relation = if unit_target {
            "Standing hull appointment".to_string()
        } else {
            match rank
                .as_ref()
                .expect("a post picker classifies every candidate")
                .relation
            {
                editor::CommanderRelation::Free => "Free · appointable anywhere".to_string(),
                editor::CommanderRelation::OnChain => {
                    "On this chain · keeps one vertical line".to_string()
                }
                editor::CommanderRelation::Elsewhere => format!(
                    "Commands {} · not on this chain",
                    rank.as_ref()
                        .and_then(|rank| rank.branch.as_deref())
                        .unwrap_or("another branch")
                ),
            }
        };
        let mut row = col()
            .w_full()
            .gap(tokens::OPS_LINE_GAP)
            .padding(tokens::GAP)
            .radius(k.radius.sm)
            .fill(if selected { k.c.layer_03 } else { k.c.layer_02 })
            .border(
                tokens::HAIRLINE,
                if selected {
                    k.c.border_focus
                } else {
                    k.c.border_base
                },
            )
            .role("button")
            .label(format!("{}, {relation}", user.name))
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(tokens::CARD_GAP)
                    .child(
                        text(user.name.clone())
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(text(meta).font(k.ty.caption()).color(k.c.text_muted)),
            )
            .child(
                text(relation).font(k.ty.caption()).color(if elsewhere {
                    k.c.danger.fg
                } else if rank
                    .as_ref()
                    .is_some_and(|rank| rank.relation == editor::CommanderRelation::OnChain)
                {
                    k.c.success.fg
                } else {
                    k.c.text_muted
                }),
            );
        if elsewhere {
            row = row.layer_opacity(0.5);
        } else {
            row = row
                .focusable(true)
                .on_press(move |s: &mut State| s.preview_commander(id));
        }
        list = list.child(row);
    }

    let selected_ok = picker.selected.is_some_and(|id| {
        if unit_target {
            true
        } else {
            state
                .commander_rank(id)
                .is_some_and(|rank| rank.relation != editor::CommanderRelation::Elsewhere)
        }
    });
    let mut body = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(
            text(format!("Appoint {}", picker.target_name))
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(search)
        .child(list);
    if picker.loading && picker.users.is_empty() {
        body = body.child(
            text("Loading people…")
                .font(k.ty.caption())
                .color(k.c.text_muted),
        );
    }
    if !unit_target {
        body = body.child(
            text(
                "A post always names a commander. To make it a hull slot, delete the post and add a slot.",
            )
            .font(k.ty.caption())
            .color(k.c.text_faint),
        );
    }
    if let Some(error) = &picker.error {
        body = body.child(
            text(error.clone())
                .font(k.ty.caption())
                .color(k.c.danger.fg),
        );
    }
    for (field, reason) in &picker.fields {
        body = body.child(
            text(format!("{field}: {reason}"))
                .font(k.ty.caption())
                .color(k.c.danger.fg),
        );
    }

    let (verb, variant) = match picker.target {
        CommanderTarget::NewPost { .. } => ("Choose", ButtonVariant::Neutral),
        CommanderTarget::Node(_) | CommanderTarget::Unit(_) => ("Appoint", ButtonVariant::Contrast),
    };
    let footer = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(spacer())
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.close_commander())
                .build(k),
        )
        .child(
            Button::new(verb)
                .variant(variant)
                .disabled(pending || !selected_ok)
                .on_press(|s: &mut State| s.appoint_selected())
                .build(k),
        );
    Dialog::new("commander-picker", "Commander")
        .open(true)
        .width(tokens::OPS_PICKER_W)
        .fit()
        .movable(state.picker_offset, |s: &mut State, at| {
            s.picker_offset = at
        })
        .on_close(|s: &mut State| s.close_commander())
        .child(body)
        .footer(footer)
        .build(k, layer);
}

/// The editor's readiness chip: the state's word when it is running or closed, otherwise the
/// blocking count or `Ready`.
fn readiness_chip(state: &State, state_name: &str) -> String {
    match state_name {
        "execution" => "Running".to_string(),
        "closure" => "Closed".to_string(),
        _ => match &state.readiness {
            Some(readiness) => readiness.chip_label(),
            None if state.readiness_error.is_some() => "Readiness ?".to_string(),
            None => "Readiness".to_string(),
        },
    }
}

/// The readiness panel. MUST FIX blocks preparation; CAN WAIT is the unplaced roster and never
/// blocks. The two lists stay apart all the way to the footer.
fn readiness_dialog(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(editor) = state.editor() else {
        return;
    };
    let state_name = editor.detail.state.clone();
    let pending = state.pending_write.is_some() || state.appointment_pending;
    let Some(readiness) = &state.readiness else {
        let message = state
            .readiness_error
            .clone()
            .unwrap_or_else(|| "Reading readiness…".to_string());
        Dialog::new("readiness", "Readiness")
            .open(true)
            .width(tokens::OPS_READINESS_W)
            .fit()
            .on_close(|s: &mut State| s.close_readiness())
            .child(
                col()
                    .w_full()
                    .gap(tokens::OPS_GAP)
                    .child(text(message).font(k.ty.ui).color(k.c.text_muted)),
            )
            .footer(
                row().w_full().items_center().child(spacer()).child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut State| s.close_readiness())
                        .build(k),
                ),
            )
            .build(k, layer);
        return;
    };

    let mut must_fix = col()
        .w_full()
        .max_h(tokens::OPS_READINESS_LIST_H)
        .gap(tokens::CARD_GAP)
        .scroll(ScrollSpec::default())
        .focusable(true)
        .role("list")
        .label("Hulls with no commander");
    if readiness.blocking.is_empty() {
        must_fix = must_fix.child(
            text("Every rostered hull has a current commander.")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    }
    for hull in &readiness.blocking {
        let unit = hull.id_unit;
        let name = hull.name.clone();
        must_fix = must_fix.child(
            row()
                .w_full()
                .items_center()
                .gap(tokens::CARD_GAP)
                .padding(tokens::GAP)
                .radius(k.radius.sm)
                .fill(k.c.danger.bg)
                .border(tokens::HAIRLINE, k.c.danger.border)
                .role("listitem")
                .label(format!("{}, {}", hull.name, hull.hull_label()))
                .child(
                    col()
                        .gap(tokens::OPS_LINE_GAP)
                        .grow(1.0)
                        .child(
                            text(hull.name.clone())
                                .font(k.ty.ui_medium)
                                .color(k.c.text_base),
                        )
                        .child(
                            text(hull.hull_label())
                                .font(k.ty.caption())
                                .color(k.c.text_muted),
                        ),
                )
                .child(
                    Button::new("Appoint")
                        .variant(ButtonVariant::Neutral)
                        .disabled(pending)
                        .on_press(move |s: &mut State| s.appoint_hull(unit, name.clone()))
                        .build(k),
                ),
        );
    }

    let mut can_wait = col()
        .w_full()
        .max_h(tokens::OPS_READINESS_LIST_H)
        .gap(tokens::CARD_GAP)
        .scroll(ScrollSpec::default())
        .focusable(true)
        .role("list")
        .label("Unplaced rostered hulls");
    if readiness.advisory.is_empty() {
        can_wait = can_wait.child(
            text("Every rostered hull is in the tree.")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    }
    for hull in &readiness.advisory {
        can_wait = can_wait.child(
            row()
                .w_full()
                .items_center()
                .gap(tokens::CARD_GAP)
                .padding(tokens::GAP)
                .radius(k.radius.sm)
                .fill(k.c.layer_02)
                .role("listitem")
                .label(format!("{}, {}", hull.name, hull.hull_label()))
                .child(
                    text(hull.name.clone())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .grow(1.0),
                )
                .child(
                    text(hull.hull_label())
                        .font(k.ty.caption())
                        .color(k.c.text_muted),
                ),
        );
    }

    let mut body = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text("MUST FIX")
                        .font(k.ty.small_medium)
                        .color(k.c.danger.fg),
                )
                .child(spacer())
                .child(
                    text(format!("{} blocking", readiness.blocking.len()))
                        .font(k.ty.caption())
                        .color(k.c.text_muted),
                ),
        )
        .child(
            text("preparation is refused until each one has one.")
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(must_fix)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text("CAN WAIT")
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted),
                )
                .child(spacer())
                .child(
                    text(format!("{} unplaced", readiness.advisory.len()))
                        .font(k.ty.caption())
                        .color(k.c.text_muted),
                ),
        )
        .child(
            text("they can join the tree while the operation is prepared.")
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(can_wait);
    if let Some(error) = &state.advance_error {
        body = body.child(
            text(error.message.clone())
                .font(k.ty.ui_medium)
                .color(k.c.danger.fg),
        );
        for (field, reason) in &error.fields {
            body = body.child(
                text(format!("{field}: {reason}"))
                    .font(k.ty.caption())
                    .color(k.c.danger.fg),
            );
        }
        for hull in &error.details {
            body = body.child(
                text(format!("Uncommanded: {hull}"))
                    .font(k.ty.caption())
                    .color(k.c.danger.fg),
            );
        }
    }

    let next = readiness::next_state(&state_name);
    let can = state.can_advance() && !pending;
    let mut footer = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(
            text(readiness.fix_label())
                .font(k.ty.caption())
                .color(if readiness.ready() {
                    k.c.success.fg
                } else {
                    k.c.danger.fg
                }),
        )
        .child(spacer());
    if let Some(next) = next {
        footer = footer.child(
            Button::new(format!("Advance to {next}"))
                .variant(ButtonVariant::Contrast)
                .disabled(!can)
                .on_press(|s: &mut State| s.advance())
                .build(k),
        );
    }
    footer = footer.child(
        Button::new("Cancel")
            .variant(ButtonVariant::Ghost)
            .on_press(|s: &mut State| s.close_readiness())
            .build(k),
    );

    Dialog::new("readiness", "Readiness")
        .open(true)
        .width(tokens::OPS_READINESS_W)
        .fit()
        .on_close(|s: &mut State| s.close_readiness())
        .child(body)
        .footer(footer)
        .build(k, layer);
}

/// The quiet banner the fixed rungs carry. It names the rule and no time: no operation payload holds
/// a state-change instant, so "since 09:12" would be invented.
fn fixed_banner(k: &Kit) -> El {
    row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .padding(tokens::GAP)
        .radius(k.radius.sm)
        .fill(k.c.layer_02)
        .border(tokens::HAIRLINE, k.c.border_base)
        .role("status")
        .label(execution::FIXED)
        .child(
            text(execution::FIXED)
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
}

/// The one move execution offers: closure, confirmed. A refusal stays in the confirm with the fields
/// Minos named; a 400 `state` is not a page sentence with the field lost.
fn close_dialog(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let pending = state.pending_write.is_some();
    let mut body = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(
            text(execution::CONFIRM)
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap(),
        )
        .child(
            text("The operation stays readable after closure; it cannot be reopened.")
                .font(k.ty.caption())
                .color(k.c.text_muted),
        );
    if let Some(error) = &state.close_error {
        body = body.child(
            text(error.message.clone())
                .font(k.ty.ui_medium)
                .color(k.c.danger.fg),
        );
        for (field, reason) in &error.fields {
            body = body.child(
                text(format!("{field}: {reason}"))
                    .font(k.ty.caption())
                    .color(k.c.danger.fg),
            );
        }
        for detail in &error.details {
            body = body.child(
                text(detail.clone())
                    .font(k.ty.caption())
                    .color(k.c.danger.fg),
            );
        }
    }
    let footer = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(spacer())
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .disabled(pending)
                .on_press(|s: &mut State| s.close_close())
                .build(k),
        )
        .child(
            Button::new("Close operation")
                .variant(ButtonVariant::Danger)
                .disabled(pending)
                .on_press(|s: &mut State| s.confirm_close())
                .build(k),
        );
    Dialog::new("close-operation", "Close operation?")
        .open(true)
        .width(tokens::OPS_DIALOG_W)
        .fit()
        .on_close(|s: &mut State| s.close_close())
        .child(body)
        .footer(footer)
        .build(k, layer);
}

/// A refused write, in the operator's words. The field sentences are the point: a 400 that named
/// `name` is not a page sentence with the field lost.
fn refusal_banner(state: &State, error: &WriteError) -> El {
    let k = &state.kit;
    let mut banner = col()
        .w_full()
        .gap(tokens::OPS_LINE_GAP)
        .padding(tokens::GAP)
        .radius(k.radius.sm)
        .fill(k.c.danger.bg)
        .border(tokens::HAIRLINE, k.c.danger.border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(tokens::CARD_GAP)
                .child(
                    text(error.message.clone())
                        .font(k.ty.ui_medium)
                        .color(k.c.danger.fg)
                        .grow(1.0),
                )
                .child(
                    Button::new("Dismiss")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(|s: &mut State| s.dismiss_write_error())
                        .build(k),
                ),
        );
    for (field, reason) in &error.fields {
        banner = banner.child(
            text(format!("{field}: {reason}"))
                .font(k.ty.caption())
                .color(k.c.danger.fg),
        );
    }
    banner
}

/// The add dialog. A post's commander comes from the same picker the editor uses, so the rangkap
/// line is visible before the post exists.
fn add_dialog(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &state.add else {
        return;
    };
    let pending = state.pending_write.is_some();
    let name = Field::new()
        .label("Name")
        .control(
            TextInput::new(&form.name)
                .label("Name")
                .width(Some(tokens::OPS_DIALOG_W - tokens::GAP * 4.0))
                .invalid(form.fields.contains_key("name"))
                .on_edit(|s: &mut State| &mut s.add.as_mut().expect("the add dialog").name)
                .build(k),
        )
        .build(k);
    let mut body = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(
            text(format!("Under: {}", form.parent_name))
                .font(k.ty.caption())
                .color(k.c.text_muted),
        )
        .child(shell(k, form.fields.get("name"), name));

    if form.kind == NodeFormKind::Post {
        let chosen = form
            .commander_name
            .clone()
            .unwrap_or_else(|| "No commander chosen".to_string());
        let choose = Button::new(if form.commander.is_some() {
            "Change commander…"
        } else {
            "Choose commander…"
        })
        .variant(ButtonVariant::Neutral)
        .on_press(|s: &mut State| {
            let Some(form) = &s.add else {
                return;
            };
            let parent = form.parent;
            let name = format!("New post under {}", form.parent_name);
            s.open_commander(CommanderTarget::NewPost { parent }, name);
        })
        .build(k);
        body = body.child(
            col()
                .w_full()
                .gap(tokens::OPS_LINE_GAP)
                .child(text("Commander").font(k.ty.small).color(k.c.text_muted))
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(tokens::CARD_GAP)
                        .child(
                            text(chosen)
                                .font(k.ty.ui)
                                .color(if form.commander.is_some() {
                                    k.c.text_base
                                } else {
                                    k.c.text_muted
                                })
                                .grow(1.0),
                        )
                        .child(choose),
                ),
        );
        body = body.child(shell(k, form.fields.get("id_commander"), spacer()));
        if let Some(error) = &form.error {
            body = body.child(
                text(error.clone())
                    .font(k.ty.caption())
                    .color(k.c.danger.fg),
            );
        }
    }

    let footer = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(spacer())
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.close_add())
                .build(k),
        )
        .child(
            Button::new("Add")
                .variant(ButtonVariant::Contrast)
                .disabled(pending)
                .on_press(|s: &mut State| s.submit_add())
                .build(k),
        );
    Dialog::new("add-node", form.kind.title())
        .open(true)
        .width(tokens::OPS_DIALOG_W)
        .fit()
        .on_close(|s: &mut State| s.close_add())
        .child(body)
        .footer(footer)
        .build(k, layer);
}

/// The edit dialog: name, icon and note, the three keys this ticket's PATCH owns.
fn edit_dialog(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(form) = &state.edit else {
        return;
    };
    let pending = state.pending_write.is_some();
    let width = tokens::OPS_DIALOG_W - tokens::GAP * 4.0;
    let name = Field::new()
        .label("Name")
        .control(
            TextInput::new(&form.name)
                .label("Name")
                .width(Some(width))
                .invalid(form.fields.contains_key("name"))
                .on_edit(|s: &mut State| &mut s.edit.as_mut().expect("the edit dialog").name)
                .build(k),
        )
        .build(k);
    let icon = Field::new()
        .label("Icon")
        .control(
            TextInput::new(&form.icon)
                .label("Icon")
                .width(Some(width))
                .invalid(form.fields.contains_key("icon"))
                .on_edit(|s: &mut State| &mut s.edit.as_mut().expect("the edit dialog").icon)
                .build(k),
        )
        .build(k);
    let note = Field::new()
        .label("Note")
        .control(
            TextInput::new(&form.note)
                .label("Note")
                .width(Some(width))
                .invalid(form.fields.contains_key("note"))
                .on_edit(|s: &mut State| &mut s.edit.as_mut().expect("the edit dialog").note)
                .build(k),
        )
        .build(k);
    let mut body = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(shell(k, form.fields.get("name"), name))
        .child(shell(k, form.fields.get("icon"), icon))
        .child(shell(k, form.fields.get("note"), note));
    if let Some(error) = &form.error {
        body = body.child(
            text(error.clone())
                .font(k.ty.caption())
                .color(k.c.danger.fg),
        );
    }
    let footer = row()
        .w_full()
        .items_center()
        .gap(tokens::CARD_GAP)
        .child(spacer())
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.close_edit())
                .build(k),
        )
        .child(
            Button::new("Save")
                .variant(ButtonVariant::Contrast)
                .disabled(pending)
                .on_press(|s: &mut State| s.submit_edit())
                .build(k),
        );
    Dialog::new("edit-node", "Edit node")
        .open(true)
        .width(tokens::OPS_DIALOG_W)
        .fit()
        .on_close(|s: &mut State| s.close_edit())
        .child(body)
        .footer(footer)
        .build(k, layer);
}

/// The state's badge. Execution is the only rung that is "live"; closure is quiet, not an error.
fn state_badge(state: &str) -> BadgeVariant {
    match state {
        "execution" => BadgeVariant::Accent,
        "closure" => BadgeVariant::Subtle,
        _ => BadgeVariant::Neutral,
    }
}
