//! The wall's palette and metrics — **the only file allowed to name a colour or a size.**
//!
//! Two reasons this is one file rather than literals at the call sites:
//!
//! - `docs/verification.md` rule 3: assert against tokens, not literals. A capture assertion that
//!   says `#22D3EE` outlives the palette and then lies quietly; `tokens::accent()` does not.
//! - A wall display is read from across a room, at night. Contrast and size are a decision made
//!   once, not per element.
//!
//! `tests/scaffold.rs` fails if a colour is constructed anywhere else in `src/`.

use rune::Color;
use rune::oklch;
use rune::oklcha;
use rune::tok::TextStyle;

// ---------------------------------------------------------------------------
// Metrics, in points.
// ---------------------------------------------------------------------------

/// The default window: 1280×720 is a capture the tests can reason about, and it fits a 1080p wall.
pub const WINDOW_SIZE: (f32, f32) = (1280.0, 720.0);

/// **The desk's window** (#276): the wireframe's right-hand panel, at the size the drawing names.
///
/// It lives here because this file is the only one allowed to name a size — including the desk's.
/// The desk reads the wall's tokens through `arcons-cc` rather than keeping a palette of its own
/// (ADR-0009, decision 5), so a second application cannot drift into a second look.
pub const DESK_WINDOW: (f32, f32) = (1440.0, 900.0);

/// **The desk's report panel** (#276): the width the wireframe gives one vessel's form.
///
/// The finished screen puts the vessel list and the map beside it (#277), so the form is a column and
/// not the window. Named here for the same reason as `DESK_WINDOW`: a size is named in this file.
pub const DESK_PANEL: f32 = 360.0;

/// **The desk's vessel rail** (#277): the standing picture's list, at the wireframe's width.
///
/// Beside the inspector and the chart, and named here for the same reason as the two above: a size is
/// named in this file, even when the window that uses it is the desk's.
pub const DESK_LIST: f32 = 320.0;

/// One vessel in the rail (#294): the name on its own line, then the hull, the age and its marks on the
/// second. The name gets the full width; the age and the marks get fixed slots, so a badge appearing does
/// not move the age. Tall enough for two lines with air around them.
pub const DESK_ROW_H: f32 = 56.0;

/// One card in the batch tray (#277): the ship, its hull, its regime and its remove control.
pub const DESK_CARD_W: f32 = 208.0;

/// One hull on the desk's chart (#277): small enough to be a position, large enough to be hit.
pub const DESK_MARK: f32 = 7.0;

/// The ring around the hull the inspector is for, and around a point the operator has placed.
pub const DESK_RING: f32 = 22.0;

/// A draft ring is dashed and a last-known ring is solid: two hollow circles of the same colour are not
/// enough to tell "where it was" from "what you are about to send".
pub const DESK_DRAFT_DASH: (f32, f32) = (4.0, 3.0);

/// The crosshair the keyboard moves when the chart is armed.
pub const DESK_CROSSHAIR: f32 = 12.0;
pub const DESK_CARD_H: f32 = 64.0;

/// The rail's minimum scrolling height. Zero on purpose, like the filter panel's: a scroll viewport inside
/// a flex column needs a named zero or it grows to its content and never scrolls.
pub const DESK_SCROLL_MIN_H: f32 = 0.0;

/// The batch cards row's minimum scrolling width. The same zero rule on the other axis: a horizontal
/// viewport inside a flex row must be allowed to be narrower than its cards, or it grows to them and
/// paints outside the tray (#294).
pub const DESK_SCROLL_MIN_W: f32 = 0.0;

// ---------------------------------------------------------------------------
// The desk's air (#294).
//
// The wall's `PAD` and `GAP` are 16 and 8, and every relationship on the desk used one of them. These
// name the relationships the desk actually has: the window edge, the stations, a section, a group, a
// label. They live here because this file is the only place that may name a size.
// ---------------------------------------------------------------------------

/// The window edge to the three stations. The stations are the rail, the chart and the report; the
/// batch tray hangs under the chart.
pub const DESK_WINDOW_PAD: f32 = 20.0;

/// One station to the next, and the title bar to the stations. Twice the wall's gap, because a station
/// and a section are not the same relationship.
pub const DESK_ZONE_GAP: f32 = 20.0;

