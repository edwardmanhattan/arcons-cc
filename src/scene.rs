//! The named states a capture renders: a fixture feed, no network, no wall clock.
//!
//! A scene is `&'static [(&'static str, fn(&mut State))]` in `AppSpec` — Rune's own vocabulary — so
//! `--scene picture --snap out/picture.png` works with nothing from us beyond the state it builds.
//! Rune starts a scene at a logical time of zero and feeds `poll` a **virtual** clock, which is why a
//! capture is byte-identical between runs: no `Instant::now()` decides what the picture says.
//!
//! The fixture is **wire-shaped** (`fixtures/scenes/feed.json`, the `GET /live-feed/positions`
//! envelope) so a scene loads through the same `FeedPosition` the REST client parses. A fixture
//! written from our own structs would prove we agree with ourselves.
//!
//! What a scene deliberately does **not** show: the map. MapLibre draws on its own surface, and a
//! headless snap renders Rune's tree only. The map's own witness is `--probe-map` (#5); the scenes
//! here verify markers, cards and the header, which is what a reader of a screenshot actually judges.

use std::path::PathBuf;

use crate::data::types::{
    Envelope, FeedPosition, Installation, InstallationType, NewsQuery, NewsStoryDetail, Pages,
    StoryPage, TacticalObjectFacets, TacticalObjectManifest, TacticalObjectPlacement,
    TniCommandPost, UnitOrganisationDetail,
};
use crate::map::geometry::Camera;
use crate::ui::State;

/// The camera every marker scene uses, and the one the assertions project against. Fixed here so a
/// capture and the test that checks its pixels cannot disagree about where a marker should be.
pub const CAMERA: Camera = Camera {
    center: (-6.145, 106.895),
    zoom: 12.0,
};

/// The hull the `card-open` scene selects.
pub const CARD_UNIT: i64 = 3;
/// A hull with a fresh fix: the one the pixel assertion looks for.
pub const LIVE_UNIT: i64 = 12;
/// A hull whose fix is older than `stale_after`: the dim marker.
pub const STALE_UNIT: i64 = 11;

/// Where the fixture lives. `env!("CARGO_MANIFEST_DIR")`, like the map seed: a scene is a repository
/// artefact, not something a deployment ships.
pub fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/scenes/feed.json")
}

/// Parse the fixture into the same type the REST client produces.
pub fn fixture() -> Result<Vec<FeedPosition>, String> {
    let path = fixture_path();
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<FeedPosition>> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the positions envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// Where the manual fix's scene feed lives (#288): `feed.json` with unit 3's fix relayed by a person.
pub fn manual_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/scenes/feed-manual.json")
}

/// Parse the manual fixture into the same type the REST client produces.
pub fn manual_fixture() -> Result<Vec<FeedPosition>, String> {
    let path = manual_fixture_path();
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<FeedPosition>> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the positions envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// The picture a marker scene shows, or an empty picture when the fixture cannot be read.
///
/// A scene that cannot read its fixture renders an empty wall rather than panicking: the capture then
/// differs from its golden, which is the failure a human sees, and the message names the file.
fn load(state: &mut State) {
    match fixture() {
        Ok(entries) => state.load_fixture(&entries),
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
    state.set_camera(CAMERA);
}

fn empty(_state: &mut State) {}

fn picture(state: &mut State) {
    load(state);
}

fn stale(state: &mut State) {
    load(state);
    // Centred on the stale hull, so the dim marker is the thing the picture is about.
    if let Some(view) = state
        .picture
        .units()
        .iter()
        .find(|unit| unit.unit.id_unit == STALE_UNIT)
        && let Some(drawn) = view.drawn(state.now())
    {
        state.set_camera(Camera::new((drawn.lat, drawn.lon), CAMERA.zoom));
    }
}

fn card_open(state: &mut State) {
    load(state);
    let focused = state.focused();
    state.select_in(focused, CARD_UNIT);
}

/// **A fix a person entered** (#288): the `card-open` wall, on a hull whose fix carries `manual`,
/// `reported_by` and `reported_for`. The marker wears the provenance dot and the card names the two.
fn manual(state: &mut State) {
    match manual_fixture() {
        Ok(entries) => state.load_fixture(&entries),
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
    state.set_camera(CAMERA);
    let focused = state.focused();
    state.select_in(focused, CARD_UNIT);
}

/// **The relayed marker without its card** (#288): the card covers the marker it belongs to, so this scene is
/// where the provenance dot itself is visible. The card's words are the `manual` scene's.
fn manual_marker(state: &mut State) {
    match manual_fixture() {
        Ok(entries) => state.load_fixture(&entries),
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
    // Close on the relayed hull: the ring is six points, and the card's words are the `manual` scene.
    if let Some(view) = state
        .picture
        .units()
        .iter()
        .find(|unit| unit.unit.id_unit == CARD_UNIT)
        && let Some(drawn) = view.drawn(state.now())
    {
        state.set_camera(Camera::new((drawn.lat, drawn.lon), 14.0));
    } else {
        state.set_camera(CAMERA);
    }
}

/// The `panes-cards` scene (#99): **two panes, and a card in one of them**.
///
/// The capture the operator asked for: press a hull in this pane and the neighbour must not follow. The
/// selection belongs to the pane, so the second pane draws no card at all — and `verify` counts the card
/// titles in the picture: one long run of name-sized ink, inside the pane that was pressed.
fn panes_cards(state: &mut State) {
    panes(state);
    let rects = state.pane_rects();
    let Some((first, _)) = rects.first().copied() else {
        return;
    };
    // **The same hull in every frame**: the others are pulled back to a wide zoom, so the hull the card is
    // about is drawn in all three panes. Without that, a wall-wide selection would draw no second card
    // simply because the hull was off-screen — and the capture would pass while the bug was there.
    for (id, _) in rects.iter().skip(1) {
        state.set_camera_of(*id, Camera::new(CAMERA.center, PANES_WIDE));
    }
    state.select_in(first, CARD_UNIT);
}

/// The zoom the unpressed panes of `panes-cards` hold: wide enough that the card's hull is in every frame,
/// which is what makes "no second card" a claim about the selection rather than about the camera.
pub const PANES_WIDE: f64 = 8.0;

/// The hull whose picture the `photo` scene draws: it has a fix in the fixture.
pub const PHOTO_UNIT: i64 = CARD_UNIT;

/// The picture fixture: a hull silhouette, drawn from above. Its **content** is not the point — that it
/// is a real decoded image reaching the marker is, and a scene may read a file in this repository while
/// it may never open a socket (`INV-11`).
pub const PHOTO_FIXTURE: &[u8] = include_bytes!("../fixtures/scenes/hull.png");

/// The `photo` scene: close enough that a hull is its picture, with the dimensions and the bytes a real
/// wall would have read. No network is touched: this is the same **route** the live wall takes — the bytes
/// arrive as a `Reply::Image` and go through `ui::apply_reply`, which is what offers them to the cache and
/// schedules the frame that draws them (`#54`). A capture of this scene therefore covers bytes → cache →
/// marker, not just the drawing half.
fn photo(state: &mut State) {
    load(state);
    if let Some(pane) = state.focused_pane_mut() {
        pane.view.range = crate::units::mark::Range::Picture;
    }
    state.sizes.insert(
        PHOTO_UNIT,
        crate::units::mark::Size {
            length_m: 120.0,
            beam_m: 16.0,
        },
    );
    // **The reply path, then decoded before the first frame.** The reply is the live wall's own door
    // (`apply_reply` → `offer_picture`), so a regression in *that* — the bug #51 was — breaks a golden
    // instead of a screenshot nobody takes. The wait is what makes it a capture: `INV-11` promises two
    // runs identical, and a frame that raced the decoder would be a symbol on some runs and a ship on
    // others (#35). Bounded, because a scene that hangs is worse than one that draws the symbol.
    crate::ui::apply_reply(
        state,
        &crate::data::Reply::Image(PHOTO_UNIT, Ok(PHOTO_FIXTURE.to_vec())),
    );
    wait_for_picture(state);
    // Centred on the hull, at the zoom where a 120 m ship is a 25 pt picture.
    if let Some(view) = state
        .picture
        .units()
        .iter()
        .find(|unit| unit.unit.id_unit == PHOTO_UNIT)
        && let Some(drawn) = view.drawn(state.now())
    {
        state.set_camera(Camera::new(
            (drawn.lat, drawn.lon),
            crate::units::mark::PHOTO_ZOOM,
        ));
    }
}

/// Wait, **bounded**, for the scene's decoded picture: a capture that raced the decoder would draw a
/// symbol on some runs and a ship on others, and `INV-11` promises two runs identical (#35). A picture
/// that cannot decode draws the symbol rather than hanging the capture.
fn wait_for_picture(state: &mut State) {
    wait_for_picture_id(state, PHOTO_UNIT);
}

/// The bounded wait for one hull's decoded picture, so a scene with a different photographed hull
/// (#335) waits for the same route rather than for a hard-coded id.
fn wait_for_picture_id(state: &mut State, id_unit: i64) {
    for _ in 0..400 {
        if state
            .pictures
            .get(&id_unit)
            .is_some_and(|image| image.is_ready())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The hull whose prediction the `ghost` scene shows (#335): its recorded fix is old enough that the
/// prediction is capped at the deployment's `stale_after`, so the ghost's displacement is the same
/// at logical 0 and at the capture's logical 2 — a wave of fixture ages cannot move the golden.
pub const GHOST_UNIT: i64 = STALE_UNIT;
/// The chart pane's zoom in `ghost`: a symbol range, where the ghost's quatrefoil is legible.
pub const GHOST_CHART_ZOOM: f64 = 12.0;

/// **A predicted position beside its fix** (#335): two panes on the same hull at two zooms, one a
/// symbol and one the hull's own picture, with the prediction derived from the recorded wire fix.
/// The picture arrives through `Reply::Image` and is decoded before the first frame, as `photo`'s is,
/// so the capture covers wire bytes → cache → ghost mark rather than a drawing written by hand.
fn ghost(state: &mut State) {
    load(state);
    let Some(drawn) = state
        .picture
        .units()
        .iter()
        .find(|unit| unit.unit.id_unit == GHOST_UNIT)
        .and_then(|unit| unit.drawn(state.now()))
    else {
        return;
    };
    let centre = (drawn.lat, drawn.lon);
    state.sizes.insert(
        GHOST_UNIT,
        crate::units::mark::Size {
            length_m: 120.0,
            beam_m: 16.0,
        },
    );
    crate::ui::apply_reply(
        state,
        &crate::data::Reply::Image(GHOST_UNIT, Ok(PHOTO_FIXTURE.to_vec())),
    );
    wait_for_picture_id(state, GHOST_UNIT);
    let first = state.focused();
    state.set_camera(Camera::new(centre, GHOST_CHART_ZOOM));
    let Some(second) = state.split_pane(first, Camera::new(centre, crate::units::mark::PHOTO_ZOOM))
    else {
        return;
    };
    state.focus_pane(first);
    // `state_for` is asked by `verify` without a layout pass, so the latches are set here as well
    // as being re-derived by `poll` when the capture renders (#115).
    for pane in state.panes_mut() {
        pane.view.range = crate::units::mark::Range::Symbol;
    }
    if let Some(pane) = state.pane_mut(second) {
        pane.view.range = crate::units::mark::Range::Picture;
    }
}

/// The chart zoom pane B of `panes-range` holds: below `PHOTO_EXIT`, so the same hull that is a picture
/// in pane A is a symbol here.
pub const PANES_RANGE_CHART: f64 = 13.0;

/// The `panes-range` scene (#115): **two panes at two zooms, looking at the same hull**.
///
/// Pane A is focused and centred on a hull at `PHOTO_ZOOM`, where a ship is its photograph; pane B is the
/// same hull at a chart zoom, where it is a symbol. Both panes can draw the picture — the decoded bytes and
/// the dimensions are the wall's, one cache for several views — so the capture is a claim about the
/// **latch**, not about the cache: a wall-wide range draws one representation in both panes, and
/// `scripts/assert.sh out/panes-range.png` requires the picture in A and the symbol in B in one capture.
fn panes_range(state: &mut State) {
    load(state);
    let Some(drawn) = state
        .picture
        .units()
        .iter()
        .find(|unit| unit.unit.id_unit == PHOTO_UNIT)
        .and_then(|unit| unit.drawn(state.now()))
    else {
        return;
    };
    let centre = (drawn.lat, drawn.lon);
    let first = state.focused();
    state.set_camera(Camera::new(centre, crate::units::mark::PHOTO_ZOOM));
    if state
        .split_pane(first, Camera::new(centre, PANES_RANGE_CHART))
        .is_none()
    {
        return;
    }
    state.focus_pane(first);
    state.sizes.insert(
        PHOTO_UNIT,
        crate::units::mark::Size {
            length_m: 120.0,
            beam_m: 16.0,
        },
    );
    // The same route `photo` takes, for the reason it takes it: bytes → cache → marker, decoded before
    // the first frame.
    crate::ui::apply_reply(
        state,
        &crate::data::Reply::Image(PHOTO_UNIT, Ok(PHOTO_FIXTURE.to_vec())),
    );
    wait_for_picture(state);
    // **The latch is the pane's** (#115), and the scene says which pane holds which. `poll` re-latches
    // both from their own frames; `verify` builds this state without a layout pass, so the ranges are
    // also set here, the way `photo` sets the single pane's.
    for pane in state.panes_mut() {
        pane.view.range = crate::units::mark::Range::Symbol;
    }
    if let Some(pane) = state.pane_mut(first) {
        pane.view.range = crate::units::mark::Range::Picture;
    }
}

/// The buoy, the cone and the unlabelled light the `objects` scene draws, by placement id — the three
/// rows of `fixtures/scenes/objects.json`, which is derived from the recorded operational map.
pub const OBJECTS_BUOY: i64 = 2;
pub const OBJECTS_CONE: i64 = 3;
pub const OBJECTS_UNLABELLED: i64 = 1;

/// The water both panes of `objects` look at: the middle of the three recorded marks.
pub const OBJECTS_CENTRE: (f64, f64) = (-5.9835, 106.6636);

/// **Two zooms on the same water** (near, far). A placement drawn against the wall's camera instead of
/// its pane's lands tens of pixels away in the far pane, which is what makes the capture a proof of
/// `INV-04` on this layer rather than a picture of three dots.
pub const OBJECTS_ZOOMS: (f64, f64) = (10.6, 9.5);

/// The stand-in artwork's ink, so an assertion can find the **decoded bytes** at a placement's point
/// rather than any ink. The three PNGs are repository fixtures, like `hull.png`: the recorded
/// `asset_url` is presigned and a scene may not open a socket (`INV-11`).
pub const OBJECT_BUOY_INK: [u8; 3] = [58, 208, 122];
pub const OBJECT_CONE_INK: [u8; 3] = [224, 85, 58];
pub const OBJECT_LIGHT_INK: [u8; 3] = [245, 200, 66];

pub const OBJECT_BUOY_PNG: &[u8] = include_bytes!("../fixtures/scenes/buoy.png");
pub const OBJECT_CONE_PNG: &[u8] = include_bytes!("../fixtures/scenes/cone.png");
pub const OBJECT_LIGHT_PNG: &[u8] = include_bytes!("../fixtures/scenes/light.png");

/// `fixtures/scenes/objects.json` — the operational placements, wire-shaped. Derived from
/// `rest/tactical-object-placements.json` by filling in two labels and a bearing (the recording wrote
/// `""` and `0`); the envelope and every other key are the recorded ones.
pub fn objects_fixture() -> Result<Vec<TacticalObjectPlacement>, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/scenes/objects.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<TacticalObjectPlacement>> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the placements envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// The recorded manifest, read straight from `fixtures/rest/`: the cache a wall would have.
fn manifest_fixture() -> Result<TacticalObjectManifest, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/rest/tactical-objects-manifest.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<TacticalObjectManifest> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the manifest envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// The `objects` scene (#110): **a buoy, a cone and one unlabelled placement**, on a two-pane wall.
///
/// The manifest and the placements go through the same replies the wall takes, and the artwork through
/// the same reply a fetched picture takes — so the capture covers wire data → cache → mark, not a
/// shortcut into the cache (`#54`'s rule, applied to #110). The unlabelled mark is the recorded
/// `"label": ""`, which must draw **no plate**; the other two carry labels somebody wrote.
fn objects(state: &mut State) {
    load(state);
    let manifest = match manifest_fixture() {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("arcons-cc: scene: {error}");
            return;
        }
    };
    crate::ui::apply_reply(
        state,
        &crate::data::Reply::TacticalObjectManifest(Ok(Box::new(manifest.clone()))),
    );
    let rows = match objects_fixture() {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("arcons-cc: scene: {error}");
            return;
        }
    };
    let total = rows.len() as u64;
    crate::ui::apply_reply(
        state,
        &crate::data::Reply::TacticalObjectPlacements(Ok(Pages {
            rows,
            pages: 1,
            total_records: Some(total),
            truncated: false,
        })),
    );
    // **The artwork, by the manifest's own keys** — not by a path written here, so a change to the
    // library's key is a missing asset rather than a scene that silently keeps drawing the old one.
    for (code, bytes) in [
        ("BOYCAR_N", OBJECT_BUOY_PNG),
        ("BOYLAT_STBD_CONE_GREEN", OBJECT_CONE_PNG),
        ("LIGHTS_FIX", OBJECT_LIGHT_PNG),
    ] {
        let key = manifest
            .symbols
            .iter()
            .find(|entry| entry.code == code)
            .map(|entry| entry.asset_key.clone());
        if let Some(key) = key {
            crate::ui::apply_reply(
                state,
                &crate::data::Reply::TacticalAsset(key, Ok(bytes.to_vec())),
            );
        }
    }
    wait_for_assets(state);
    // **Two panes, the same water, two zooms**: the layer must be projected against each pane's own
    // frame. The focused pane is the near one, so a wall-wide camera agrees with it and is wrong in
    // its neighbour — the falsifier the assertion names.
    let first = state.focused();
    state.set_camera(Camera::new(OBJECTS_CENTRE, OBJECTS_ZOOMS.0));
    state.split_pane(first, Camera::new(OBJECTS_CENTRE, OBJECTS_ZOOMS.1));
    state.focus_pane(first);
}

/// `fixtures/rest/tactical-objects-facets.json` — the recorded filter vocabulary, wire-shaped. The
/// counts are the server's, so the panel's domain and category rows carry them unchanged.
pub fn facets_fixture() -> Result<TacticalObjectFacets, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/rest/tactical-objects-facets.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<TacticalObjectFacets> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the facets envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// `fixtures/rest/installation-types.json` — the facility vocabulary in picker order.
pub fn installation_types_fixture() -> Result<Vec<InstallationType>, String> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/rest/installation-types.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<InstallationType>> =
        serde_json::from_str(&text).map_err(|error| {
            format!(
                "{} is not the installation-types envelope: {error}",
                path.display()
            )
        })?;
    Ok(envelope.data)
}

/// `fixtures/rest/installations.json` — the facilities the wall caches at init. The recording is empty,
/// which is a complete answer and not a missing read: every type's count is `0`, honestly.
pub fn installations_fixture() -> Result<Vec<Installation>, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/rest/installations.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<Installation>> = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{} is not the installations envelope: {error}",
            path.display()
        )
    })?;
    Ok(envelope.data)
}

