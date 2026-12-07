//! **The operations screen** — the register today, the chain editor next.
//!
//! The screen composes elements; it does not filter (that is [`crate::register::visible`]), it does not
//! read the wire (that is [`crate::http`]), and it reads no clock. A scene fixes the rows, which is what
//! makes the capture the same picture on every machine.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use arcons_cc::tokens;
use rune::{Align, Cx, El, TextEdit, col, el, row, spacer, text};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, Card, DateTimeField, Field, Kit, PaletteSeed,
    Select, Table, TableColumn, TableState, TableStyle, TextInput, root,
};

use crate::brief::Brief;
use crate::http::CreateError;
use crate::register::{self, Loaded, RegisterRow, STATES};
use crate::scene::Scene;
use crate::wire::{HelperRow, Helpers, OperationDetail, OperationType, Viewpoint};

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

/// The new-operation form's widget state: the values, the two open selects, the sentences Minos sent
/// back, and the worker that is creating it.
pub struct Form {
    pub brief: Brief,
    pub type_open: bool,
    pub branch_open: bool,
    pub error: Option<String>,
    pub errors: BTreeMap<String, String>,
    pub saving: bool,
    inbox: Option<Receiver<Result<OperationDetail, CreateError>>>,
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
                Err(error) => Err(CreateError::from(error)),
            };
            let _ = tx.send(result);
        });
    }

    /// The worker's answer, if it has one. The caller applies it to the screen.
    fn answered(&mut self) -> Option<Result<OperationDetail, CreateError>> {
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
                Some(Err(CreateError::new("the create ended without an answer")))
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
    /// A capture is built from a fixture and must not start a network thread.
    pub booted: bool,
    inbox: Option<Receiver<Result<Loaded, String>>>,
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
            booted: false,
            inbox: None,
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

    /// Open the minimal detail for one operation.
    pub fn open_operation(&mut self, id: i64) {
        self.screen = Screen::Operation(id);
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

    /// Back to the register.
    pub fn back(&mut self) {
        self.screen = Screen::Register;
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

    /// Apply a create's answer. A success adds the row and opens it; a refusal stays on the brief.
    fn create_answered(&mut self) -> bool {
        let Some(result) = self.form.answered() else {
            return false;
        };
        match result {
            Ok(detail) => {
                let id = detail.id;
                self.all
                    .push(register::row_from_detail(detail, &self.helpers));
                self.refilter();
                self.form = Form::new(self.viewpoint.as_ref());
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
    let read = state.read_answered();
    let created = state.create_answered();
    read || created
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
                .gap(1.0)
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

/// The minimal detail ticket #348 can show: the identity and the counts, with the editor still to
/// come. Ticket 3 replaces this body, not the route.
fn detail(state: &State, id: i64) -> El {
    let Some(found) = state.all.iter().find(|row| row.summary.id == id) else {
        return register(state);
    };
    let k = &state.kit;
    let back = Button::new("‹ Register")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut State| s.back())
        .build(k);
    let header = row()
        .w_full()
        .items_center()
        .gap(tokens::OPS_GAP)
        .child(back)
        .child(
            col()
                .gap(tokens::CARD_GAP)
                .child(
                    text(found.summary.name.clone())
                        .font(tokens::DESK_HEADING)
                        .color(k.c.text_base),
                )
                .child(
                    text(found.summary.code_name.clone())
                        .font(tokens::LABEL)
                        .color(k.c.text_muted),
                ),
        )
        .child(spacer())
        .child(
            Badge::new(found.summary.state.clone())
                .variant(state_badge(&found.summary.state))
                .build(k),
        );

    let facts = col()
        .w_full()
        .gap(tokens::OPS_GAP)
        .child(fact(k, "Type", &found.branch))
        .child(fact(k, "Window", &found.window_label()))
        .child(fact(k, "Placed / rostered", &found.placed_label()));
    let note = text("The chain editor is not built yet.")
        .font(tokens::LABEL)
        .color(k.c.text_muted);

    el().w_full().h_full().fill(k.c.bg_base).child(
        col()
            .w_full()
            .h_full()
            .padding(tokens::OPS_PAD)
            .gap(tokens::OPS_GAP)
            .child(header)
            .child(facts)
            .child(note),
    )
}

/// One label/value pair on the detail page, with the value in the reading size.
fn fact(k: &Kit, label: &str, value: &str) -> El {
    row()
        .w_full()
        .items_center()
        .gap(tokens::OPS_GAP)
        .child(
            text(label.to_string())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .w(tokens::OPS_FACT_LABEL_W),
        )
        .child(text(value.to_string()).font(k.ty.body).color(k.c.text_base))
}

/// The state's badge. Execution is the only rung that is "live"; closure is quiet, not an error.
fn state_badge(state: &str) -> BadgeVariant {
    match state {
        "execution" => BadgeVariant::Accent,
        "closure" => BadgeVariant::Subtle,
        _ => BadgeVariant::Neutral,
    }
}