/// One report section to the next. The largest interval inside a sheet; a seam sits in the middle of it.
pub const DESK_SECTION_GAP: f32 = 24.0;

/// A sheet's own inside edge: the report and the batch tray. The content of a sheet never touches its
/// border.
pub const DESK_PANEL_PAD: f32 = 16.0;

/// The calendar popover's width: the report's content width, so it opens inside the sheet and still
/// aligns with the segments it is anchored to. A 360 pt popover in a 328 pt content box is clamped left
/// and hangs over the chart (#294).
pub const DESK_CALENDAR_W: f32 = DESK_PANEL - DESK_PANEL_PAD * 2.0;

/// Related controls inside one section: the coordinates row and the measurements row, the cards row and
/// the tray's footer.
pub const DESK_GROUP_GAP: f32 = 12.0;

/// A label to the field or value it names. The tightest interval between two different things.
pub const DESK_LABEL_GAP: f32 = 6.0;

/// A one-line control's inside edge. Named so the fields and cards cannot each choose their own.
pub const DESK_CONTROL_PAD: f32 = 10.0;

/// A search or numeric field, and the note: tall enough for a 12 pt value to sit in air.
pub const DESK_FIELD_H: f32 = 36.0;

/// A quiet action's height: Refresh, Now. These are controls, not the screen's primary action.
pub const DESK_QUIET_H: f32 = 30.0;

/// Both commit controls and Send: the same height, so the report's action and the tray's action share a
/// baseline at the bottom of the window.
pub const DESK_ACTION_H: f32 = 40.0;

/// The vessel row's trailing slots. The age is always the same width and right-aligned; the mark slot is
/// wide enough for `bf` and a batch count together, so neither can move the other.
pub const DESK_AGE_W: f32 = 40.0;
pub const DESK_MARK_W: f32 = 44.0;

/// **The operations window** (#348): the register and the chain editor are one application, at the
/// desk's window size so a capture and a real screen agree.
pub const OPS_WINDOW: (f32, f32) = (1440.0, 900.0);

/// The operations surface's air. The register is a table with a header and a filter row; the editor
/// uses the same rhythm, so the screens read as one application.
pub const OPS_PAD: f32 = 24.0;
pub const OPS_GAP: f32 = 16.0;
/// One register row: two lines (the operation and its code), tall enough for both.
pub const OPS_ROW_H: f32 = 52.0;
/// The search field's width in the filter row; the two selects take the rest.
pub const OPS_SEARCH_W: f32 = 300.0;
/// One filter select in the register's filter row.
pub const OPS_FILTER_W: f32 = 200.0;
/// The new-operation page: the preview column, and one date-time field in the window row.
pub const OPS_PREVIEW_W: f32 = 340.0;
pub const OPS_DATETIME_W: f32 = 280.0;
/// The editor's side panes: the force tray and the read-only inspector. The chain takes the rest.
pub const OPS_FORCE_W: f32 = 280.0;
pub const OPS_INSPECTOR_W: f32 = 320.0;
/// A slot with no hull and no commander is dashed; the dash is a size, so it lives here.
pub const OPS_SLOT_DASH: (f32, f32) = (4.0, 3.0);
/// The root strip above the chain: the only target that lifts a node to the top level.
pub const OPS_ROOT_STRIP_H: f32 = 34.0;
/// A label over its value, and a heading over its subtitle.
pub const OPS_LINE_GAP: f32 = 2.0;
pub const OPS_TITLE_GAP: f32 = 1.0;
/// The selected card's ring, and the ring a valid/invalid drop target wears.
pub const OPS_SELECT_RING: f32 = 2.0;
/// The add and edit dialogs, the commander picker, and the force tray's per-row menu.
pub const OPS_DIALOG_W: f32 = 460.0;
pub const OPS_PICKER_W: f32 = 560.0;
pub const OPS_PICKER_LIST_H: f32 = 360.0;
/// The readiness panel and each of its two lists.
pub const OPS_READINESS_W: f32 = 560.0;
pub const OPS_READINESS_LIST_H: f32 = 170.0;

/// The fleet sheet: wide enough for a row's name, class and branch, and its scrolling list.
pub const OPS_FLEET_W: f32 = 900.0;
pub const OPS_FLEET_LIST_H: f32 = 304.0;
/// The capture shifts the movable picker right so the tree's lit line stays visible beside it.
pub const OPS_PICKER_OFFSET: [f32; 2] = [300.0, 0.0];
pub const OPS_MENU_W: f32 = 190.0;