/// The zoom both panes of `panes-filter` hold. One zoom, so the only difference between the panes is
/// the filter — not a camera.
pub const PANES_FILTER_ZOOM: f64 = 9.5;

/// The `panes-filter` scene (#112): **two panes on the same water, one of them filtered**.
///
/// Pane A hides the buoy's **domain**; pane B hides nothing. The two panes hold the same camera, so the
/// only difference between their pictures is the filter — a wall-wide filter draws the same objects in
/// both, which is the falsifier the capture exists for.
///
/// The filter is set through [`crate::ui::filter::toggle_in`], the same function a press on a panel row
/// calls, and the panel is opened with the same `Begin::Filter` a press on the pane's toggle uses. The
/// vocabularies go through the replies the wall takes, so the panel in the capture is the wire's rows.
fn panes_filter(state: &mut State) {
    objects(state);
    if let Ok(facets) = facets_fixture() {
        crate::ui::apply_reply(state, &crate::data::Reply::TacticalObjectFacets(Ok(facets)));
    }
    if let Ok(types) = installation_types_fixture() {
        crate::ui::apply_reply(state, &crate::data::Reply::InstallationTypes(Ok(types)));
    }
    if let Ok(places) = installations_fixture() {
        crate::ui::apply_reply(state, &crate::data::Reply::Installations(Ok(places)));
    }
    // **The same water at the same zoom in both panes**: a difference between their pictures is the
    // filter and nothing else.
    for pane in state.panes_mut() {
        pane.camera = Camera::new(OBJECTS_CENTRE, PANES_FILTER_ZOOM);
    }
    let first = state.pane_rects()[0].0;
    // The domain comes from the placement itself, not from an id written here: the scene hides the
    // buoy's domain whatever the backend calls it and whatever id it gives it.
    let domain = state
        .placements
        .iter()
        .find(|placement| placement.id == OBJECTS_BUOY)
        .map(|placement| placement.symbol.category.domain.id);
    if let Some(domain) = domain {
        crate::ui::filter::toggle_in(state, first, crate::ui::filter::Target::Domain(domain));
    }
    state.begin(crate::ui::Begin::Filter { pane: first });
    state.focus_pane(first);
}

