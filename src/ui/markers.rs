//! The marker layer: one element per hull that has a fix, placed where the map's own projection puts
//! it.
//!
//! **Projection parity is by construction** (`INV-04`): the layer takes the [`Rendered`] frame the map
//! thread published — its camera and its size — and calls `Rendered::project`. There is no second
//! lat/lon → pixel conversion in the crate, and the test that proves it lives next to the projection.
//!
//! The rules the drawing keeps:
//!
//! - **No fix, no marker.** A hull that has never reported is in the picture and not on the map. There
//!   is no marker at latitude 0 unless a fix really is there (`INV-02`).
//! - **`backfilled` is history**, drawn as a hollow mark — never the "here now" glyph (`INV-03`).
//! - **Absence renders nothing.** No `course_deg` means no heading tick: a hull with no course does
//!   not point north (`INV-01`). The ring's radius follows `accuracy_m` only when it was measured.
//! - **Every marker has a 24 pt target** even when the glyph is 12, because a touch target is a
//!   decision about fingers, not about the size of the symbol.
//!
//! MIL-STD-2525 symbology is a later ticket; [`glyph`] is the seam it will land behind.

use std::time::Instant;

use rune::{El, el};

use crate::map::geometry::Rendered;
use crate::tokens;
use crate::units::{Glyph, Pos, UnitView};

/// The symbol's side, in points. In `tokens` with every other size, not here.
pub const GLYPH: f32 = tokens::SYMBOL;
/// The hit target's side, in points: at least 24, whatever the glyph is.
pub const TARGET: f32 = tokens::MARKER_TARGET;

/// One marker's placement: where its centre goes, in the frame's own pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id_unit: i64,
    pub x: f64,
    pub y: f64,
    pub glyph: Glyph,
    pub course_deg: Option<f64>,
    pub accuracy_m: Option<f64>,
    /// The latitude the marker is drawn at, for the ground resolution the accuracy ring needs.
    pub lat: f64,
    /// The zoom of the frame it is drawn on.
    pub zoom: f64,
    /// Symbol or picture, and the picture's size and rotation when it is one (`units::mark`).
    pub mark: crate::units::mark::Mark,
    /// **A person entered this fix** (#288): the marker wears a provenance dot.
    pub manual: bool,
    /// One sentence for assistive technology: the hull, and when relayed, who asserted it for whom.
    pub label: String,
}

/// Project every hull that has a fix, and nothing else.
///
/// Pure, so the placement can be asserted without a window: the test that no marker exists for a
/// silent hull asks this function, and the test that a marker lands on its projection asks it too.
///
/// **The pane's filter is the placement's, not the layer's caller's** (#112): a pane that hides the live
/// feed's layer gets no markers from this function, so there is no second place where "hulls are off"
/// could be forgotten and no `if` inside the element builder.
pub fn place(
    picture: &crate::units::Picture,
    frame: &Rendered,
    filter: &crate::ui::filter::Filter,
    now: Instant,
    stale_after: std::time::Duration,
    range: crate::units::mark::Range,
    sizes: &dyn Fn(i64) -> Option<crate::units::mark::Size>,
) -> Vec<Placed> {
    if filter.hides_hulls() {
        return Vec::new();
    }
    picture
        .units()
        .iter()
        .filter_map(|unit| place_one(unit, frame, now, stale_after, range, sizes))
        .collect()
}

fn place_one(
    unit: &UnitView,
    frame: &Rendered,
    now: Instant,
    stale_after: std::time::Duration,
    range: crate::units::mark::Range,
    sizes: &dyn Fn(i64) -> Option<crate::units::mark::Size>,
) -> Option<Placed> {
    let glyph = unit.glyph_with(now, stale_after)?;
    let drawn: Pos = unit.drawn(now)?;
    let (x, y) = frame.project(drawn.lat, drawn.lon);
    let label = if unit.manual {
        let by = unit
            .reported_by
            .as_ref()
            .map_or("hand", |actor| actor.name.as_str());
        let for_ = unit
            .reported_for
            .as_ref()
            .map_or("the vessel", |actor| actor.name.as_str());
        format!("{}, reported by {by} for {for_}", unit.unit.name)
    } else {
        unit.unit.name.clone()
    };
    Some(Placed {
        id_unit: unit.unit.id_unit,
        x,
        y,
        glyph,
        course_deg: unit.course_deg,
        accuracy_m: unit.accuracy_m,
        lat: drawn.lat,
        zoom: frame.camera.zoom,
        mark: crate::units::mark::mark(range, unit, frame, sizes(unit.unit.id_unit))?,
        manual: unit.manual,
        label,
    })
}