/// Below this the picture stops being readable at wall distance, so the window refuses to shrink.
pub const MIN_WINDOW: (f32, f32) = (640.0, 360.0);

pub const PAD: f32 = 16.0;
pub const GAP: f32 = 8.0;
pub const HAIRLINE: f32 = 1.0;
/// **A client's cursor** (#167): the glyph a remote's point draws, in points.
///
/// Small on purpose: it is a pointer, not a marker. Big enough to see on a wall at three metres, small enough that
/// it never hides the hull it is over.
pub const CURSOR: f32 = 10.0;
pub const PANEL_RADIUS: f32 = 10.0;

/// A hull's symbol, in points. **Twenty-four, and measured** (`docs/research/nato-symbology.md`): the
/// frame takes the outside of the box and the icon's reach inside it is 0.578 of the box for the
/// unknown-affiliation quatrefoil, so at the old 12 pt marker the icon was 6.9 pt across with a 0.86 pt
/// stroke — a dot with a halo, which is worse than the plain glyph it replaced because it costs four
/// more vertices to say the same "something is here". It is also the touch target, so nothing moves.
pub const SYMBOL: f32 = 24.0;
/// The frame's stroke as a fraction of the symbol's box, floored by the shape's own minimum. A literal
/// is chunky at one size and invisible at another; `0.072 × 24 = 1.73 pt`.
pub const SYMBOL_STROKE: f32 = 0.072;
/// A marker's hit target: at least 24 pt, because a touch target is a decision about fingers.
pub const MARKER_TARGET: f32 = 24.0;
/// A tactical object's mark: the box its artwork is drawn in, and the size of the generic diamond a
/// missing picture falls back to (#110). The same 24 pt as a hull's symbol — a buoy is read from the
/// same distance across the room, and it is not a hit target.
pub const OBJECT_MARK: f32 = 24.0;
/// An installation's mark (#109): the box its artwork — or the generic facility shape — is drawn in.
/// The same 24 pt as a hull and an object, because a base is read from the same distance across the room.
pub const INSTALLATION_MARK: f32 = 24.0;
/// The card's edge. Stronger than a panel hairline: it has to hold its shape over light water.
pub const CARD_BORDER: f32 = 1.0;

/// The gap between a card's rows: tighter than a panel's, because a card is read in one glance.
pub const CARD_GAP: f32 = 4.0;

/// The little tick that shows a measured heading.
pub const HEADING_TICK: f32 = 3.0;

/// **The dot a relayed fix wears at the marker's top-right** (#288), in points. It qualifies the mark rather
/// than replacing it: the hull still has a live/stale/history glyph, and a person still entered the point.
pub const PROVENANCE_DOT: f32 = 6.0;

/// The smallest a pane may be dragged to, in points. Below this a pane is a sliver with a hull in it,
/// and a tiling engine that lets one pane eat another is one the operator cannot get back out of.
pub const MIN_PANE_PT: f32 = 160.0;
/// The width of the border between two panes: the grip a drag starts on, and the width `rune-kit`'s
/// own `SplitView` uses, so the wall moves like the rest of Rune's shell.
pub const PANE_GRIP: f32 = 6.0;
/// The share of a pane, from each edge, that reads as "drop against this edge" rather than "drop on
/// this pane". A third: the middle of a pane is a big enough target to swap, and the edges are wide
/// enough to hit with a hand on a wall (#70).
pub const PANE_EDGE_BAND: f32 = 0.3;
/// A pane's handle: the mark you grab to move a pane, and its size in points. Small enough not to
/// cover the water, large enough to find without aiming.
pub const PANE_HANDLE: (f32, f32) = (28.0, 4.0);
/// A pane's chrome buttons: the filter and maximise toggles in its top-right corner (#111). A square the
/// size of a touch target — the same 24 pt rule as a marker (`MARKER_TARGET`) — because a control found
/// by aiming is a control an operator on a wall does not use.
pub const PANE_BUTTON: f32 = 24.0;
/// The filter panel (#112): a **set** of sizes, because the panel is a projection of a vocabulary the
/// backend owns and the vocabulary's length is not ours to decide. A width, one row's height, the head
/// above the first row, and the height past which the panel scrolls instead of growing over the water.
pub const FILTER_WIDTH: f32 = 216.0;
pub const FILTER_ROW: f32 = 26.0;
/// Everything in the panel that is not a row: the padding above and below, the title's line at
/// `TITLE`, and the gap between the title and the rows. Derived from the tokens it is made of, so a
/// padding change cannot silently start clipping the last layer row behind the scroll.
pub const FILTER_HEAD: f32 = PAD * 2.0 + 20.0 + GAP;
/// The most of the picture the panel may cover. Past this it scrolls inside itself, because a panel
/// that grew past the pane would hide the water it is filtering.
pub const FILTER_MAX_H: f32 = 320.0;
/// The indent of a category row under its domain: the vocabulary is flat on the wire and grouped here.
pub const FILTER_INDENT: f32 = 16.0;
/// The **minimum** height of the panel's scrolling part. It is zero on purpose: a scroll viewport inside
/// a flex column needs `min_h(0)` or it grows to its content and never scrolls. A named zero, because a
/// size belongs in this file (`tests/scaffold.rs`) even when the size is "no floor".
pub const FILTER_SCROLL_MIN_H: f32 = 0.0;