/// Wait, bounded, for the scene's decoded artwork — the same reason `wait_for_picture` waits: a
/// capture that raced the decoder would draw generic marks on some runs and artwork on others
/// (`INV-11`). A picture that cannot decode draws the generic mark rather than hanging.
fn wait_for_assets(state: &mut State) {
    for _ in 0..400 {
        if state.assets.len() >= 3 && state.assets.values().all(|asset| asset.is_ready()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The hull each pane of the `panes` scene is centred on, and the zooms those panes use. Three
/// different cameras at three different zooms, because the claim the capture makes is that **each pane
/// projects against its own frame**: a marker drawn in another pane's camera would be visibly wrong at
/// these zooms, and a pane that reused one frame for all three would put every hull in the first pane.
pub const PANES: &[(i64, f64)] = &[(LIVE_UNIT, 12.0), (CARD_UNIT, 13.0), (STALE_UNIT, 11.0)];

/// The pane the `panes` scene has focused: the middle one, so the ring is not on the pane at the corner
/// where a reader might mistake it for the panel's own border.
pub const PANES_FOCUSED: usize = 1;

/// The `panes` scene (#64, #68): three panes, three cameras, one window.
///
/// This is the scene Multi View exists to make capturable. Each pane's frame comes from its own layout
/// (`ui::pane_laid_out`), so a marker is projected against the pane it is drawn in — and
/// `scripts/assert.sh out/panes.png` checks exactly that, by calling the same `Layout::rects` the view
/// lays the panes out with.
fn panes(state: &mut State) {
    panes_wall(state, true)
}

/// The same wall with the border drag **left to a pointer**: `panes-pan`'s script presses the border and
/// drags it to the share the scene above sets in code.
///
/// This is the only capture in the repo driven by an input event rather than by a function call, and it
/// exists because a whole class of bug is invisible to every other kind: the drag that reaches nothing
/// (#80), the point measured in the wrong coordinate space (#84), a press that lands on the wrong element.
/// `fixtures/scripts/panes-pan.json` makes the gesture; `scripts/capture.sh` hands the script to Rune;
/// `verify` projects the hulls against the 58% layout the drag must produce, so a dropped gesture moves the
/// border back to half and the assertion goes red rather than the picture going quietly wrong.
fn panes_pan(state: &mut State) {
    panes_wall(state, false)
}

fn panes_wall(state: &mut State, drag_the_border: bool) {
    load(state);
    let mut ids = vec![state.focused()];
    for (index, (id_unit, zoom)) in PANES.iter().enumerate() {
        let camera = state
            .picture
            .units()
            .iter()
            .find(|unit| unit.unit.id_unit == *id_unit)
            .and_then(|unit| unit.drawn(state.now()))
            .map(|drawn| Camera::new((drawn.lat, drawn.lon), *zoom))
            .unwrap_or(Camera::new(CAMERA.center, *zoom));
        if index == 0 {
            state.set_camera(camera);
        } else {
            // Split the pane the operator asked for, along its longer edge, as the menu does.
            let from = ids[index - 1];
            if let Some(new) = state.split_pane(from, camera) {
                ids.push(new);
            }
        }
    }
    if let Some(id) = ids.get(PANES_FOCUSED) {
        state.focus_pane(*id);
    }
    // **One border dragged** (#69), through the two calls the gesture makes: find the border under the
    // pointer, ask it for the ratio the pointer means. The root split is dragged from half to 58%, so
    // the capture is of a layout someone moved rather than of a layout a constructor produced — and
    // `assert.sh` projects against the same `Layout::rects`, so a drag that moved a hull out of its
    // pane fails there. `panes-pan` skips this: its pointer does the same thing from the outside.
    if !drag_the_border {
        return;
    }
    let viewport = state.pane_viewport();
    let middle = (viewport.w as f32 / 2.0, viewport.h as f32 / 2.0);
    if let Some(border) = state.border_at(middle, state.pane_grip()) {
        let pointer = border.start + border.span * PANES_DRAGGED;
        state.set_ratio(&border, border.ratio_for(pointer));
    }
}

/// Where the `panes` scene drags its first border to: the share of the panel the first pane keeps.
pub const PANES_DRAGGED: f32 = 0.58;

/// Where the `pane-menu` scene right-clicks: the menu's own point, in the pane's points.
pub const MENU_AT: (f32, f32) = (300.0, 220.0);

/// Which pane `panes-max` maximises: the middle one — not the first — so the capture says the picture is
/// the pane that was asked for rather than whichever pane happened to be first.
pub const PANES_MAXIMISED: usize = 1;

/// The `panes-max` scene (#85): one pane **full size over the wall**, the tiling still behind it.
///
/// The maximise is **a press on the pane's own toggle** (`fixtures/scripts/panes-max.json`), not a call
/// to the function behind it (#111): the capture is the witness that the icon is drawn where a hand can
/// reach it and that its press reaches `full_size_from_menu`. If the button is missing or in the wrong
/// place, the pane stays in its slot and the assertion below has a frame the size of a slot and a
/// maximised pane it cannot find. `verify` projects the hulls against a frame the size of the *panel*,
/// which is the claim: a maximised pane is a bigger rectangle, not a different pane.
fn panes_max(state: &mut State) {
    panes(state);
}

/// The `panes-chrome` scene (#111): the tiled wall with **both corner controls in every pane**, and the
/// filter panel open on the focused one. The open panel is the proof that the toggle is a control and
/// not decoration; the two buttons are sampled where `view::chrome_buttons` puts them.
fn panes_chrome(state: &mut State) {
    panes(state);
}

/// The `panes-named` scene (#83, #113): three panes, two of them **named** — one short enough to read and
/// one long enough to be cut — and the third left unnamed, so the capture says both "a typed name is
/// drawn" and "a pane nobody named still has a title". The names are set the way the sheet sets them,
/// through `shown_name`, so a name the wall would trim is drawn trimmed here too.
///
/// **The unnamed pane is the third**, whose id is 3, so the picture proves the default comes from the
/// pane's id rather than its position: it draws `pane-03` after the two named panes before it.
fn panes_named(state: &mut State) {
    panes(state);
    let ids: Vec<crate::verb::ViewId> = state.pane_rects().into_iter().map(|(id, _)| id).collect();
    if let Some(id) = ids.first().copied()
        && let Some(pane) = state.pane_mut(id)
    {
        pane.name = crate::ui::shown_name("Surabaya approaches");
    }
    if let Some(id) = ids.get(1).copied()
        && let Some(pane) = state.pane_mut(id)
    {
        pane.name =
            crate::ui::shown_name("the strait at first light, and the traffic separation scheme");
    }
    // The third pane is deliberately left unnamed: it draws `pane-03`.
}

/// The `panes-gaps` scene (#82): the same wall with **space between the panes** — the settings sheet's
/// first setting, and the only one so far.
///
/// It exists because the gate must cover both looks and because a capture cannot read the operator's
/// `settings.toml`: a scene sets the value in its own code, so two machines render the same picture
/// (`INV-11`). The gap is `tokens::GAP` — the same 8 pt the toggle turns on, not a number invented here:
/// a capture of a look the display cannot produce would be a lie about the wall.
fn panes_gaps(state: &mut State) {
    panes(state);
    state.settings.pane_gap = crate::tokens::GAP;
}

/// The `panes-gap-resize` scene (#114): the gapped wall left at **half**, and the border dragged to
/// `PANES_DRAGGED` by a pointer that lands in the gutter.
///
/// This is the proof `panes-gaps` cannot make. There the split is set in code, so the picture is right
/// whether or not anything is grabbable; here `fixtures/scripts/panes-gap-resize.json` presses the middle
/// of the gap and drags it to 58%, and the capture must show the split `panes-gaps` draws — same gap, same
/// wall. If the gutter is drawn under the panes, or not at all, the press reaches nothing and the capture
/// stays at 50/50.
fn panes_gap_resize(state: &mut State) {
    // **No border drag in code**: the pointer is the only thing that may move the split here.
    panes_wall(state, false);
    state.settings.pane_gap = crate::tokens::GAP;
}

/// The `settings` scene (#82): a wall with its **settings sheet open**, which is the only picture of the
/// one modal surface on a wall. It is a single pane so the sheet covers the picture rather than a tiling:
/// what a reader needs to see is the sheet, where it sits and what it says.
fn settings_sheet(state: &mut State) {
    load(state);
    state.begin(crate::ui::Begin::Settings);
}

/// The `settings-dismiss` scene (#98): the same sheet, and **a press outside it** — from
/// `fixtures/scripts/settings-dismiss.json`, so the dismissal is a pointer's and not a function call.
///
/// Its picture is the claim: with the sheet open the scrim darkens the whole wall, and with it closed the
/// wall is lit again. `verify` measures that, so a scrim whose press does nothing leaves the sheet up and
/// the gate red.
fn settings_dismiss(state: &mut State) {
    settings_sheet(state);
}

/// **The relay the `pairing` capture carries**, fixed: a deployment address that belongs to nobody, so the golden
/// is a picture of the payload's format and not of this machine's environment (`INV-11`).
pub const PAIRING_RELAY: &str = "tcp://relay.arcons.test:7030";

/// **The digits the `pairing` capture draws**: `pair.begin`'s own function of the frame clock at setup — zero,
/// which is the ticket's `481902`. Named here so the golden, the structure assertion and the PR quote one number.
pub const PAIRING_CODE: &str = "481902";

/// **The `pairing` scene** (#270): a code open, the six digits drawn, and the QR beside them that carries the
/// same digits and this wall's relay.
///
/// Everything in the picture is a value: the digits are `pair.begin`'s own function of the frame clock (zero at
/// setup, which is the ticket's `481902`) and the matrix is the encoder's for
/// `arcons://pair?relay=tcp://relay.arcons.test:7030&code=481902` — no socket, no environment, no file.
fn pairing(state: &mut State) {
    load(state);
    state.relay_url = Some(PAIRING_RELAY.to_string());
    // **A capture's code comes from the frame clock, not the OS**: `begin` reads this flag to know which, and a
    // real capture is marked headless by `setup`. `state_for` builds the wall a scene's setup produces without
    // drawing it, so the flag is the scene's to carry — otherwise the golden and the structure assertion would
    // be looking at two different codes, one of them a lottery.
    state.headless = true;
    state.apply(crate::verb::Intent::PairBegin).ok();
}

/// The `panes-menu` scene (#81): **a tiled wall with its menu open**, which is the only wall that offers
/// `Close pane`. The one-pane `pane-menu` is its control: one row there, two here, and the surface has to be
/// tall enough for both.
fn panes_menu(state: &mut State) {
    panes(state);
    let pane = state.focused();
    state.begin(crate::ui::Begin::Menu { pane, at: MENU_AT });
}

/// The `pane-menu` scene (#77): **a wall with one pane and its menu open**.
///
/// The one shape the menu had never been drawn on, and the only wall that needs it — it is the only route
/// to "Focus on new pane", so a menu that does not draw here is a wall that can never have a second pane.
/// The capture is the witness the pointer-driven bug could not have: no test right-clicks.
fn pane_menu(state: &mut State) {
    load(state);
    let pane = state.focused();
    state.begin(crate::ui::Begin::Menu { pane, at: MENU_AT });
}

/// The `panes-drag` scene (#70): a pane lifted, and the gap it will land in.
///
/// The lift is built the way the gesture builds it — `drop_for` on the point the handle has been dragged
/// to — so the capture is of the same state a hand would produce, not of a hand-written `Drop`. The point
/// is the middle of the first pane, which is a **swap** (the middle of a pane swaps; its edges re-tile),
/// and the gap is drawn from the preview layout, so what the picture shows is where the pane lands.
fn panes_drag(state: &mut State) {
    panes(state);
    let Some((dragged, _)) = state.pane_rects().into_iter().last() else {
        return;
    };
    let Some((target, rect)) = state.pane_rects().into_iter().next() else {
        return;
    };
    if dragged == target {
        return;
    }
    // **The top edge, not the middle.** The middle is a swap — which needs no geometry — and it was the
    // only drop a capture made, so a `Drop::Retile` that quietly split the wrong way stayed invisible
    // (#100). The top band of the first pane makes the picture show a stacked slot, and `verify` says
    // that slot is wider than it is tall.
    let at = (rect.x + rect.w / 2.0, rect.y + rect.h * 0.08);
    let drop = state.drop_for(dragged, at);
    state.begin(crate::ui::Begin::Lift(crate::ui::PaneDrag {
        pane: dragged,
        drop,
    }));
    // The pane being lifted is the one the operator picked up, so it is the focused one.
    if drop.is_some() {
        state.focus_pane(dragged);
    }
}

/// The `panes-drop` scene (#219): **a pane carried to another pane's edge**, and landed there.
///
/// The wall is `panes`'s; the gesture is `fixtures/scripts/panes-drop.json`, which presses the left pane's handle and
/// drags it into the top band of the top-right pane. So the picture is `Layout::apply`'s landing reached the way an
/// operator reaches it — the release handler's own `drop_for` → `apply_drop` — and not a layout written by hand.
///
/// Its twin is `panes-drop-remote`, which reaches the same wall through `pane.drop` alone; the two goldens are one
/// file (`fixtures/golden/panes-drop-remote.png` is `panes-drop.png`, and a test compares the bytes), so a drop intent
/// that computed its own layout is red here rather than two pictures quietly drifting apart.
fn panes_drop(state: &mut State) {
    panes(state);
}

/// The `panes-drop-remote` scene (#219): **the pointer's twin, driven only by intents**.
///
/// `load`'s panes and nothing else, then `fixtures/intents/panes-drop-remote.json` — one `pane.drop` between two
/// frames, through `State::apply`. It is the same wall `panes-drop` reaches with a hand on the handle, and the
/// golden is the same file, which is the claim: a slot a client can name and a drag a hand makes are one landing.
fn panes_drop_remote(state: &mut State) {
    panes(state);
    state.pending_intents = load_intents("panes-drop-remote");
}

/// One scene: a name and the function that builds its state.
pub type Scene = (&'static str, fn(&mut State));

/// The organisation the `pane-tree` scene draws: the Navy's structure — the one the recording carries a
/// forest for. `GET /unit-organisations` names four; the scene is about one of them (#116).
pub const TREE_ORGANISATION: i64 = 1;

/// The share of the panel the `pane-tree` scene leaves to the **map**. A forest is wide, so the tree
/// takes the larger share: the capture must show every post rather than the first two.
pub const TREE_MAP_SHARE: f32 = 0.34;

/// `fixtures/scenes/chain-of-command.json` — the Navy's structure, wire-shaped. **Derived** from
/// `fixtures/rest/unit-organisation-1.json` by moving the recorded node 3 out of Wakasal's subtree and
/// making it a root (the key a root does not have, `parent_id`, is gone). That is the one thing the
/// recording cannot show and the forest claim needs: `nodes` is a **forest**, and more than one root is
/// normal. Every field value is the wire's; nothing was invented.
pub fn chain_of_command_fixture() -> Result<UnitOrganisationDetail, String> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/scenes/chain-of-command.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<UnitOrganisationDetail> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the structure envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// The recorded supreme command: one post shared by every branch, **vacant** on this deployment.
fn supreme_fixture() -> Result<TniCommandPost, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/rest/tni-commander.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<TniCommandPost> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the post envelope: {error}", path.display()))?;
    Ok(envelope.data)
}

/// The `pane-tree` scene (#116): **a tree pane beside a map pane** — one structure's forest under the
/// supreme command, and the wall's own map beside it.
///
/// The tree pane comes from the same call the header's control makes (`State::split_pane_as`), and its
/// reads arrive as the replies a wall takes (`apply_reply`), not as a shortcut into the state. So the
/// capture covers wire data → pane → plate, and the assertion can ask the pane what it drew.
fn pane_tree(state: &mut State) {
    load(state);
    let map = state.focused();
    let camera = state.camera_of(map);
    let Some(tree) = state.split_pane_as(
        map,
        camera,
        crate::verb::PaneContent::Tree {
            organisation: Some(TREE_ORGANISATION),
        },
    ) else {
        return;
    };
    // The split is the wall's own: the border between the two panes is found the way a press finds it,
    // and the ratio is the share the map keeps. A scene that positioned panes itself would be a second
    // layout function.
    let viewport = state.pane_viewport();
    let middle = (viewport.w as f32 / 2.0, viewport.h as f32 / 2.0);
    if let Some(border) = state.border_at(middle, state.pane_grip()) {
        state.set_ratio(&border, TREE_MAP_SHARE);
    }
    state.focus_pane(tree);
    // The two reads the pane needs, through the replies the reads thread would send.
    match chain_of_command_fixture() {
        Ok(detail) => {
            crate::ui::apply_reply(
                state,
                &crate::data::Reply::UnitOrganisation(TREE_ORGANISATION, Ok(Box::new(detail))),
            );
        }
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
    match supreme_fixture() {
        Ok(post) => {
            crate::ui::apply_reply(state, &crate::data::Reply::TniCommander(Ok(Box::new(post))));
        }
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
}

/// The share of the panel the `pane-tree-narrow` scene leaves to the **map**: 320 pt of 1280, the
/// width the ticket's proof names.
pub const TREE_NARROW_MAP_SHARE: f32 = 0.75;

/// The post the `pane-tree-zoom` scene puts under a known point: the Navy's fleet command, a node with
/// children in the recorded structure. Its id is the wire's; the scene looks the node up, so a fixture
/// that renumbers it fails loudly rather than drawing a different tree.
pub const TREE_ZOOM_NODE: i64 = 4;

/// The zoom `pane-tree-zoom` holds, and the pane-local point the node's centre is put at.
pub const TREE_ZOOM_IN: f32 = 2.0;
pub const TREE_ZOOM_AT: (f32, f32) = (300.0, 280.0);

/// The `pane-tree-narrow` scene (#127): **the chain of command in a narrow pane**.
///
/// 320 pt of the window is a quarter of the wall, and at 1:1 the recorded forest is 784 pt wide — which is
/// the operator's report: narrowing the pane cut the tree. This scene's camera is untouched, so the fit
/// runs and the whole forest is drawn inside the pane. Nothing here sets a zoom: the fit is the claim.
fn pane_tree_narrow(state: &mut State) {
    pane_tree(state);
    let Some(tree) = state
        .pane_ids()
        .into_iter()
        .find(|id| state.pane(*id).is_some_and(|pane| !pane.content.is_map()))
    else {
        return;
    };
    // **The border this pane is on**, found from the pane rather than from a point: after `pane_tree`
    // the split is at 34 %, so a press at the middle finds nothing. A scene that guessed the line's
    // position would silently draw the wide wall it is here to avoid.
    if let Some(border) = state
        .borders()
        .into_iter()
        .find(|border| border.a == tree || border.b == tree)
    {
        state.set_ratio(&border, TREE_NARROW_MAP_SHARE);
    }
}

/// The point the `pane-tree-pan` script takes hold of, and the travel it drags: **inside the recorded
/// fleet command's plate** at `pane-tree`'s fit, so the drag starts on a post — which is the routing a
/// canvas has to get right, because Rune hands a gesture to the nearest element under the pointer.
pub const TREE_PAN_AT: (f32, f32) = (748.0, 470.0);
pub const TREE_PAN_BY: (f32, f32) = (-120.0, -40.0);

/// The `pane-tree-pan` scene (#127): the fitted tree, and a **pointer** drags it.
///
/// The camera is untouched in the state the scene builds; `fixtures/scripts/pane-tree-pan.json` presses
/// the known post and drags, so the capture is the witness that a drag reaches the canvas, that a drag
/// starting on a post pans rather than falling through, and that the pan is absolute (the travel, not a
/// sum of per-event deltas).
fn pane_tree_pan(state: &mut State) {
    pane_tree(state);
}

/// The `pane-tree-zoom` scene (#127): **the same forest, zoomed in, with a known post under a known
/// point** — so a capture can ask where the transform puts a node and get the same answer the drawing
/// used. The camera is `touched`, which is what a hand's zoom leaves behind and what a resize must not
/// undo.
fn pane_tree_zoom(state: &mut State) {
    pane_tree(state);
    let Some(tree_id) = state
        .pane_rects()
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| state.pane(*id).is_some_and(|pane| !pane.content.is_map()))
    else {
        return;
    };
    let Some(tree) = crate::ui::tree::tree_for(state, tree_id) else {
        return;
    };
    let Some(node) = tree.nodes.iter().find(|node| node.id == TREE_ZOOM_NODE) else {
        return;
    };
    let centre = (
        node.rect.x + node.rect.w / 2.0,
        node.rect.y + node.rect.h / 2.0,
    );
    let pan = (
        TREE_ZOOM_AT.0 - centre.0 * TREE_ZOOM_IN,
        TREE_ZOOM_AT.1 - centre.1 * TREE_ZOOM_IN,
    );
    if let Some(pane) = state.pane_mut(tree_id) {
        pane.tree = Some(crate::ui::TreeCamera::moved_to(pan, TREE_ZOOM_IN));
    }
}

/// The water the `installations` scene looks at: the same recorded operational map the objects scene
/// uses, so the two layers can be read against the same coast.
pub const INSTALLATIONS_CENTRE: (f64, f64) = (-5.9835, 106.6636);
/// Two zooms on that water, so a mark drawn from the wall's camera instead of its pane's lands tens of
/// pixels away in the neighbour — the falsifier #109 names.
pub const INSTALLATIONS_ZOOMS: (f64, f64) = (9.6, 8.5);
/// The facility the scene selects in its focused pane: the naval base.
pub const INSTALLATIONS_BASE: i64 = 2;

/// `fixtures/scenes/installations.json` — the scene's facilities, wire-shaped. Derived from the
/// schema and the recorded operational map's water: a pier, a base, a radar station, and **one row
/// with no position**, which the layer must leave off the map. The recorded `/installations` list is
/// empty, so there is no recording to reuse.
pub fn installation_scene_fixture() -> Result<Vec<Installation>, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/scenes/installations.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<Installation>> = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{} is not the installations envelope: {error}",
            path.display()
        )
    })?;
    Ok(envelope.data)
}