/// One hull's predicted position, in the frame's own pixels.
///
/// A ghost carries no hit target, provenance, course or accuracy: it is a **Derived** position
/// (`INV-13`), and the only thing it borrows from its hull is the mark it is drawn as. It is never
/// handed to `layer`'s press handler.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedGhost {
    pub id_unit: i64,
    pub x: f64,
    pub y: f64,
    /// The hull's own mark — its symbol or its picture, at its own size and rotation.
    pub mark: crate::units::mark::Mark,
    /// Words for what this is, for assistive technology: a prediction is not the fix.
    pub label: String,
}

/// Project one ghost per hull that has a right to one, in this pane's frame.
///
/// Everything that would disqualify a hull is asked of the prediction itself (no fix, no measured
/// speed or course, a backfilled fix, `INV-01`/`02`/`03`/`13`), so there is no second list of
/// exceptions here. The pane's filter is the placement's, as it is for real markers (#112).
pub fn place_ghosts(
    picture: &crate::units::Picture,
    frame: &Rendered,
    filter: &crate::ui::filter::Filter,
    stale_after: std::time::Duration,
    range: crate::units::mark::Range,
    sizes: &dyn Fn(i64) -> Option<crate::units::mark::Size>,
) -> Vec<PlacedGhost> {
    if filter.hides_hulls() {
        return Vec::new();
    }
    picture
        .units()
        .iter()
        .filter_map(|unit| {
            let at = crate::units::prediction::at(unit, stale_after)?;
            let predicted = crate::units::prediction::predict(unit, at)?;
            let (x, y) = frame.project(predicted.lat, predicted.lon);
            // **A ghost on top of its fix is not drawn** (INV-12). Compare against the fix's own
            // projection, not a drawn interpolation: the fix is a fact this pane's frame can
            // project, while a glide is local state a viewer rebuilding a scene cannot reproduce.
            let fix = unit.position?;
            let (fx, fy) = frame.project(fix.lat, fix.lon);
            let apart = ((x - fx).powi(2) + (y - fy).powi(2)).sqrt();
            if apart < f64::from(tokens::GHOST_MIN_PX) {
                return None;
            }
            Some(PlacedGhost {
                id_unit: unit.unit.id_unit,
                x,
                y,
                mark: crate::units::mark::mark(range, unit, frame, sizes(unit.unit.id_unit))?,
                label: format!("predicted position of {}", unit.unit.name),
            })
        })
        .collect()
}

/// The marker layer, sized to the frame and drawn above it.
///
/// `scale` converts the frame's device pixels into the points Rune lays out in: the frame is rendered
/// at device resolution so its labels are sharp, and a marker placed in device pixels on a 2× panel
/// would sit at twice its coordinate.
pub fn layer(
    placed: &[Placed],
    frame: &Rendered,
    scale: f32,
    pictures: &Pictures,
    pane: crate::verb::ViewId,
) -> El {
    let scale = if scale > 0.0 { f64::from(scale) } else { 1.0 };
    let mut layer = el()
        .key("markers")
        .w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .size(
            frame.width as f32 / scale as f32,
            frame.height as f32 / scale as f32,
        );
    for marker in placed {
        layer = layer.child(glyph(marker, scale, pictures, pane));
    }
    layer
}

/// Where the pictures come from: one **decoded** handle per hull, owned by the state.
///
/// The state asks the cache once, when a hull's bytes arrive (`State::offer_picture`), and keeps the
/// handle. Asking here instead — per marker per frame — both re-ran the decode (the cache keeps a weak
/// entry per content hash, so a dropped handle expires it) and left `poll` unable to tell when a decode
/// finished, which is how a wall ended up drawing symbols over fetched photographs (`#51`).
pub struct Pictures<'a> {
    pub images: &'a std::collections::HashMap<i64, rune::Image>,
}