/// The filter panel's box for `rows` rows: its one width, and a height that stops at `FILTER_MAX_H`.
pub fn filter_size(rows: usize) -> (f32, f32) {
    (
        FILTER_WIDTH,
        (FILTER_HEAD + FILTER_ROW * rows as f32).min(FILTER_MAX_H),
    )
}
/// A pane menu's own size, in points. A context menu is a **surface with a known box** on this wall, not
/// an intrinsic one: the drag of a menu's corner is not a gesture the operator has, and a known box is
/// what lets the menu be clamped inside the pane it was asked on without measuring the text first (#77).
/// A pane's name: the plate's height, and the width after which the name is cut short — a cap, not a size,
/// so a long name never runs across the pane it names (#83).
pub const NAME_H: f32 = 22.0;
pub const NAME_MAX_W: f32 = 220.0;
/// How many characters a name may show. Past this it is truncated with an ellipsis that is drawn, rather
/// than clipped by the plate at whatever glyph happens to fit.
pub const NAME_MAX_CHARS: usize = 28;

/// The pane menu's width, and the height of **one row**. The surface is as tall as it has items (#81):
/// a menu `size()`d to one row clips the second one, which is the kind of wrong no golden notices until
/// someone opens it on a wall.
pub const MENU_WIDTH: f32 = 216.0;
/// The rename sheet's box. **The pairing panel has its own** (#270), because it also holds a square: a QR
/// squeezed into a sheet sized for a sentence is a picture nobody can scan.
pub const SHEET_SIZE: (f32, f32) = (360.0, 132.0);
/// **The pairing panel's box** (#270): the digits and the words beside the QR square.
pub const PAIRING_SIZE: (f32, f32) = (460.0, 240.0);
/// The width the digits and the hint get beside the QR. Fixed, so the square lands on a whole point and no
/// module edge is antialiased — a scanner reads edges, not pixels.
pub const PAIR_TEXT_W: f32 = 240.0;
/// **The pairing QR** (#270): the square it is given in the panel, and its quiet zone in modules.
///
/// Four modules of quiet zone is what the standard requires and what a phone's decoder expects, and the zone is
/// **inside** this square: the light block is drawn as wide as the modules plus their margin, so the margin
/// is light and not the panel's dark behind it.
pub const QR_SIDE: f32 = 180.0;
pub const QR_QUIET: usize = 4;
/// **The settings sheet's own box** (#82, #240): its width, and the height one of its rows takes.
pub const SETTINGS_W: f32 = 360.0;
pub const SETTINGS_ROW: f32 = 28.0;
/// What sits above the settings sheet's rows — the padding, the title, the hint and the first gap.
pub const SETTINGS_HEAD: f32 = 76.0;
/// The size of a settings sheet with `rows` rows, the only place its height is computed — `menu_size`'s rule, and
/// for its reason: a sheet `size()`d for one setting clips the second, which is the bug a menu sized for one row
/// had (#81). #240's pairing row and one row per phone are what made it a rule here.
pub fn settings_size(rows: usize) -> (f32, f32) {
    (
        SETTINGS_W,
        SETTINGS_HEAD + (SETTINGS_ROW + GAP) * rows.max(1) as f32,
    )
}
pub const MENU_ROW: f32 = 36.0;
/// The size of a menu with `rows` items, the only place a menu's height is computed.
pub fn menu_size(rows: usize) -> (f32, f32) {
    (MENU_WIDTH, MENU_ROW * (rows.max(1) as f32))
}
/// How much a lifted pane fades while it is being dragged: enough to read as "in the air", not so
/// much that the hulls inside it cannot be seen.
pub const PANE_LIFTED: f32 = 0.55;