/// The `installations` scene (#109): **a pier, a base and a radar station on the map**, on two panes
/// at two zooms, with the base selected in the focused pane.
///
/// The types and the rows arrive through the replies a wall takes (`ui::apply_reply`), so the capture
/// covers wire data → cache → mark. The selection is made with `installations::press`, the same
/// function a mark's press calls, so the card is the one a hand would open.
fn installations_layer(state: &mut State) {
    load(state);
    if let Ok(types) = installation_types_fixture() {
        crate::ui::apply_reply(state, &crate::data::Reply::InstallationTypes(Ok(types)));
    }
    match installation_scene_fixture() {
        Ok(rows) => {
            crate::ui::apply_reply(state, &crate::data::Reply::Installations(Ok(rows)));
        }
        Err(error) => {
            eprintln!("arcons-cc: scene: {error}");
            return;
        }
    }
    let first = state.focused();
    state.set_camera(Camera::new(INSTALLATIONS_CENTRE, INSTALLATIONS_ZOOMS.0));
    state.split_pane(
        first,
        Camera::new(INSTALLATIONS_CENTRE, INSTALLATIONS_ZOOMS.1),
    );
    state.focus_pane(first);
    crate::ui::installations::press(state, first, INSTALLATIONS_BASE);
}

// ---------------------------------------------------------------------------------------------
// The newsroom (#136): the strategic-environment feed, one page of stories at a time.
// ---------------------------------------------------------------------------------------------

/// The share of the panel the `newsroom` scene leaves to the **map**: the picture beside the feed, the
/// way the operator's wall has both. Half is enough for four whole rows and the footer — the pane
/// scrolls, so the capture shows what fits at the row height rather than pretending 25 rows fit.
pub const NEWSROOM_MAP_SHARE: f32 = 0.46;

/// One wire-shaped page of stories from `fixtures/scenes/`. The files are derived from the pinned spec
/// (`fixtures/README.md` says why they are not recordings: the dev deployment holds no stories).
pub fn newsroom_page_fixture(name: &str) -> Result<StoryPage, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/scenes")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<Vec<crate::data::types::NewsStory>> = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not the story-list envelope: {error}", path.display()))?;
    let pagination = envelope
        .metadata
        .ok_or_else(|| format!("{} carries no metadata", path.display()))?;
    Ok(StoryPage {
        rows: envelope.data,
        pagination,
    })
}

/// What this pane is waiting for: the query it asked, or a fresh ask if nothing is in flight.
///
/// A scene has no reads thread, so it plays that part — but through the pane's own functions, so the
/// query the reply is checked against is the query the view would have sent.
fn waiting(state: &mut State, pane: crate::verb::ViewId) -> Option<NewsQuery> {
    let view = state.pane_mut(pane)?.news.as_mut()?;
    Some(match view.asked {
        Some(query) => query,
        None => view.ask(),
    })
}

/// Hand a pane the page the reads thread would have sent for the query it is waiting on.
fn apply_page(state: &mut State, pane: crate::verb::ViewId, file: &str) -> bool {
    let page = match newsroom_page_fixture(file) {
        Ok(page) => page,
        Err(error) => {
            eprintln!("arcons-cc: scene: {error}");
            return false;
        }
    };
    let Some(query) = waiting(state, pane) else {
        return false;
    };
    crate::ui::apply_reply(state, &crate::data::Reply::Stories(query, Ok(page)))
}

/// Split the wall so the focused pane keeps `share` of the panel: the layout's own border, found the way
/// a press finds it, so a scene never positions panes with a second layout function.
fn split_ratio(state: &mut State, share: f32) {
    let viewport = state.pane_viewport();
    let middle = (viewport.w as f32 / 2.0, viewport.h as f32 / 2.0);
    if let Some(border) = state.border_at(middle, state.pane_grip()) {
        state.set_ratio(&border, share);
    }
}

/// The wall the newsroom scenes share: **a map pane and the feed beside it**, the feed focused.
///
/// The pane comes from the header control's own function (`ui::open_newsroom_pane`), so a capture of a
/// wall with a feed is a capture of the path a press takes. Returns the feed's id.
fn newsroom_wall(state: &mut State) -> Option<crate::verb::ViewId> {
    load(state);
    crate::ui::open_newsroom_pane(state);
    split_ratio(state, NEWSROOM_MAP_SHARE);
    let pane = state.focused();
    state
        .pane(pane)
        .and_then(|pane| pane.news.as_ref())
        .map(|_| pane)
}

/// The `newsroom` scene: the wall above, with page 1 of the international tab in the pane's state.
fn newsroom(state: &mut State) {
    let Some(pane) = newsroom_wall(state) else {
        return;
    };
    apply_page(state, pane, "newsroom-international-1.json");
}