impl Pictures<'_> {
    /// A hull's picture, if one is named and the cache has finished decoding it.
    ///
    /// **Not ready is not a failure**: a picture that has not arrived draws the symbol, because a hull
    /// that vanishes while its photograph downloads is worse than a hull drawn as what it is.
    pub(crate) fn ready(&self, id_unit: i64) -> Option<rune::Image> {
        self.images
            .get(&id_unit)
            .filter(|image| image.is_ready())
            .cloned()
    }
}

/// The mark a hull earns: its picture when the range is close enough and one is ready, else its symbol.
fn glyph(marker: &Placed, scale: f64, pictures: &Pictures, pane: crate::verb::ViewId) -> El {
    let accuracy = accuracy_ring(marker);
    let mark = match marker.mark {
        crate::units::mark::Mark::Picture {
            length_pt,
            beam_pt,
            rotation,
            ..
        } => match pictures.ready(marker.id_unit) {
            Some(image) => {
                // The picture is sized from length and beam and turned about its centre: a hull drawn
                // at the wrong size is a wrong measurement, and one turned about its corner drifts off
                // its own position.
                let picture = el()
                    .key(format!("marker-{pane}-{}", marker.id_unit))
                    .size(length_pt, beam_pt)
                    .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
                    // `rotation` is already `course − IMAGE_BOW_DEGREES`: the picture's stored bow is
                    // east, so the turn belongs to `units::mark` and nothing here has a default (#63).
                    .rotate(rotation.to_radians());
                let id_unit = marker.id_unit;
                let mut target = el()
                    .key(format!("hit-{pane}-{id_unit}"))
                    .absolute(
                        (marker.x / scale) as f32 - TARGET / 2.0,
                        (marker.y / scale) as f32 - TARGET / 2.0,
                    )
                    .size(TARGET.max(length_pt), TARGET.max(beam_pt))
                    .center()
                    .role("button")
                    .label(marker.label.clone())
                    .on_press(move |state: &mut crate::ui::State| state.press_marker(pane, id_unit))
                    .child(picture);
                if let Some(ring) = accuracy {
                    target = target.child(ring);
                }
                if marker.manual {
                    target = target.child(provenance_dot(TARGET.max(length_pt)));
                }
                // No heading tick: the picture's own rotation is its heading.
                return target;
            }
            None => crate::ui::symbol::mark(marker.id_unit, marker.glyph, GLYPH, pane),
        },
        crate::units::mark::Mark::Symbol => {
            crate::ui::symbol::mark(marker.id_unit, marker.glyph, GLYPH, pane)
        }
    };
    let symbol = mark;

    let id_unit = marker.id_unit;
    let mut target = el()
        .key(format!("hit-{pane}-{id_unit}"))
        .absolute(
            (marker.x / scale) as f32 - TARGET / 2.0,
            (marker.y / scale) as f32 - TARGET / 2.0,
        )
        .size(TARGET, TARGET)
        .center()
        .role("button")
        .label(marker.label.clone())
        // A press on a marker selects its hull. One card at a time, always (`INV-10`): selecting
        // replaces the selection, it does not add to it.
        .on_press(move |state: &mut crate::ui::State| state.press_marker(pane, id_unit))
        .child(symbol);
    if let Some(ring) = accuracy {
        target = target.child(ring);
    }
    if let Some(course) = marker.course_deg {
        target = target.child(heading(marker, course, scale));
    }
    if marker.manual {
        target = target.child(provenance_dot(TARGET));
    }
    target
}

/// A ring whose radius is the reported accuracy, when it was measured.
///
/// `accuracy_m` is metres, the frame is pixels, and `meters_per_pixel` is the only conversion between
/// them. An absent accuracy draws no ring: a default radius would claim a precision nobody stated.
fn accuracy_ring(marker: &Placed) -> Option<El> {
    let metres = marker.accuracy_m?;
    if metres <= 0.0 {
        return None;
    }
    // The ground resolution at this frame's camera and the marker's own latitude.
    let mpp = crate::map::geometry::meters_per_pixel(marker.lat, marker.zoom);
    let radius_px = (metres / mpp) as f32;
    // Below the glyph it is invisible; above a quarter of the viewport it is noise rather than
    // information, and drawing it would swamp the map.
    if !(GLYPH..=TARGET * 8.0).contains(&radius_px) {
        return None;
    }
    Some(
        el().size(radius_px * 2.0, radius_px * 2.0)
            .radius(radius_px)
            .border(tokens::HAIRLINE, tokens::hairline()),
    )
}