/// A tree pane's node (#116): the plate a post is drawn on. Wide enough for a box's name and the post
/// that runs it at `LABEL`. Its **height is computed per post** — a plate is as tall as what it says,
/// which is what keeps a two-line post from wearing a four-line plate's empty space.
pub const TREE_NODE_W: f32 = 184.0;
/// One line of a post's plate. `LABEL` at 12 pt draws 20 pt tall, measured from the capture; a layout
/// that guessed 15 made every connector meet a plate in the wrong place.
pub const TREE_LINE: f32 = 20.0;
/// The space between two levels of the tree — where a connector's elbow runs — and between two
/// sibling subtrees. The row gap is also the elbow's own room: a connector that turned at the child's
/// edge would be a bracket, not a line.
pub const TREE_ROW_GAP: f32 = 24.0;
pub const TREE_COL_GAP: f32 = 16.0;
/// The waterfall's chevron (#140): the glyph on a row that opens a second surface, at a menu row's edge.
pub const MENU_CHEVRON: f32 = 12.0;

/// **The workspace chips** (#138): the capsule's height, its horizontal padding, the gap between chips,
/// the glyph inside one, and the gap between the glyph and the number. A chip is a control read from
/// across a room, so it is a touch target's height, not a label's.
pub const CHIP_H: f32 = 16.0;
pub const CHIP_PAD: f32 = 6.0;
pub const CHIP_GAP: f32 = 6.0;
pub const CHIP_ICON: f32 = 10.0;
/// The empty workspace's message, and the room above it: "No panes yet." is centred where the picture
/// would be, with the panel's own padding around it.
pub const EMPTY_GAP: f32 = 8.0;

/// **The newsroom pane's metrics** (#136): the tab strip, one story's row, the footer, and the room the
/// pane's chrome takes at the top. A tab is a control found by a hand, so it is the same 24 pt floor as a
/// pane's buttons; a row is three lines at `LABEL`, measured from a capture rather than guessed.
pub const NEWS_TOP: f32 = 36.0;
pub const NEWS_PAD: f32 = 12.0;
pub const NEWS_TAB_H: f32 = 24.0;
pub const NEWS_ROW_H: f32 = 58.0;
pub const NEWS_ROW_GAP: f32 = 6.0;
pub const NEWS_FOOTER_H: f32 = 24.0;
/// The height floor of the list's scroll viewport. Zero on purpose, for the reason
/// [`FILTER_SCROLL_MIN_H`] gives: a scroll viewport in a flex column grows to its content without it.
pub const NEWS_SCROLL_MIN_H: f32 = 0.0;
/// One article in a story's detail (#137): three lines — the domain and its time, the title, the
/// facts — and the space between articles.
pub const NEWS_ARTICLE_H: f32 = 76.0;
pub const NEWS_ARTICLE_GAP: f32 = 12.0;
/// One line of the detail's prose (the provenance and the place). `LABEL` draws 20 pt tall and a row
/// with a hair of leading reads better than one that touches its neighbours; the URL is left to wrap.
pub const NEWS_LINE_H: f32 = 22.0;

/// How many characters of a headline a row shows. A pane name is 28 because a name is short by
/// construction; a headline is not, and a row is one line.
pub const NEWS_TITLE_MAX_CHARS: usize = 96;

/// The tree's own margin inside its pane, and the room the pane's chrome takes at the top: the tree
/// starts below the title plate and the two corner buttons rather than under them.
pub const TREE_PAD: f32 = 12.0;
pub const TREE_TOP: f32 = 40.0;
/// A connector's stroke, and the size of the icon a post or its level carries.
pub const TREE_LINK_W: f32 = 1.5;
pub const TREE_ICON: f32 = 14.0;

