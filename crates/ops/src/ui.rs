//! **The operations screen** — the register today, the chain editor next.
//!
//! The screen composes elements; it does not filter (that is [`crate::register::visible`]), it does not
//! read the wire (that is [`crate::http`]), and it reads no clock. A scene fixes the rows, which is what
//! makes the capture the same picture on every machine.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use arcons_cc::tokens;
use rune::{Align, Cx, El, TextEdit, col, el, row, spacer, text};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, Kit, PaletteSeed, Select, Table, TableColumn,
    TableState, TableStyle, TextInput, root,
};

use crate::register::{self, RegisterRow, STATES};
use crate::scene::Scene;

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
    /// `Some(id)` is the minimal operation detail; ticket 3 replaces it with the editor.
    pub screen: Option<i64>,
    /// A capture is built from a fixture and must not start a network thread.
    pub booted: bool,
    inbox: Option<Receiver<Result<Vec<RegisterRow>, String>>>,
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
            screen: None,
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
        self.screen = Some(id);
    }

    /// Back to the register.
    pub fn back(&mut self) {
        self.screen = None;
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
            Ok(Ok(rows)) => {
                self.all = rows;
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
    state.read_answered()
}

/// One screen or the other.
pub fn view(state: &State, _cx: &mut Cx<State>) -> El {
    match state.screen {
        Some(id) => detail(state, id),
        None => register(state),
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
                .disabled(true)
                .help("Arrives with the brief ticket")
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