/// The `newsroom-page-2` scene: **the operator pressed Next.** Page 1 is applied first, so the pager
/// exists and knows there is a page 2; then the press goes through the pane's own `press_page`, and the
/// reply moves the footer.
fn newsroom_page_2(state: &mut State) {
    let Some(pane) = newsroom_wall(state) else {
        return;
    };
    apply_page(state, pane, "newsroom-international-1.json");
    // The press is the view's, not a second way to set the page: `press_page` refuses a page the footer
    // would draw as disabled, and the footer moves only when the reply lands.
    let Some(query) = state
        .pane_mut(pane)
        .and_then(|pane| pane.news.as_mut())
        .and_then(|view| view.press_page(1))
    else {
        return;
    };
    match newsroom_page_fixture("newsroom-international-2.json") {
        Ok(page) => {
            crate::ui::apply_reply(state, &crate::data::Reply::Stories(query, Ok(page)));
        }
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
}

/// The `newsroom-scopes` scene: **two newsroom panes on two scopes.** The second pane's tab is pressed
/// through the same `View::press_scope` the button calls, and the first pane's rows are untouched — the
/// falsifier the ticket names is a wall-wide scope, which would switch both.
fn newsroom_scopes(state: &mut State) {
    let map = state.focused();
    let camera = state.camera_of(map);
    let Some(first) = state.split_pane_as(map, camera, crate::verb::PaneContent::Newsroom) else {
        return;
    };
    let Some(second) = state.split_pane_as(first, camera, crate::verb::PaneContent::Newsroom)
    else {
        return;
    };
    // The feed is the wall: the map pane the wall opened with goes, and the two newsroom panes keep its
    // space. Two panes, two tabs, one press — and the pane is forgotten by the state as well as by the
    // layout, or the header counts a pane nothing draws (`close_from_menu` does both for the same reason).
    state.close_pane(map);
    state.panes_mut().retain(|pane| pane.id != map);
    state.focus_pane(second);
    apply_page(state, first, "newsroom-international-1.json");
    // The press: the second pane moves to Regional and asks page 1 of it.
    if let Some(query) = state
        .pane_mut(second)
        .and_then(|pane| pane.news.as_mut())
        .and_then(|view| view.press_scope(crate::data::types::NewsScope::Regional))
    {
        match newsroom_page_fixture("newsroom-regional-1.json") {
            Ok(page) => {
                crate::ui::apply_reply(state, &crate::data::Reply::Stories(query, Ok(page)));
            }
            Err(error) => eprintln!("arcons-cc: scene: {error}"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// A story's provenance (#137): the row pressed, and the outlets that carried it, oldest first.
// ---------------------------------------------------------------------------------------------

/// The story the `newsroom-story` scene presses: the fourth row of page 1 of the international tab —
/// the one with **no `country`**, so the capture has a dash where the place would be.
pub const NEWSROOM_STORY: i64 = 1103;

/// The story the `newsroom-story-back` scene presses: the first row of **page 2**, so the capture after
/// the click proves `back` returned to page 2 rather than to page 1.
pub const NEWSROOM_STORY_PAGE_2: i64 = 1200;

/// One story's detail, wire-shaped (`GET /banglinstra/stories/{id}`): `{story, articles}`.
pub fn newsroom_story_fixture(name: &str) -> Result<NewsStoryDetail, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/scenes")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let envelope: Envelope<NewsStoryDetail> = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{} is not the story-detail envelope: {error}",
            path.display()
        )
    })?;
    Ok(envelope.data)
}

/// Press a row the way the wall does: the view's own `select`, then the detail arrives as the reply the
/// reads thread would send for that story.
fn select_story(state: &mut State, pane: crate::verb::ViewId, id: i64, file: &str) {
    let opened = state
        .pane_mut(pane)
        .and_then(|pane| pane.news.as_mut())
        .is_some_and(|view| view.select(id));
    if !opened {
        return;
    }
    match newsroom_story_fixture(file) {
        Ok(detail) => {
            crate::ui::apply_reply(state, &crate::data::Reply::Story(id, Ok(Box::new(detail))));
        }
        Err(error) => eprintln!("arcons-cc: scene: {error}"),
    }
}

/// The `newsroom-story` scene: **a row pressed** — the story's provenance in the pane, three documents
/// oldest first, one flagged, one with no CAMEO code, and a `—` where the country could not be resolved.
fn newsroom_story(state: &mut State) {
    let Some(pane) = newsroom_wall(state) else {
        return;
    };
    apply_page(state, pane, "newsroom-international-1.json");
    select_story(state, pane, NEWSROOM_STORY, "newsroom-story.json");
}

/// The `newsroom-story-back` scene: **page 2, a story open, and the operator presses `back`** —
/// `fixtures/scripts/newsroom-story-back.json` clicks the word rather than the scene calling it, so the
/// capture proves the button reaches a handler (#80) and the assertion proves the list came back on
/// page 2 rather than page 1.
fn newsroom_story_back(state: &mut State) {
    let Some(pane) = newsroom_wall(state) else {
        return;
    };
    apply_page(state, pane, "newsroom-international-1.json");
    // Page 2, through the same press the footer makes.
    let moved = state
        .pane_mut(pane)
        .and_then(|pane| pane.news.as_mut())
        .and_then(|view| view.press_page(1));
    if let Some(query) = moved {
        match newsroom_page_fixture("newsroom-international-2.json") {
            Ok(page) => {
                crate::ui::apply_reply(state, &crate::data::Reply::Stories(query, Ok(page)));
            }
            Err(error) => eprintln!("arcons-cc: scene: {error}"),
        }
    }
    select_story(
        state,
        pane,
        NEWSROOM_STORY_PAGE_2,
        "newsroom-story-page-2.json",
    );
}

// ---------------------------------------------------------------------------------------------
// Workspaces (#138): named, independent tilings of panes. One is active; empty is valid.
// ---------------------------------------------------------------------------------------------

/// How many panes the `workspaces` scene gives workspace 1: the wall the operator had, so the capture
/// is about the chips and not about a tiling nobody asked for.
pub const WORKSPACE_PANES: usize = 2;

/// Workspace 1 with **two panes**, and workspaces 2 and 3 empty beside it. The default state already has
/// three workspaces; this gives the first the wall's usual two panes on two cameras.
fn workspaces(state: &mut State) {
    load(state);
    let mut ids = vec![state.focused()];
    for (index, (id_unit, zoom)) in PANES.iter().take(WORKSPACE_PANES).enumerate() {
        let camera = state
            .picture
            .units()
            .iter()
            .find(|unit| unit.unit.id_unit == *id_unit)
            .and_then(|unit| unit.drawn(state.now()))
            .map(|drawn| Camera::new((drawn.lat, drawn.lon), *zoom))
            .unwrap_or(Camera::new(CAMERA.center, *zoom));
        if index == 0 {
            state.set_camera(camera);
        } else {
            let from = ids[index - 1];
            if let Some(new) = state.split_pane(from, camera) {
                ids.push(new);
            }
        }
    }
    if let Some(id) = ids.last() {
        state.focus_pane(*id);
    }
}

/// The `workspaces-empty` scene: **workspace 2 active and empty.** Workspace 1 keeps its two panes, so
/// the capture also says the panes are not drawn when their workspace is not on screen.
fn workspaces_empty(state: &mut State) {
    workspaces(state);
    state.switch_to(1);
}

/// The `workspaces-switch` scene: workspace 1 with its panes, and
/// `fixtures/scripts/workspaces-switch.json` presses the **third chip**. The scene leaves the wall on
/// workspace 1, so the capture switching to workspace 3 is the press's doing and not a constructor's.
fn workspaces_switch(state: &mut State) {
    workspaces(state);
}

/// The `workspaces-named` scene: **workspace 2 active, and named by the operator.**
///
/// The name arrives through the sheet's own path — `begin_workspace_rename`, the field's text, and
/// `commit_rename` (Enter) — rather than by assigning `Workspace::name` here, so the capture covers the
/// interaction's commit and not a constructor.
fn workspaces_named(state: &mut State) {
    workspaces(state);
    state.switch_to(1);
    crate::ui::begin_workspace_rename(state, 1);
    if let Some(rename) = state.renaming_mut() {
        rename.edit.text = "Straits watch".to_string();
        rename.edit.focus = rename.edit.text.chars().count();
        rename.edit.anchor = rename.edit.focus;
    }
    crate::ui::commit_rename(state);
}

/// Where the `workspaces-menu` scene right-clicks, in the pane's own points: **far enough left that the
/// waterfall opens to the right of its row and stays inside the pane** — a submenu that had to flip left
/// would cover the surface that opened it, which is a different picture from the one this scene is about.
pub const WORKSPACES_MENU_AT: (f32, f32) = (48.0, 150.0);

/// The `workspaces-rename-hidden` scene: **the rename sheet, open on a workspace that is not on screen** (#154).
///
/// Workspace 1 stays the wall on screen and the title stays its name. The sheet and the words in it are
/// **the gesture's**: `fixtures/scripts/workspaces-rename-hidden.json` right-clicks chip 2 and types
/// "Straits watch", so the capture is a secondary press on a chip and not a function call standing in for
/// one. The scene leaves three workspaces and the wall where the operator's would be.
fn workspaces_rename_hidden(state: &mut State) {
    workspaces(state);
}

/// The `workspaces-menu` scene: **four workspaces, one of them named, and the waterfall open.**
///
/// The menu is opened by the state the right-click sets (`Begin::Menu`) and the submenu by the function a
/// hover calls (`ui::open_submenu`), not by drawing one here.
fn workspaces_menu(state: &mut State) {
    workspaces(state);
    // A fourth workspace, so the waterfall has three rows rather than two.
    state.add_workspace();
    // And one of them named, through the sheet's own commit.
    crate::ui::begin_workspace_rename(state, 1);
    if let Some(rename) = state.renaming_mut() {
        rename.edit.text = "Straits watch".to_string();
        rename.edit.focus = rename.edit.text.chars().count();
        rename.edit.anchor = rename.edit.focus;
    }
    crate::ui::commit_rename(state);
    state.switch_to(0);
    let pane = state.focused();
    state.begin(crate::ui::Begin::Menu {
        pane,
        at: WORKSPACES_MENU_AT,
    });
    crate::ui::open_submenu(state, "menu-move");
}

/// Where the `workspaces-close-menu` scene asks the active chip's menu, in window points: below the chip
/// row, so the menu does not cover the chip it was opened from.
pub const WORKSPACE_MENU_AT: (f32, f32) = (146.0, 60.0);

/// The `workspaces-close-menu` scene: **workspace 2 active, empty, and its chip menu open.**
///
/// The menu is a workspace's own: `Rename workspace`, and `Close workspace` because this workspace is empty
/// and the wall holds another one (#242). The row is drawn from `State::offers_close_workspace_at`, the same
/// predicate the action uses, so a capture cannot show a row the verb would refuse.
fn workspaces_close_menu(state: &mut State) {
    workspaces(state);
    state.switch_to(1);
    assert!(
        state.offers_close_workspace(),
        "workspace 2 is empty, and the wall has another one"
    );
    state.begin(crate::ui::Begin::WorkspaceMenu {
        index: 1,
        at: WORKSPACE_MENU_AT,
    });
}

/// The `workspaces-moved` scene: **a newsroom pane moved to workspace 2**, through the function the menu
/// row calls (`ui::move_pane_to`) — so the capture is the move and not a second way of producing it.
///
/// Workspace 1 keeps its map. The moved pane keeps its id, its newsroom view and its rows.
fn workspaces_moved(state: &mut State) {
    load(state);
    let map = state.focused();
    let camera = state.camera_of(map);
    let Some(newsroom) = state.split_pane_as(map, camera, crate::verb::PaneContent::Newsroom)
    else {
        return;
    };
    split_ratio(state, NEWSROOM_MAP_SHARE);
    apply_page(state, newsroom, "newsroom-international-1.json");
    state.focus_pane(map);
    crate::ui::move_pane_to(state, newsroom, 1);
}

/// The `workspaces-new` scene: **`Focus on new workspace` from the map pane** — a fourth workspace, active,
/// with one new map pane at the source's camera, and the source workspace still holding its own.
fn workspaces_new(state: &mut State) {
    load(state);
    let map = state.focused();
    crate::ui::new_workspace_from_pane(state, map);
}

/// The `workspaces-close` scene: **workspace 2's only pane is closed, and the wall lands on workspace 1.**
///
/// Workspace 1 has two panes and was last focused on its **second**, so the capture is the focus ring on
/// the remembered pane — not on the first leaf, which is the rule a "land on the workspace" that forgot
/// `Layout::focused()` would draw (#141).
///
/// The newsroom pane reaches workspace 2 through `ui::move_pane_to` (#140) and is removed by
/// `State::close_pane`, the function the menu row calls — the scene does not reimplement the switch, the
/// emptying or the cadence.
fn workspaces_close(state: &mut State) {
    workspaces(state);
    // The pane the operator was last in, in workspace 1: `workspaces` leaves it focused.
    let remembered = state.focused();
    let Some(newsroom) = state.split_pane_as(
        remembered,
        state.camera_of(remembered),
        crate::verb::PaneContent::Newsroom,
    ) else {
        return;
    };
    // Back to the pane it was in, so workspace 1 remembers **that** one when the wall leaves.
    state.focus_pane(remembered);
    if !crate::ui::move_pane_to(state, newsroom, 1) {
        return;
    }
    // Workspace 2 holds one pane, so this empties it and lands on workspace 1.
    state.close_pane(newsroom);
}

// ---------------------------------------------------------------------------------------------------------
// The client's cursor (#167)
// ---------------------------------------------------------------------------------------------------------

/// The hull a cursor scene points at: a fresh fix, so it is always drawn.
pub const CURSOR_UNIT: i64 = LIVE_UNIT;

/// Where a hull's marker sits, in the **picture panel's** points, before anything has been laid out.
///
/// A scene runs before `setup`, so the pane has no frame yet; this projects against the frame `setup` will make
/// for a one-pane capture (the window's size, at the pane's camera) with the same `markers::place` the drawing
/// uses. A scene that guessed a coordinate would be a capture of its own guess.
fn cursor_point(state: &State, id_unit: i64) -> Option<(f32, f32)> {
    let pane = state.pane(state.focused())?;
    let frame = crate::map::geometry::Rendered {
        camera: pane.camera,
        width: crate::tokens::WINDOW_SIZE.0 as u32,
        height: crate::tokens::WINDOW_SIZE.1 as u32,
    };
    let marker = crate::ui::markers::place(
        &state.picture,
        &frame,
        &pane.view.filter,
        state.now(),
        state.stale_after,
        pane.view.range,
        &|unit| state.sizes.get(&unit).copied(),
    )
    .into_iter()
    .find(|marker| marker.id_unit == id_unit)?;
    Some((marker.x as f32, marker.y as f32))
}

/// A point to the left of and below `at`, where no marker and no card is: the markers are ~80 points apart, and
/// the card opens to the right of the hull, so forty left and twenty down is water.
fn beside(at: (f32, f32)) -> (f32, f32) {
    (at.0 - 40.0, at.1 + 20.0)
}

/// The `cursor-hull` scene: **a client's cursor over a hull, and its press** (#167).
///
/// The steps are `cursor.move`, `cursor.press`, `cursor.release` at 1.90–1.94 seconds, so the capture at 2 s is a
/// cursor that has just let go: drawn, with the card its press opened behind it. Everything reaching the wall goes
/// through `State::apply`, so what the capture proves is that a *remote* press selects a hull, not that the
/// scene can call `select_in`.
fn cursor_hull(state: &mut State) {
    load(state);
    let Some(at) = cursor_point(state, CURSOR_UNIT) else {
        return;
    };
    state.pending_intents = vec![
        (1.90, crate::verb::Intent::CursorMove { at, origin: None }),
        (1.92, crate::verb::Intent::CursorPress { origin: None }),
        (1.94, crate::verb::Intent::CursorRelease { origin: None }),
        // A press, a release, and the point moves off the hull: the capture shows a cursor that is not hiding the
        // hull it just pressed, and the ring is drawn over water where an assertion can see it.
        (
            1.96,
            crate::verb::Intent::CursorMove {
                at: beside(at),
                origin: None,
            },
        ),
    ];
}

/// The `cursor-idle` scene: **the same wall, a cursor that has faded** (#167).
///
/// The same three steps at 0.20–0.24 s: the card is still open — the press happened and nothing undid it — and the
/// cursor is gone, because four seconds of stillness is what `Cursor::FADE` says. The pair is the fade's proof:
/// one line apart in the state, far apart in the picture.
fn cursor_idle(state: &mut State) {
    load(state);
    let Some(at) = cursor_point(state, CURSOR_UNIT) else {
        return;
    };
    state.pending_intents = vec![
        (0.20, crate::verb::Intent::CursorMove { at, origin: None }),
        (0.22, crate::verb::Intent::CursorPress { origin: None }),
        (0.24, crate::verb::Intent::CursorRelease { origin: None }),
        (
            0.26,
            crate::verb::Intent::CursorMove {
                at: beside(at),
                origin: None,
            },
        ),
    ];
}

/// The `stale-banner` scene: **a viewer whose authority has gone quiet** (#206).
///
/// The `panes` wall, marked as a viewer that last heard from its authority thirty-two seconds before the capture: the
/// header draws the banner a real outage draws, because the banner is **state** and not a paint-time guess. This is the
/// one picture in the gate that proves a fleet's honest weakness is visible rather than silent.
fn stale_banner(state: &mut State) {
    panes(state);
    state.viewer = true;
    // Thirty-two seconds of silence at the capture's own clock (two seconds), and a sequence nobody else holds — so the
    // banner's numbers are the scene's, not the machine's.
    state.heard_at = Some((2.0 - 32.0, 41));
}

/// The `cursor-two` scene: **two clients, two pointers** (#205).
///
/// The same wall as `cursor-hull`, and two cursors that are both still: a phone's over the hull, and a second client's
/// on the open water, each named by its `origin`. A fleet has more than one hand, so the wall draws every cursor it has
/// — and this is the capture that says so, because one pointer and two pointers are different pictures.
fn cursor_two(state: &mut State) {
    load(state);
    let Some(at) = cursor_point(state, CURSOR_UNIT) else {
        return;
    };
    state.pending_intents = vec![
        // A phone, pointing at a hull and pressing it: the card is what its press opened.
        (
            1.90,
            crate::verb::Intent::CursorMove {
                at,
                origin: Some(crate::verb::Origin::named("phone")),
            },
        ),
        (
            1.92,
            crate::verb::Intent::CursorPress {
                origin: Some(crate::verb::Origin::named("phone")),
            },
        ),
        (
            1.94,
            crate::verb::Intent::CursorRelease {
                origin: Some(crate::verb::Origin::named("phone")),
            },
        ),
        (
            1.96,
            crate::verb::Intent::CursorMove {
                at: beside(at),
                origin: Some(crate::verb::Origin::named("phone")),
            },
        ),
        // And a second client, pointing somewhere else — nowhere near the hull, so the picture has two rings.
        (
            1.98,
            crate::verb::Intent::CursorMove {
                at: CURSOR_TWO_AT,
                origin: Some(crate::verb::Origin::named("tablet")),
            },
        ),
    ];
}

/// Where the `cursor-two` scene's second client points: open water, in the picture panel's points.
pub const CURSOR_TWO_AT: (f32, f32) = (1010.0, 610.0);

// ---------------------------------------------------------------------------------------------------------
// Intent scripts (#172): a scene that drives the wall **only** through the control plane.
// ---------------------------------------------------------------------------------------------------------

/// Where a scene's intent script lives: `fixtures/intents/<scene>.json`.
///
/// The file is a list of `{"at": <seconds>, "intent": {…}}`, the intent written exactly as a client sends it
/// (`docs/control.md`), and it is read by the **scene that carries it** — so a capture of the API path is a
/// capture of this wall, not of a script the harness ran.
pub fn intents_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/intents")
        .join(format!("{name}.json"))
}