/// **The tree pane's zoom limits** (#127). They are not the map's: a map's zoom is a ground resolution
/// and a tree's is a text size, so the numbers come from the label instead of from metres per pixel.
///
/// The hand may zoom out to `TREE_ZOOM_MIN`; the automatic fit on open may go as low as this too, because
/// the operator's complaint is a narrow pane that *cuts* the forest. At the recorded structure's 784 pt
/// forest in a 320 pt pane the fit is ≈0.38, where a 12 pt label draws at ≈4.6 pt — small, and exactly why
/// the pane is a canvas: the shape is the overview and a hand zooms in for the names.
pub const TREE_ZOOM_MIN: f32 = 0.35;
pub const TREE_ZOOM_MAX: f32 = 3.0;
/// Below this zoom the secondary lines (`position_title`, the holder, the level) are dropped and only
/// names draw: at an overview scale, four lines a post is a grey block, and the shape is what is read.
pub const TREE_SECONDARY_MIN: f32 = 0.6;

// ---------------------------------------------------------------------------
// Type.
// ---------------------------------------------------------------------------

/// The wordmark: letterspaced, uppercase, quiet.
pub const WORDMARK: TextStyle = TextStyle::new(13.0, 600.0);
/// The one heading the placeholder panel has.
pub const TITLE: TextStyle = TextStyle::new(15.0, 600.0);
/// The desk's report name (#294): a step above the list's names, so the vessel being acted on leads.
pub const DESK_HEADING: TextStyle = TextStyle::new(18.0, 600.0);
/// The desk's one value that is a verdict about time: the age in the last known block.
pub const DESK_VALUE: TextStyle = TextStyle::new(14.0, 500.0);
/// The label on the desk's two commit controls, which are taller than the text controls.
pub const DESK_ACTION: TextStyle = TextStyle::new(13.0, 600.0);
/// The regime banner's sentence: one step above the labels, one below the report's name. It wraps when
/// the sentence is long (`clock not checked — …`), rather than clipping inside the sheet.
pub const DESK_BANNER: TextStyle = TextStyle::new(13.0, 600.0);
/// Everything that is not a heading or a wordmark.
pub const LABEL: TextStyle = TextStyle::new(12.0, 400.0);

// ---------------------------------------------------------------------------
// Colour. OKLCH, like Rune's own tokens: perceptually even, and the wall is a dark room.
// ---------------------------------------------------------------------------

/// The window background: near-black, one step of blue so it reads as a console, not as an absence.
pub fn bg() -> Color {
    oklch(0.145, 0.012, 250.0)
}

/// A panel sitting on the background.
pub fn panel() -> Color {
    oklch(0.19, 0.014, 250.0)
}

/// A hairline: white at low alpha, which is what a border on dark actually is.
/// The card's border: brighter than a hairline, still not a line you read rather than the content.
pub fn card_edge() -> Color {
    oklcha(0.5, 0.02, 250.0, 0.42)
}

pub fn hairline() -> Color {
    oklcha(1.0, 0.0, 0.0, 0.06)
}

/// Primary text.
pub fn ink() -> Color {
    oklch(0.94, 0.004, 250.0)
}

/// **A client's cursor** (#167): white, brighter than any text, because a pointer is not content.
///
/// Its own token for two reasons: it is a colour, so it lives here and nowhere else; and a capture can ask
/// "is this colour in the picture?" as the question a person answers by looking — `ink()` and `focus_edge` are
/// both drawn by other things inside the panel, and a pointer nobody can pick out is a pointer nobody can see.
pub fn cursor_ink() -> Color {
    oklch(1.0, 0.0, 0.0)
}

/// Secondary text: labels, units, hints.
pub fn ink_dim() -> Color {
    oklch(0.66, 0.008, 250.0)
}

/// **The ink of a predicted position** (#335): a neutral gray, so a ghost never wears the accent
/// that means *this is happening now*. Opaque on purpose, for the reason [`focus_edge`] gives — the
/// ghost's transparency is the element's [`GHOST_OPACITY`], not a translucent token an assertion
/// would have to blend by hand.
pub fn ghost_ink() -> Color {
    oklch(0.68, 0.0, 250.0)
}

/// **How much of a prediction ghost is drawn** (#335): enough to read as a hull where it will be,
/// faint enough that the measured mark beside it stays the thing the eye lands on.
pub const GHOST_OPACITY: f32 = 0.5;