/// A small tick pointing along the measured course.
///
/// Absent course, no tick: a hull whose heading nobody measured does not point north.
fn heading(marker: &Placed, course_deg: f64, scale: f64) -> El {
    let radians = course_deg.to_radians();
    // Screen y grows downward and a bearing is measured clockwise from north.
    let reach = (GLYPH / 2.0 + 4.0) as f64;
    let dx = radians.sin() * reach;
    let dy = -radians.cos() * reach;
    let half = tokens::HEADING_TICK / 2.0;
    el().absolute(
        (marker.x / scale) as f32 + dx as f32 - half,
        (marker.y / scale) as f32 + dy as f32 - half,
    )
    .size(tokens::HEADING_TICK, tokens::HEADING_TICK)
    .radius(half)
    .fill(tokens::accent())
}

/// A small dot at the marker's top-right: **a person entered this fix** (#288).
///
/// It qualifies the mark rather than replacing it: the live/stale/history glyph still says *when*, and
/// this says *who*. The words are in [`Placed::label`] and on the hull's card.
fn provenance_dot(target_pt: f32) -> El {
    let half = tokens::PROVENANCE_DOT / 2.0;
    // **Local to the marker's hit target, and outside the frame's top-right lobe**: the same accent inside
    // the quatrefoil disappears into it. A hollow ring, not a filled dot, so it cannot be mistaken for the
    // course tick.
    let center = target_pt / 2.0;
    let reach = GLYPH / 2.0 + 2.0 + half;
    el().absolute(center + reach - half, center - reach - half)
        .size(tokens::PROVENANCE_DOT, tokens::PROVENANCE_DOT)
        .radius(half)
        .border(tokens::HAIRLINE, tokens::accent())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::types::{FeedActor, FeedFix, FeedPosition};
    use crate::map::geometry::Camera;
    use crate::units::Picture;
    use chrono::{TimeZone, Utc};

    fn frame() -> Rendered {
        Rendered {
            camera: Camera::new((-6.108, 106.910), 11.0),
            width: 1280,
            height: 720,
        }
    }

    fn fix(lat: f64, lon: f64, age: f64, backfilled: bool) -> FeedFix {
        FeedFix {
            latitude: lat,
            longitude: lon,
            speed_kn: None,
            speed_ms: None,
            course_deg: None,
            accuracy_m: None,
            recorded_at: Utc.with_ymd_and_hms(2026, 11, 6, 12, 0, 0).unwrap(),
            received_at: Utc.with_ymd_and_hms(2026, 11, 6, 12, 0, 0).unwrap(),
            age_seconds: age,
            backfilled,
            manual: None,
            reported_by: None,
            reported_for: None,
        }
    }

    fn entry(id: i64, position: Option<FeedFix>) -> FeedPosition {
        FeedPosition {
            id_unit: id,
            name: format!("KRI {id}"),
            hull_number: None,
            position,
        }
    }

    #[test]
    fn a_hull_without_a_fix_is_not_placed_on_the_map() {
        // INV-02: the hull is in the picture, and there is no marker — not at (0,0), not anywhere.
        let mut picture = Picture::default();
        picture.replace_from_feed(&[entry(1, None), entry(8, Some(fix(-6.1, 106.9, 5.0, false)))]);
        let placed = place(
            &picture,
            &frame(),
            &crate::ui::filter::Filter::default(),
            Instant::now(),
            crate::config::STALE_AFTER,
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert_eq!(
            placed.len(),
            1,
            "one hull has a fix, so one marker exists: {placed:?}"
        );
        assert_eq!(placed[0].id_unit, 8);
        assert!(
            placed.iter().all(|marker| marker.id_unit != 1),
            "INV-02: the silent hull must have no marker, and certainly none at the origin"
        );
    }

    /// **A pane that hides the live feed's layer gets no markers** (#112). The layer switch is the
    /// placement function's question, so nothing downstream has a second chance to draw one.
    #[test]
    fn a_hidden_hull_layer_places_nothing() {
        let mut picture = Picture::default();
        picture.replace_from_feed(&[entry(8, Some(fix(-6.1, 106.9, 5.0, false)))]);
        let filter = crate::ui::filter::Filter {
            hulls: true,
            ..crate::ui::filter::Filter::default()
        };
        let placed = place(
            &picture,
            &frame(),
            &filter,
            Instant::now(),
            crate::config::STALE_AFTER,
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert!(
            placed.is_empty(),
            "the hulls layer is off, so this pane draws no markers: {placed:?}"
        );
    }

    #[test]
    fn a_marker_lands_exactly_where_the_map_projects_its_fix() {
        // INV-04 seen from the drawing side: the placement is the frame's own projection, within a
        // pixel, for a marker that is not at the frame's centre.
        let frame = frame();
        let mut picture = Picture::default();
        picture.replace_from_feed(&[entry(8, Some(fix(-6.05, 106.95, 5.0, false)))]);
        let placed = place(
            &picture,
            &frame,
            &crate::ui::filter::Filter::default(),
            Instant::now(),
            crate::config::STALE_AFTER,
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert_eq!(placed.len(), 1);
        let (x, y) = frame.project(-6.05, 106.95);
        assert!(
            (placed[0].x - x).abs() <= 1.0 && (placed[0].y - y).abs() <= 1.0,
            "marker at ({}, {}) vs projection ({x}, {y})",
            placed[0].x,
            placed[0].y
        );
        assert!(
            x > 640.0 && y < 360.0,
            "the fixture is off-centre, so the test is not trivially true"
        );
    }

    #[test]
    fn the_three_states_are_three_different_glyphs() {
        let mut picture = Picture::default();
        picture.replace_from_feed(&[
            entry(1, Some(fix(-6.10, 106.90, 2.0, false))),
            entry(2, Some(fix(-6.11, 106.91, 6.0 * 3600.0, false))),
            entry(3, Some(fix(-6.12, 106.92, 1.0, true))),
        ]);
        let placed = place(
            &picture,
            &frame(),
            &crate::ui::filter::Filter::default(),
            Instant::now(),
            crate::config::STALE_AFTER,
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        let glyph = |id: i64| {
            placed
                .iter()
                .find(|marker| marker.id_unit == id)
                .map(|marker| marker.glyph)
        };
        assert_eq!(glyph(1), Some(Glyph::Live));
        assert_eq!(
            glyph(2),
            Some(Glyph::Stale),
            "six hours old is stale, whatever else it is"
        );
        assert_eq!(
            glyph(3),
            Some(Glyph::History),
            "INV-03: backfilled is history even at one second old"
        );
    }

    #[test]
    fn an_absent_course_draws_no_heading_and_an_absent_accuracy_no_ring() {
        // INV-01 on the drawing side: nothing is invented for a measurement nobody took.
        let mut picture = Picture::default();
        picture.replace_from_feed(&[entry(8, Some(fix(-6.1, 106.9, 5.0, false)))]);
        let placed = place(
            &picture,
            &frame(),
            &crate::ui::filter::Filter::default(),
            Instant::now(),
            crate::config::STALE_AFTER,
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert_eq!(
            placed[0].course_deg, None,
            "INV-01: no course, no arrow — and certainly not north"
        );
        assert_eq!(placed[0].accuracy_m, None, "INV-01: no accuracy, no ring");
    }

    #[test]
    fn a_relayed_fix_carries_a_worded_label_and_the_manual_flag() {
        let mut picture = Picture::default();
        let mut manual = fix(-6.1, 106.9, 5.0, false);
        manual.manual = Some(true);
        manual.reported_by = Some(FeedActor {
            id: 7,
            name: "Operator Sari".into(),
            username: "operator.sari".into(),
        });
        manual.reported_for = Some(FeedActor {
            id: 3,
            name: "Commander Yani".into(),
            username: "commander.yani".into(),
        });
        picture.replace_from_feed(&[entry(8, Some(manual))]);

        let placed = place(
            &picture,
            &frame(),
            &crate::ui::filter::Filter::default(),
            Instant::now(),
            crate::config::STALE_AFTER,
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert!(placed[0].manual, "the marker wears the provenance dot");
        assert_eq!(
            placed[0].label, "KRI 8, reported by Operator Sari for Commander Yani",
            "a screen reader hears who asserted the fix and whose report it claims to be"
        );
    }

    /// The ghost is a second, derived position: projected by the same frame, but never written
    /// into the fix or the mark's own placement (`INV-05`, `INV-13`).
    #[test]
    fn a_ghost_is_placed_where_the_prediction_says() {
        let mut picture = Picture::default();
        let mut moving = fix(-6.168, 106.862, 30.0, false);
        moving.speed_kn = Some(20.0);
        moving.course_deg = Some(90.0);
        moving.received_at = Utc.with_ymd_and_hms(2026, 11, 6, 12, 0, 0).unwrap();
        picture.replace_from_feed(&[entry(12, Some(moving))]);
        let frame = frame();
        let now = Instant::now();
        let ghosts = place_ghosts(
            &picture,
            &frame,
            &crate::ui::filter::Filter::default(),
            std::time::Duration::from_secs(120),
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert_eq!(
            ghosts.len(),
            1,
            "one moving hull, one prediction: {ghosts:?}"
        );
        let view = &picture.units()[0];
        let at =
            crate::units::prediction::at(view, std::time::Duration::from_secs(120)).expect("a fix");
        let predicted = crate::units::prediction::predict(view, at).expect("a prediction");
        let (x, y) = frame.project(predicted.lat, predicted.lon);
        assert!(
            (ghosts[0].x - x).abs() <= 1.0 && (ghosts[0].y - y).abs() <= 1.0,
            "INV-04: the ghost projects against the pane's frame; got ({}, {}) vs ({x}, {y})",
            ghosts[0].x,
            ghosts[0].y
        );
        assert!(
            ghosts[0].label.contains("predicted"),
            "INV-13: a ghost says in words what it is: {:?}",
            ghosts[0].label
        );
        let placed = place(
            &picture,
            &frame,
            &crate::ui::filter::Filter::default(),
            now,
            std::time::Duration::from_secs(120),
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert_eq!(
            ghosts[0].mark, placed[0].mark,
            "the ghost borrows its own hull's mark; only its position is derived"
        );
    }

    #[test]
    fn no_hull_gets_a_ghost_it_has_no_right_to() {
        // INV-13: absence, a reconstructed fix and a hull that never reported have no prediction.
        // A measured zero speed is a measurement, but its ghost lands on the fix and is not drawn:
        // `units::prediction` still returns it, so the measurement is not mistaken for absence.
        let mut picture = Picture::default();
        let mut moving = fix(-6.168, 106.862, 30.0, false);
        moving.speed_kn = Some(20.0);
        moving.course_deg = Some(90.0);
        let mut stopped = fix(-6.18, 106.85, 4.0, false);
        stopped.speed_kn = Some(0.0);
        stopped.course_deg = Some(90.0);
        let mut no_course = fix(-6.19, 106.86, 4.0, false);
        no_course.speed_kn = Some(8.0);
        picture.replace_from_feed(&[
            entry(8, None),
            entry(9, Some(stopped)),
            entry(10, Some(no_course)),
            entry(11, Some(fix(-6.17, 106.87, 4.0, true))),
            entry(12, Some(moving)),
        ]);
        let ghosts = place_ghosts(
            &picture,
            &frame(),
            &crate::ui::filter::Filter::default(),
            std::time::Duration::from_secs(120),
            crate::units::mark::Range::Symbol,
            &|_| None,
        );
        assert_eq!(
            ghosts.len(),
            1,
            "only the hull that actually moved: {ghosts:?}"
        );
        assert_eq!(ghosts[0].id_unit, 12);
        let view = picture
            .units()
            .iter()
            .find(|u| u.unit.id_unit == 9)
            .unwrap();
        let at = crate::units::prediction::at(view, std::time::Duration::from_secs(120))
            .expect("a measured stop still has a target time");
        assert_eq!(
            crate::units::prediction::predict(view, at),
            view.position,
            "INV-01: a measured zero still projects to its fix — it is just not drawn twice"
        );
    }

    #[test]
    fn a_hidden_hull_layer_places_no_ghosts() {
        let mut picture = Picture::default();
        let mut moving = fix(-6.168, 106.862, 30.0, false);
        moving.speed_kn = Some(20.0);
        moving.course_deg = Some(90.0);
        picture.replace_from_feed(&[entry(12, Some(moving))]);
        let filter = crate::ui::filter::Filter {
            hulls: true,
            ..crate::ui::filter::Filter::default()
        };
        assert!(
            place_ghosts(
                &picture,
                &frame(),
                &filter,
                std::time::Duration::from_secs(120),
                crate::units::mark::Range::Symbol,
                &|_| None,
            )
            .is_empty(),
            "the pane that hides hulls hides their predictions too"
        );
    }
}