/// Read a scene's intent script, in order, with the frame each step is due on.
///
/// A script that does not parse renders the wall its scene built and says so: a capture whose file is broken
/// then differs from its golden, which is the failure a human sees, and the message names the line.
pub fn load_intents(name: &str) -> Vec<(f64, crate::verb::Intent)> {
    let path = intents_path(name);
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("arcons-cc: no intent script at {}", path.display());
        return Vec::new();
    };
    let steps: Vec<serde_json::Value> = match serde_json::from_str(&text) {
        Ok(steps) => steps,
        Err(error) => {
            eprintln!(
                "arcons-cc: {} is not a list of steps: {error}",
                path.display()
            );
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let at = step.get("at").and_then(serde_json::Value::as_f64);
        let intent = step
            .get("intent")
            .map(crate::control::wire::from_wire)
            .transpose();
        match (at, intent) {
            (Some(at), Ok(Some(intent))) => out.push((at, intent)),
            // A step that cannot be read is named with its index, because a script is a list and "the file is
            // wrong" does not say where.
            (at, intent) => eprintln!(
                "arcons-cc: {} step {index} is not {{\"at\": seconds, \"intent\": {{…}}}}: at={at:?}, \
                 intent={:?}",
                path.display(),
                intent.err()
            ),
        }
    }
    out.sort_by(|left, right| left.0.total_cmp(&right.0));
    out
}

/// The `close-all` scene: **everything but the focused pane, and every workspace but this one** (#166).
///
/// A wall of three panes in workspace 1 and a pane in each of the other two, then two intents: `pane.close_others`
/// (the two panes beside the focused one go) and `workspace.close_others` (the other chips go with their panes).
/// What the capture shows is the wall an operator is left with after a "reset" from a remote — one pane, one chip.
fn close_all(state: &mut State) {
    panes(state);
    // A pane of its own in each of the other two workspaces, so the second intent has something to close.
    let here = state.focused();
    let camera = state.camera_of(here);
    for workspace in [1, 2] {
        let Some(id) = state.split_pane_as(here, camera, crate::verb::PaneContent::Map) else {
            return;
        };
        if !crate::ui::move_pane_to(state, id, workspace) {
            return;
        }
        // **Back to workspace 1 after each move**: `move_pane_to` takes the wall with it, and a split's target has
        // to be in the tiling that is on screen — the next iteration splits `here`, which is in workspace 1.
        state.switch_to(0);
    }
    // On the pane the `panes` scene left focused, so the pane the reset keeps is that one.
    state.focus_pane(here);
    state.pending_intents = vec![
        (0.3, crate::verb::Intent::CloseOtherPanes),
        (0.6, crate::verb::Intent::CloseOtherWorkspaces),
    ];
}

/// The `menu-ring` scene: **a menu the keyboard is on** (#164).
///
/// `panes-menu`'s wall and menu, with the ring put on `Name this pane…` by an intent at a third of a second — so the
/// capture is of the *keyboard's* row and not of a hover (the pointer is nowhere near the menu).
fn menu_ring(state: &mut State) {
    panes_menu(state);
    state.pending_intents = vec![(
        0.3,
        crate::verb::Intent::MenuFocus {
            row: Some(MENU_RING_ROW),
        },
    )];
}

/// The row the `menu-ring` capture puts the keyboard on: `Name this pane…`, the third of five (#164).
pub const MENU_RING_ROW: usize = 2;

/// The `workspaces-new-remote` scene: **the pointer's twin, driven only by intents** (#172).
///
/// The same wall as `workspaces-new` — `Focus on new workspace` from the map pane — reached the way a client
/// would reach it: the map pane is `load`'s and nothing else is, and the fourth workspace with its new pane comes
/// from `fixtures/intents/workspaces-new-remote.json`, applied between frames.
///
/// **It is this pair and not `workspaces-close`'s** because a twin has to end somewhere a script could fail to
/// reach: closing the pane a script just moved leaves the wall the scene started from, so a script that did
/// nothing at all would match. Here the wall has three workspaces before the script and four after it.
///
/// Its golden is `workspaces-new`'s, byte for byte (`fixtures/golden/workspaces-new-remote.png` is the same file,
/// and a test says so): if the two paths drew different walls, this capture is where that shows.
fn workspaces_new_remote(state: &mut State) {
    load(state);
    state.pending_intents = load_intents("workspaces-new-remote");
}

/// The scene registry, handed to `AppSpec::scenes`.
pub const SCENES: &[Scene] = &[
    ("empty", empty),
    ("picture", picture),
    ("stale", stale),
    ("card-open", card_open),
    ("manual", manual),
    ("manual-marker", manual_marker),
    ("photo", photo),
    // **A predicted position beside its fix** (#335): symbol at one zoom, the hull's own picture at
    // another, both in gray and both under the measured mark.
    ("ghost", ghost),
    ("panes", panes),
    ("panes-chrome", panes_chrome),
    ("panes-drag", panes_drag),
    ("panes-pan", panes_pan),
    // **A drop, by a pointer and by an intent** (#219): the released pane lands where `Layout::apply` puts it, and the
    // client-driven twin's golden is that same file.
    ("panes-drop", panes_drop),
    ("panes-drop-remote", panes_drop_remote),
    ("panes-menu", panes_menu),
    ("panes-gaps", panes_gaps),
    ("panes-gap-resize", panes_gap_resize),
    ("panes-named", panes_named),
    ("panes-max", panes_max),
    ("panes-cards", panes_cards),
    ("panes-range", panes_range),
    // The operational layer (#110): a buoy, a cone and one unlabelled mark, on two panes at two
    // zooms, so a wall-wide camera lands in the wrong place.
    ("objects", objects),
    // The per-pane filter (#112): two panes on the same water, one hiding a domain — and the panel
    // that lists the backend's own vocabulary.
    ("panes-filter", panes_filter),
    // The places, not the hulls (#109): a pier, a base and a radar station on two panes at two zooms,
    // with a facility card open in the focused pane.
    ("installations", installations_layer),
    ("settings", settings_sheet),
    ("settings-dismiss", settings_dismiss),
    // **A code on the wall, and the relay it carries** (#270): six digits for two minutes, and a QR beside them
    // so a phone needs no build-time address.
    ("pairing", pairing),
    ("pane-menu", pane_menu),
    // The chain of command (#116): a tree pane beside a map pane. A forest is a forest, the supreme
    // command is the root above it, and the tree draws nothing that projects.
    ("pane-tree", pane_tree),
    // The tree pane is a canvas (#127): a narrow pane fits the whole forest, and a zoomed one puts a
    // known post under a known point.
    ("pane-tree-narrow", pane_tree_narrow),
    ("pane-tree-zoom", pane_tree_zoom),
    // The canvas by **pointer**: a drag on a post pans the tree (a script makes the gesture).
    ("pane-tree-pan", pane_tree_pan),
    // The newsroom (#136): the strategic-environment feed beside a map, two panes on two tabs, and the
    // same pane on page 2. A story is not an article, absence draws a dash, and a late page is discarded.
    ("newsroom", newsroom),
    ("newsroom-scopes", newsroom_scopes),
    ("newsroom-page-2", newsroom_page_2),
    // A story's provenance (#137): a row pressed, and the outlets that carried it — oldest first, an
    // unclassified source in words, and a dash where the country is absent.
    ("newsroom-story", newsroom_story),
    // The same page after `back`, pressed by a **pointer** (`fixtures/scripts/newsroom-story-back.json`):
    // the list returns on page 2, with its own footer.
    ("newsroom-story-back", newsroom_story_back),
    // Workspaces (#138): the chips and the empty state, and a switch made by a **pointer**.
    ("workspaces", workspaces),
    ("workspaces-empty", workspaces_empty),
    ("workspaces-switch", workspaces_switch),
    // A workspace named by the operator (#139): the title is the name, and the chips keep their numbers.
    ("workspaces-named", workspaces_named),
    // Workspace actions (#140): the waterfall, a pane moved between workspaces, and a new workspace.
    ("workspaces-menu", workspaces_menu),
    ("workspaces-close-menu", workspaces_close_menu),
    ("workspaces-moved", workspaces_moved),
    ("workspaces-new", workspaces_new),
    // Closing a workspace's last pane (#141): the wall lands on the nearest previous workspace, and focus
    // goes to the pane the operator was last in there.
    ("workspaces-close", workspaces_close),
    // The same wall, reached only through the control plane (#172): the API path draws the pointer path's
    // picture, and the golden is the same one.
    ("workspaces-new-remote", workspaces_new_remote),
    // The client's cursor (#167): a remote's press on a hull, and the same wall after its cursor faded.
    // A menu the keyboard is on (#164): the ring, drawn on the row Enter would act on.
    // Everything but the focused pane, and every workspace but this one (#166).
    ("close-all", close_all),
    ("menu-ring", menu_ring),
    ("cursor-hull", cursor_hull),
    ("cursor-two", cursor_two),
    ("stale-banner", stale_banner),
    ("cursor-idle", cursor_idle),
    // A workspace that is not on screen can be named (#154): the sheet is the title's, offered on a chip.
    ("workspaces-rename-hidden", workspaces_rename_hidden),
];

/// Look a scene up by the name `scripts/capture.sh` was given.
pub fn find(name: &str) -> Option<fn(&mut State)> {
    SCENES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, scene)| *scene)
}

/// Build a scene's state without a window, for a test that wants the same state a capture renders.
pub fn state_for(name: &str) -> State {
    let mut state = State::default();
    match find(name) {
        Some(scene) => scene(&mut state),
        None => eprintln!(
            "arcons-cc: no scene {name:?}; scenes: {}",
            names().join(", ")
        ),
    }
    // **The frame a capture gives a one-pane wall** (#172): `setup` seeds it, and this is the same rule, so a
    // test that asks a scene for its state asks for the wall the capture renders — not one without a frame.
    crate::ui::seed_single_pane_frame(&mut state);
    // **A scene with an intent script is the state its whole script reaches** (#172): a capture at `--at 2` is
    // after every step, so a test that asks a scene for its state asks for the end of the script — otherwise the
    // assertions would be about a wall the capture never shows.
    state.apply_due_intents(f64::INFINITY);
    state
}