/// A prediction whose mark lands within this many points of its fix is not drawn (#335).
///
/// A fresh fix's ghost is a sub-pixel overlap with the measured mark: paying for a second symbol
/// there buys nothing the eye can see, and at four panes × 200 hulls it is the difference between
/// inside and outside the frame budget (`INV-12`). The threshold is the glyph's own precision, not
/// a new prediction horizon — a hull that has actually moved draws its ghost normally.
pub const GHOST_MIN_PX: f32 = 2.0;

/// The one accent: the wordmark today, and the "live" glyph (#6) once there is one. Never
/// decoration — if it is on screen it means "this is happening now".
pub fn accent() -> Color {
    oklch(0.78, 0.11, 220.0)
}

/// **The desk's map scrim** (#294 review): the basemap is a bright daylight page inside a night
/// console. It stays legible, but it is the one surface that must recede, so the hulls and the report
/// keep their contrast. Drawn between the water and the markers, never over either.
pub fn map_scrim() -> Color {
    bg().alpha(0.35)
}

/// The handle's ink: a neutral, a shade below the focus edge so the mark reads as something to grab
/// rather than as a border.
pub fn handle_ink() -> Color {
    oklch(0.46, 0.008, 250.0)
}

/// The gap a dragged pane will land in: the panel's own colour, one step up, so an empty slot reads as
/// a slot and not as a hole in the wall (#70).
pub fn gap_fill() -> Color {
    oklch(0.235, 0.02, 220.0)
}

/// No paint at all. A token, so that "this surface has no fill of its own" is a decision recorded beside
/// the colour it would otherwise have had — and so `tests/scaffold.rs` can keep its promise that nothing
/// outside this file names a colour.
pub fn clear() -> Color {
    Color::TRANSPARENT
}

/// What is behind a modal sheet: the wall, dimmed but still visible, because the operator is choosing a
/// preference *about* the picture and hiding it would hide what they are choosing for (#82).
pub fn scrim() -> Color {
    oklcha(0.05, 0.0, 250.0, 0.72)
}

/// **The pairing QR's paper and ink** (#270). Light modules on a dark wall would read as a hole in the panel;
/// the standard's own polarity — **dark modules on a light block** — is also what every scanner expects, and a
/// white square on a dark wall is a target the eye (and a camera) finds instantly for the two minutes it is up.
pub fn qr_paper() -> Color {
    oklch(0.97, 0.002, 250.0)
}

pub fn qr_ink() -> Color {
    oklch(0.16, 0.006, 250.0)
}

/// A pane's name plate (#83): the panel's colour lifted a step, so a label reads as chrome sitting on the
/// picture rather than as something the map drew. Neutral, like the handle and the focus ring — the accent
/// means "this is happening now" and a name is not news.
pub fn name_plate() -> Color {
    oklch(0.24, 0.018, 250.0)
}

/// The focused pane's edge: a **neutral** line, not the accent (#68).
///
/// The accent means one thing on this wall — *this is happening now* — and a hull drawn in it must not
/// compete with a border for the eye. So the focused pane is marked the way a frame is marked in the
/// rest of the interface: a brighter hairline, no hue.
///
/// **Opaque on purpose.** A translucent ring renders as a blend over whatever is behind it, so an
/// assertion written against the token would compare a colour that is never on screen; this one is
/// exactly the pixels the wall draws.
pub fn focus_edge() -> Color {
    oklch(0.72, 0.008, 250.0)
}

/// **A facility's ink** (#109): a warm neutral, so a base reads as furniture on the water and never as
/// the accent that means "this is happening now". **Opaque on purpose**, for the reason [`focus_edge`]
/// records: an assertion written against a translucent token would compare a blend the wall never draws.
pub fn facility_ink() -> Color {
    oklch(0.74, 0.055, 82.0)
}

/// The connectors between posts in a chain of command (#116): a neutral line, a step above the
/// hairline so a run of them reads as a structure rather than as a border.
///
/// **Opaque on purpose**, for the reason [`focus_edge`] records: a translucent stroke is a blend, and
/// an assertion written against this token would then compare a colour the wall never draws.
pub fn tree_link() -> Color {
    oklch(0.5, 0.01, 250.0)
}