pub fn names() -> Vec<&'static str> {
    SCENES.iter().map(|(name, _)| *name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A remote's press on a hull opens its card** (#167): the scene's three cursor intents reach the wall
    /// through `State::apply`, the press lands on the marker the drawing would put there, and the cursor is
    /// still visible a sixth of a second later.
    #[test]
    fn the_cursor_scene_presses_the_hull_it_points_at() {
        let state = state_for("cursor-hull");
        let focused = state.focused();
        assert_eq!(
            state.selected_in(focused),
            Some(CURSOR_UNIT),
            "the press did not select the hull under the cursor"
        );
        assert!(
            state.card_in(focused).is_some(),
            "and a selected hull has a card"
        );
        let cursor = state
            .cursors
            .values()
            .next()
            .copied()
            .expect("the scene placed a cursor");
        // The capture's clock: `scripts/capture.sh` renders every scene at `--at 2`, and that is the frame the
        // assertion is about. The scene moved the cursor at 1.94 s, so a sixth of a second before the capture.
        const CAPTURE_AT: f64 = 2.0;
        assert!(
            cursor.visible_at(CAPTURE_AT),
            "a cursor that moved {:.2} s before the capture is drawn (FADE {})",
            CAPTURE_AT - cursor.moved_at,
            crate::ui::Cursor::FADE
        );
    }

    /// **The faded one is the same wall with no pointer** (#167): the card the press opened is still there, and
    /// the cursor is not drawn.
    #[test]
    fn the_idle_cursor_scene_is_the_same_wall_after_the_fade() {
        let state = state_for("cursor-idle");
        let focused = state.focused();
        assert_eq!(
            state.selected_in(focused),
            Some(CURSOR_UNIT),
            "the press happened and nothing undid it"
        );
        let cursor = state
            .cursors
            .values()
            .next()
            .copied()
            .expect("the scene placed a cursor");
        const CAPTURE_AT: f64 = 2.0;
        assert!(
            !cursor.visible_at(CAPTURE_AT),
            "the cursor moved at {:.2} s and the capture is at {CAPTURE_AT} s: {:.2} s is the fade",
            cursor.moved_at,
            CAPTURE_AT - cursor.moved_at
        );
    }

    /// **A scene driven only by intents ends where its pointer twin ends** (#172): same workspaces, same panes in
    /// them, same focus, same name — and the same picture, which is what `fixtures/golden` compares.
    ///
    /// This is the state half of the claim. The pixel half is the capture, whose golden *is* the pointer's.
    #[test]
    fn the_intent_driven_twin_ends_where_the_pointer_twin_ends() {
        let pointer = state_for("workspaces-new");
        let remote = state_for("workspaces-new-remote");
        assert_eq!(
            remote.workspaces.len(),
            pointer.workspaces.len(),
            "the two paths left different numbers of workspaces on the wall"
        );
        assert_eq!(
            remote.active, pointer.active,
            "different workspace on screen"
        );
        assert_eq!(
            remote.focused(),
            pointer.focused(),
            "different pane has the keys"
        );
        for (index, (remote, pointer)) in remote
            .workspaces
            .iter()
            .zip(pointer.workspaces.iter())
            .enumerate()
        {
            assert_eq!(
                remote.panes.iter().map(|pane| pane.id).collect::<Vec<_>>(),
                pointer.panes.iter().map(|pane| pane.id).collect::<Vec<_>>(),
                "workspace {index} holds different panes on the two paths"
            );
            assert_eq!(
                remote.name, pointer.name,
                "workspace {index} is named differently"
            );
            assert_eq!(
                remote.layout.is_some(),
                pointer.layout.is_some(),
                "workspace {index} is empty on one path and not the other"
            );
        }
        assert!(
            remote.pending_intents.len() == remote.intents_applied,
            "the script did not run to its end: {} of {} steps",
            remote.intents_applied,
            remote.pending_intents.len()
        );
    }

    /// **A drop the script asks for is the landing the picture shows** (#219): `panes-drop-remote` is the `panes` wall
    /// with pane 1 landed on pane 2's top edge, so the three panes stand one above another and the pane that was
    /// dropped has the keys. The pixel half of the claim is the golden, which is `panes-drop`'s — the wall a hand
    /// reaches with the same gesture.
    #[test]
    fn the_drop_twin_lands_the_pane_on_the_edge_its_script_names() {
        let before = state_for("panes");
        let after = state_for("panes-drop-remote");
        assert_eq!(
            after.pane_ids(),
            before.pane_ids(),
            "a drop moves the panes it names; it mints none and drops none"
        );
        // The ids are the script's: `fixtures/intents/panes-drop-remote.json` says 1 and 2, so the wall has them.
        for id in [1_u32, 2] {
            assert!(
                after.pane(id).is_some(),
                "the intent script names pane {id} and the scene's wall has no such pane"
            );
        }
        let rect = |id: u32| {
            after
                .pane_rect(id)
                .unwrap_or_else(|| panic!("pane {id} has a rectangle"))
        };
        let (dropped, target) = (rect(1), rect(2));
        assert!(
            dropped.bottom() <= target.y,
            "pane 1 is at {dropped:?} and pane 2 at {target:?}: the script drops on the **top** edge, so the dropped \
             pane is above the one it landed on — a `Layout::apply` that split the wrong way is red here"
        );
        assert!(
            (dropped.w - target.w).abs() < 0.5,
            "the two panes are the same width ({} against {}): a re-tile splits the target's cell rather than \
             making a new column",
            dropped.w,
            target.w
        );
        assert_eq!(
            after.focused(),
            1,
            "the pane that was dropped has the keys, as it does when a hand lifts it"
        );
        assert!(
            !after.pending_intents.is_empty(),
            "the twin's script loaded no steps: `fixtures/intents/panes-drop-remote.json` is the drop this scene is"
        );
        assert!(
            after.pending_intents.len() == after.intents_applied,
            "the script did not run to its end: {} of {} steps — a step that does not parse is a capture of a wall \
             that never dropped anything",
            after.intents_applied,
            after.pending_intents.len()
        );
    }

    #[test]
    fn the_fixture_is_the_wire_shape_and_says_what_the_scenes_need() {
        let entries = fixture().expect("the fixture parses as the positions envelope");
        assert_eq!(entries.len(), 40, "the ticket asks for a 40-vessel picture");

        let silent = entries
            .iter()
            .filter(|hull| hull.position.is_none())
            .count();
        assert_eq!(silent, 1, "one hull has never reported (INV-02)");
        assert!(
            entries.iter().any(|hull| hull
                .position
                .as_ref()
                .is_some_and(|fix| fix.age_seconds > crate::config::STALE_AFTER.as_secs_f64())),
            "one fix is older than the stale threshold"
        );
        assert!(
            entries
                .iter()
                .any(|hull| hull.position.as_ref().is_some_and(|fix| fix.backfilled)),
            "one fix is backfilled (INV-03)"
        );
        assert!(
            entries.iter().any(|hull| hull
                .position
                .as_ref()
                .is_some_and(|fix| fix.course_deg.is_none())),
            "one fix has no course"
        );
    }

    /// **The newsroom scenes hold the pages the assertions read** (#136). The three scenes are the
    /// capture's inputs, so a fixture that moved or a scene that stopped applying its reply must fail
    /// here — in `cargo test`, without rendering anything.
    #[test]
    fn the_newsroom_scenes_hold_the_pages_the_assertions_read() {
        let feeds = |state: &crate::ui::State| -> Vec<crate::ui::newsroom::View> {
            state
                .panes()
                .iter()
                .filter_map(|pane| pane.news.clone())
                .collect()
        };

        let first = newsroom_page_fixture("newsroom-international-1.json")
            .expect("the international page 1 fixture");
        let second = newsroom_page_fixture("newsroom-international-2.json")
            .expect("the international page 2 fixture");
        let regional =
            newsroom_page_fixture("newsroom-regional-1.json").expect("the regional page 1 fixture");
        assert_eq!(first.rows.len(), 25, "the wall's page is 25 stories");
        assert_eq!(first.pagination.total_records, 128);
        assert_ne!(
            first.rows[0].title, second.rows[0].title,
            "page 2 must start with a different story, or the scene proves nothing about paging"
        );
        assert_ne!(first.rows[0].title, regional.rows[0].title);

        let newsroom = state_for("newsroom");
        let views = feeds(&newsroom);
        assert_eq!(views.len(), 1, "one feed beside the map");
        assert_eq!(views[0].scope, crate::data::types::NewsScope::International);
        assert_eq!(views[0].page, 1);
        assert_eq!(views[0].stories[0].title, first.rows[0].title);
        assert_eq!(
            newsroom.focused(),
            newsroom.pane_ids()[1],
            "the feed is focused"
        );
        assert_eq!(
            newsroom.picture.len(),
            40,
            "the map beside it is the wall's picture"
        );

        let page_2 = state_for("newsroom-page-2");
        let views = feeds(&page_2);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].page, 2, "the Next press moved the page");
        assert_eq!(
            views[0]
                .pagination
                .map(|pagination| pagination.current_page),
            Some(2),
            "and the footer says the page whose rows are on screen"
        );
        assert_eq!(views[0].stories[0].title, second.rows[0].title);

        let scopes = state_for("newsroom-scopes");
        let views = feeds(&scopes);
        assert_eq!(views.len(), 2, "two newsroom panes");
        assert!(
            views
                .iter()
                .any(|view| view.scope == crate::data::types::NewsScope::International),
            "one pane is on International"
        );
        let regional_view = views
            .iter()
            .find(|view| view.scope == crate::data::types::NewsScope::Regional)
            .expect("the other pane was pressed to Regional");
        assert_eq!(regional_view.stories[0].title, regional.rows[0].title);
        assert_eq!(
            scopes.picture.len(),
            0,
            "a wall of feeds draws no picture, so the header does not claim units it cannot show"
        );
    }

    /// **The two story scenes hold the detail the assertions read** (#137): a pressed row, three
    /// documents oldest first, and page 2 under a story so `back` has a page to return to. A fixture
    /// that stopped matching its list row — a changed title or `source_count` — fails here rather than
    /// in a capture a human has to look at.
    #[test]
    fn the_story_scenes_hold_the_detail_the_assertions_read() {
        let detail = newsroom_story_fixture("newsroom-story.json").expect("the story detail");
        let page = newsroom_page_fixture("newsroom-international-1.json").expect("page 1");
        let row = page
            .rows
            .iter()
            .find(|story| story.id == NEWSROOM_STORY)
            .expect("the pressed story is on page 1");
        assert_eq!(
            detail.story.id, row.id,
            "the detail is for the row the scene presses"
        );
        assert_eq!(detail.story.title, row.title);
        assert_eq!(
            detail.story.source_count, row.source_count,
            "the header and the list agree about how many outlets carried it"
        );
        assert_eq!(
            detail.articles.len() as u32,
            detail.story.source_count,
            "on the detail route `source_count` equals `articles.len()`"
        );
        assert!(
            detail.story.country.is_none(),
            "the pressed story has no country, which is the dash the capture asserts"
        );
        assert!(
            detail.articles.iter().any(|article| article.flagged),
            "one article is flagged, so `unclassified source` is drawn"
        );
        assert!(
            detail
                .articles
                .iter()
                .any(|article| article.tone == Some(0.0)),
            "one measured tone of 0.0 is drawn"
        );

        let state = state_for("newsroom-story");
        let view = state
            .panes()
            .iter()
            .find_map(|pane| pane.news.as_ref())
            .expect("the feed pane");
        assert_eq!(view.selected, Some(NEWSROOM_STORY));
        assert!(
            matches!(view.detail, Some(crate::ui::newsroom::Detail::Ready(ref ready)) if ready.articles.len() == 3),
            "the detail arrived through the reply path, got {:?}",
            view.detail
        );

        // The back scene: page 2, a story open, and the script's click is what closes it.
        let page_two = state_for("newsroom-story-back");
        let view = page_two
            .panes()
            .iter()
            .find_map(|pane| pane.news.as_ref())
            .expect("the feed pane");
        assert_eq!(view.page, 2, "the scene pressed Next before pressing a row");
        assert_eq!(view.selected, Some(NEWSROOM_STORY_PAGE_2));
        assert!(matches!(
            view.detail,
            Some(crate::ui::newsroom::Detail::Ready(_))
        ));
        let page_2_rows = newsroom_page_fixture("newsroom-international-2.json").expect("page 2");
        assert!(
            page_2_rows
                .rows
                .iter()
                .any(|story| story.id == NEWSROOM_STORY_PAGE_2),
            "the story the scene presses is on page 2"
        );
    }

    /// **The `pairing` scene draws the ticket's digits, and a matrix for them** (#270): the code comes from the
    /// scene's own clock, so `state_for` — the state a capture's assertion reads — and the capture itself agree on
    /// one code instead of one of them drawing a lottery. The matrix is the encoder's for the payload the digits
    /// and the scene's relay make.
    #[test]
    fn the_pairing_scene_draws_a_fixed_code_and_its_matrix() {
        let state = state_for("pairing");
        let pairing = state.pairing().expect("the scene opens a code on the wall");
        assert_eq!(
            pairing.digits(),
            PAIRING_CODE,
            "the pairing scene's digits must be its own clock's, or two renders draw two codes (INV-11)"
        );
        let text = crate::ui::pairing::payload(PAIRING_CODE, Some(PAIRING_RELAY))
            .expect("the scene configures a relay, so the payload exists");
        assert_eq!(
            pairing.qr(),
            crate::ui::pairing::Matrix::encode(&text).as_ref(),
            "the matrix on the wall is not the encoder's for `{text}` (#270)"
        );
        assert_eq!(
            pairing.qr().map(|matrix| matrix.size()),
            Some(37),
            "the realistic payload is a version 5 code: 37 modules a side"
        );
    }

    #[test]
    fn every_scene_is_named_and_can_be_built() {
        // `--list-scenes` prints these; a scene that panics on build is a capture that fails at
        // 2 a.m. with a backtrace instead of a picture.
        assert_eq!(
            names(),
            vec![
                "empty",
                "picture",
                "stale",
                "card-open",
                "manual",
                "manual-marker",
                "photo",
                "ghost",
                "panes",
                "panes-chrome",
                "panes-drag",
                // The only scene whose picture is made by an **input event** rather than by a call
                // (`fixtures/scripts/panes-pan.json`), so it is also the only witness a dropped
                // gesture has (#80).
                "panes-pan",
                // A pane dropped on another pane's edge (#219): the pointer's landing, and the same wall reached by
                // `pane.drop` alone — two scenes, one golden.
                "panes-drop",
                "panes-drop-remote",
                "panes-menu",
                "panes-gaps",
                // The gapped wall moved by a **pointer in the gutter**, so the gap is the handle and
                // not just the look (#114).
                "panes-gap-resize",
                "panes-named",
                "panes-max",
                "panes-cards",
                // Two panes at two zooms on the same hull: the symbol-to-picture latch is the pane's,
                // not the wall's (#115).
                "panes-range",
                // The operational layer (#110): two panes at two zooms on the same water, so a
                // placement drawn from the wall's camera is in the wrong place in one of them.
                "objects",
                // The per-pane filter (#112): the same water in two panes, one hiding a domain.
                "panes-filter",
                // The places, not the hulls (#109): one mark per located facility, with a card.
                "installations",
                "settings",
                // The one scene whose point is that something is **not** there: the sheet, after a press
                // outside it (#98).
                "settings-dismiss",
                // **A code on the wall, and the relay it carries** (#270): the digits, and the QR beside them.
                "pairing",
                "pane-menu",
                // The chain of command (#116): a tree pane beside a map pane.
                "pane-tree",
                // The tree is a canvas (#127): the whole forest fits a 320 pt pane, and a zoomed camera
                // puts a known post under a known point.
                "pane-tree-narrow",
                "pane-tree-zoom",
                // The canvas by a pointer: a drag on a post pans it.
                "pane-tree-pan",
                // The newsroom (#136): the feed beside a map, two panes on two scope tabs, and the same
                // pane after one Next press.
                "newsroom",
                "newsroom-scopes",
                "newsroom-page-2",
                // A story's provenance (#137): a row pressed, and the list returned to by `back`.
                "newsroom-story",
                "newsroom-story-back",
                // Workspaces (#138): the chips, the empty state, and a switch by a pointer.
                "workspaces",
                "workspaces-empty",
                "workspaces-switch",
                "workspaces-named",
                "workspaces-menu",
                "workspaces-close-menu",
                "workspaces-moved",
                "workspaces-new",
                "workspaces-close",
                "workspaces-new-remote",
                "close-all",
                "menu-ring",
                "cursor-hull",
                "cursor-two",
                "stale-banner",
                "cursor-idle",
                "workspaces-rename-hidden"
            ]
        );
        for name in names() {
            let state = state_for(name);
            if name == "empty" {
                assert!(state.picture.is_empty());
                continue;
            }
            // **Any pane, in any workspace** (#138): `workspaces-empty` has no map pane *on screen* and
            // still loads the picture, because workspace 1 behind it holds the map panes that use it.
            if !state
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.panes.iter())
                .any(|pane| pane.content.is_map())
            {
                // A wall of feeds has no picture: nothing in it projects, so loading the fixture would
                // be a picture nothing draws — and the header would claim 40 units the wall cannot show.
                assert!(
                    state.picture.is_empty(),
                    "{name} has no map pane and must not load a picture"
                );
                continue;
            }
            assert_eq!(state.picture.len(), 40, "{name} loads the fixture");
        }
        let card = state_for("card-open");
        let focused = card.focused();
        assert_eq!(
            card.selected_in(focused),
            Some(CARD_UNIT),
            "the card scene has a card"
        );
        assert!(card.card_in(focused).is_some());

        // Multi View's witness: one pane per entry in `PANES`, at that entry's zoom, and the focus on
        // the one the constant names.
        let panes = state_for("panes");
        assert_eq!(panes.pane_count(), PANES.len(), "one pane per camera");
        for (index, (id_unit, zoom)) in PANES.iter().enumerate() {
            let id = panes.pane_ids()[index];
            let pane = panes.pane(id).expect("the scene's pane");
            assert_eq!(pane.camera.zoom, *zoom, "pane {index} is at its own zoom");
            let hull = panes
                .picture
                .units()
                .iter()
                .find(|unit| unit.unit.id_unit == *id_unit)
                .and_then(|unit| unit.drawn(panes.now()))
                .expect("the hull the pane is centred on");
            assert!(
                (pane.camera.center.0 - hull.lat).abs() < 1e-9
                    && (pane.camera.center.1 - hull.lon).abs() < 1e-9,
                "pane {index} is centred on its own hull"
            );
        }
        assert_eq!(
            panes.focused(),
            panes.pane_ids()[PANES_FOCUSED],
            "the focus is on the pane the constant names"
        );

        // The range witness (#115): one hull, two panes, one of each representation — and the decoded
        // bytes are the wall's, so a pane that switches representation is the latch and nothing else.
        let range = state_for("panes-range");
        assert_eq!(range.pane_count(), 2, "a pane for each representation");
        let focused = range.focused();
        let focused_pane = range.pane(focused).expect("the focused pane");
        assert_eq!(
            focused_pane.view.range,
            crate::units::mark::Range::Picture,
            "the focused pane is zoomed into the hull's picture"
        );
        assert!(
            range
                .panes()
                .iter()
                .filter(|pane| pane.id != focused)
                .all(|pane| pane.view.range == crate::units::mark::Range::Symbol),
            "the neighbour at chart zoom is in symbol range"
        );
        assert!(
            range
                .pictures
                .get(&PHOTO_UNIT)
                .is_some_and(|image| image.is_ready()),
            "the picture is decoded for the wall, so the neighbour could draw it too"
        );

        // The operational layer (#110): the manifest is cached by code, the three recorded marks are
        // loaded through the reply path, and the artwork is decoded before the first frame. One mark
        // is unlabelled, which the capture proves draws no plate.
        let objects = state_for("objects");
        assert_eq!(objects.manifest.len(), 56, "the whole recorded manifest");
        assert_eq!(objects.placements.len(), 3, "the recorded operational map");
        let labelled = objects
            .placements
            .iter()
            .filter(|mark| mark.label.as_deref().is_some_and(|label| !label.is_empty()))
            .count();
        assert_eq!(labelled, 2, "a buoy and a cone carry labels");
        assert!(
            objects
                .placements
                .iter()
                .any(|mark| mark.id == OBJECTS_UNLABELLED && mark.label.as_deref() == Some("")),
            "the recorded empty label is the unlabelled mark, not a plate"
        );
        assert_eq!(
            objects.assets.len(),
            3,
            "one decoded handle per placed symbol"
        );
        assert!(
            objects.assets.values().all(|asset| asset.is_ready()),
            "the artwork is decoded before the first frame (INV-11)"
        );
        assert_eq!(objects.pane_count(), 2, "two panes at two zooms");
        for (pane, zoom) in objects
            .panes()
            .iter()
            .zip([OBJECTS_ZOOMS.0, OBJECTS_ZOOMS.1])
        {
            assert_eq!(pane.camera.zoom, zoom, "each pane holds its own zoom");
            assert!(
                (pane.camera.center.0 - OBJECTS_CENTRE.0).abs() < 1e-9
                    && (pane.camera.center.1 - OBJECTS_CENTRE.1).abs() < 1e-9,
                "the same water, got {:?}",
                pane.camera.center
            );
        }

        // The per-pane filter (#112): two panes on the same water at the same zoom, the first hiding
        // the buoy's domain. The vocabularies came through the reply path, so the panel is the wire's
        // rows; the panel is open on the pane that was filtered.
        let filtered = state_for("panes-filter");
        assert_eq!(filtered.pane_count(), 2, "two panes on one water");
        let first = filtered.pane_rects()[0].0;
        let second = filtered.pane_rects()[1].0;
        let buoy = filtered
            .placements
            .iter()
            .find(|placement| placement.id == OBJECTS_BUOY)
            .expect("the recorded buoy");
        let domain = buoy.symbol.category.domain.id;
        let category = buoy.symbol.category.id;
        assert!(
            filtered
                .pane(first)
                .expect("the first pane")
                .view
                .filter
                .hides_object_in(domain, category),
            "the first pane hides the buoy's domain"
        );
        assert_eq!(
            filtered.pane(second).expect("the second pane").view.filter,
            crate::ui::Filter::default(),
            "the second pane hides nothing: the filter is the pane's"
        );
        assert_eq!(
            filtered.filtering(),
            Some(first),
            "the panel is open on the filtered pane"
        );
        assert!(
            filtered.facets.is_some(),
            "the facets came through the reply path"
        );
        assert_eq!(
            filtered.installation_types.len(),
            5,
            "the recorded facility vocabulary"
        );
        assert!(
            filtered.installations.is_empty(),
            "the recorded installation list is empty, which is a complete answer"
        );
        let rows = crate::ui::filter::rows(
            &filtered.pane(first).expect("pane").view.filter,
            filtered.facets.as_ref(),
            &filtered.installation_types,
            &filtered.installations,
        );
        assert!(
            rows.len() > 12,
            "the panel lists the layers and both vocabularies, got {} rows",
            rows.len()
        );
        assert_eq!(
            crate::tokens::filter_size(rows.len()).1,
            crate::tokens::FILTER_MAX_H,
            "this vocabulary is taller than the panel, so it scrolls inside its maximum"
        );
        for pane in filtered.panes() {
            assert_eq!(
                pane.camera.zoom, PANES_FILTER_ZOOM,
                "one zoom in both panes"
            );
        }

        // **The places, not the hulls** (#109): four facilities in the cache, one of them unlocated,
        // three marks per pane, and the base's card in the focused pane only. Two panes at two zooms,
        // so a mark drawn from the wall's camera is out in the neighbour.
        let facilities = state_for("installations");
        assert_eq!(facilities.installations.len(), 4, "the scene's facilities");
        assert_eq!(
            facilities.installation_types.len(),
            5,
            "the recorded facility vocabulary"
        );
        assert!(
            facilities
                .installations
                .iter()
                .any(|row| row.coordinates().is_none()),
            "one row has no position, which is a real state and not a mark"
        );
        assert_eq!(facilities.pane_count(), 2, "two zooms on one water");
        let located = facilities
            .installations
            .iter()
            .filter(|row| row.coordinates().is_some())
            .count();
        for (id, rect) in facilities.pane_rects() {
            let pane = facilities.pane(id).expect("the pane");
            let frame = crate::ui::view::synthetic_frame(pane.camera, rect, 1.0);
            let placed = crate::ui::installations::place(
                &facilities.installations,
                &facilities.installation_types,
                &facilities.manifest,
                &frame,
                &pane.view.filter,
            );
            assert_eq!(
                placed.len(),
                located,
                "one mark per located facility in pane {id}"
            );
            assert!(
                placed.iter().all(|mark| mark.x != 0.0 || mark.y != 0.0),
                "no facility is drawn at the origin"
            );
        }
        let first = facilities.focused();
        let second = facilities
            .pane_rects()
            .into_iter()
            .map(|(id, _)| id)
            .find(|id| *id != first)
            .expect("a neighbour");
        assert_eq!(
            facilities.installation_in(first),
            Some(INSTALLATIONS_BASE),
            "the scene selects the base in the focused pane"
        );
        assert_eq!(
            facilities.installation_in(second),
            None,
            "and no facility in its neighbour"
        );

        // The chain of command (#116): a tree pane beside a map pane, one structure's forest under the
        // supreme command. The forest is a forest — two roots — and the supreme command is vacant on
        // this deployment, which draws its post and no invented name.
        let command = state_for("pane-tree");
        assert_eq!(command.pane_count(), 2, "a tree pane beside a map pane");
        let ids = command.pane_ids();
        let tree = ids[1];
        assert!(
            matches!(
                command.pane(tree).map(|pane| &pane.content),
                Some(crate::verb::PaneContent::Tree {
                    organisation: Some(TREE_ORGANISATION)
                })
            ),
            "the second pane is the chain of command"
        );
        assert!(
            command
                .pane(ids[0])
                .is_some_and(|pane| pane.content.is_map()),
            "the first pane is still the map"
        );
        assert_eq!(command.focused(), tree, "the new pane has the keys");
        let detail = command
            .organisation_trees
            .get(&TREE_ORGANISATION)
            .expect("the structure was read through the reply path");
        assert_eq!(detail.nodes.len(), 2, "the derived fixture is a forest");
        let post = command.tni_command.as_ref().expect("the supreme command");
        assert!(
            post.commander.is_none(),
            "INV-01: the recorded post is vacant, and the scene invents nobody"
        );
        let drawn = crate::ui::tree::tree_for(&command, tree).expect("the pane draws a tree");
        assert_eq!(
            drawn.nodes.len(),
            8,
            "seven recorded posts and the supreme command above them"
        );
        assert_eq!(
            drawn.links.len(),
            7,
            "one connector per parent-to-child run"
        );

        // **The tree pane is a canvas** (#127). Narrow: the camera is untouched, so the pane fits the
        // whole forest — every post inside the pane's own rectangle, which is the operator's ask. The
        // recorded forest is 784 pt wide, so the fit has to shrink it into a 320 pt pane.
        let narrow = state_for("pane-tree-narrow");
        let narrow_tree = narrow
            .pane_rects()
            .into_iter()
            .find(|(id, _)| narrow.pane(*id).is_some_and(|pane| !pane.content.is_map()))
            .expect("the narrow scene has a tree pane");
        let narrow_rect = narrow_tree.1;
        assert!(
            (narrow_rect.w - 320.0).abs() < 0.5,
            "the narrow pane is a quarter of the window, got {}",
            narrow_rect.w
        );
        let narrow_drawn = crate::ui::tree::tree_for(&narrow, narrow_tree.0).expect("the tree");
        let narrow_camera = crate::ui::tree::camera_for(
            narrow.pane(narrow_tree.0).expect("the pane"),
            &narrow_drawn,
            narrow_rect,
        );
        assert!(
            !narrow_camera.touched,
            "no hand has taken the narrow camera"
        );
        assert!(
            narrow_camera.zoom < 1.0,
            "the fit shrinks a 784 pt forest into a 320 pt pane, got {}",
            narrow_camera.zoom
        );
        assert!(
            (narrow_camera.zoom - crate::tokens::TREE_ZOOM_MIN).abs() > 1e-6,
            "the fit is inside the token range, not clamped at its floor: {narrow_camera:?}"
        );
        for node in &narrow_drawn.nodes {
            let (x, y) = crate::ui::view::tree_point(&narrow_camera, (node.rect.x, node.rect.y));
            let (w, h) = (
                node.rect.w * narrow_camera.zoom,
                node.rect.h * narrow_camera.zoom,
            );
            assert!(
                x >= -0.5
                    && y >= -0.5
                    && x + w <= narrow_rect.w + 0.5
                    && y + h <= narrow_rect.h + 0.5,
                "post {} is outside the narrow pane at ({x}, {y}, {w}, {h}) of {}×{} — narrowing the pane \
                 cut the tree, which is the behaviour this scene refuses",
                node.id,
                narrow_rect.w,
                narrow_rect.h
            );
        }

        // Zoomed: a hand has taken the camera, and the known post's centre is at the known point. The
        // zoom is large enough that not every post is on screen, which is what makes it a zoom and not
        // another fit.
        let zoomed = state_for("pane-tree-zoom");
        let zoomed_tree = zoomed
            .pane_rects()
            .into_iter()
            .find(|(id, _)| zoomed.pane(*id).is_some_and(|pane| !pane.content.is_map()))
            .expect("the zoomed scene has a tree pane");
        let zoomed_camera = zoomed
            .pane(zoomed_tree.0)
            .and_then(|pane| pane.tree)
            .expect("the zoomed pane has a camera");
        assert!(zoomed_camera.touched, "a hand has taken the zoomed camera");
        assert_eq!(zoomed_camera.zoom, TREE_ZOOM_IN);
        let zoomed_drawn = crate::ui::tree::tree_for(&zoomed, zoomed_tree.0).expect("the tree");
        let known = zoomed_drawn
            .nodes
            .iter()
            .find(|node| node.id == TREE_ZOOM_NODE)
            .expect("the known post");
        let (x, y) = crate::ui::view::tree_point(
            &zoomed_camera,
            (
                known.rect.x + known.rect.w / 2.0,
                known.rect.y + known.rect.h / 2.0,
            ),
        );
        assert!(
            (x - TREE_ZOOM_AT.0).abs() < 0.01 && (y - TREE_ZOOM_AT.1).abs() < 0.01,
            "the known post is at the known point, got ({x}, {y})"
        );
        let on_screen = zoomed_drawn
            .nodes
            .iter()
            .filter(|node| {
                let (x, y) =
                    crate::ui::view::tree_point(&zoomed_camera, (node.rect.x, node.rect.y));
                x + node.rect.w * zoomed_camera.zoom >= 0.0
                    && y + node.rect.h * zoomed_camera.zoom >= 0.0
                    && x <= zoomed_tree.1.w
                    && y <= zoomed_tree.1.h
            })
            .count();
        assert!(
            on_screen < zoomed_drawn.nodes.len(),
            "a zoom of {TREE_ZOOM_IN} leaves posts outside the pane: {on_screen} of {} on screen",
            zoomed_drawn.nodes.len()
        );
    }

    #[test]
    fn a_scene_reads_no_clock_and_no_network() {
        // Ages come from the fixture's own `age_seconds`, so two builds of the same state agree.
        let first = state_for("picture");
        let second = state_for("picture");
        let ages = |state: &State| -> Vec<String> {
            state
                .picture
                .units()
                .iter()
                .map(|unit| format!("{:?}", unit.age_at_receipt))
                .collect()
        };
        assert_eq!(
            ages(&first),
            ages(&second),
            "INV-11: a scene has no wall clock in it"
        );
    }
}
