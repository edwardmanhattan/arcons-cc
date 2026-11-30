//! A hull's next position, computed here from its last fix.
//!
//! **This is a Derived value, not a Fix** (`CONTEXT.md`). Nothing in this module writes into a
//! [`UnitView`], appends to a track, re-stamps `received_at`, or becomes the input to a later
//! calculation (`INV-05`). The wall draws it as a subordinate ghost beside the measured mark.
//!
//! The formula the feature asks for:
//!
//! ```text
//! predict(fix, at) = RhumbDestination(fix.lat, fix.lon, fix.course_deg,
//!                                     speed_ms(fix.speed_kn) × (at − fix.received_at))
//! ```
//!
//! `at` is the server-clock instant the picture is about, never a local wall clock: it is anchored
//! at `fix.received_at` and advanced by the age the server reported with the fix. That age travels
//! with the picture, so a viewer rebuilding a scene draws the same ghost (#201). A fix that was
//! reconstructed from a backlog (`backfilled`) is history and is never
//! projected (`INV-03`); a fix without measured speed or course gives no prediction (`INV-01`).

use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::units::{Pos, UnitView};

/// Mean Earth radius in metres (IUGG), the one length a rhumb leg needs.
pub const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// One international knot, in metres per second: 1852 m / 3600 s exactly.
pub const KNOT_MPS: f64 = 1852.0 / 3600.0;

/// Below this a latitude change is an east/west leg (`q = cos φ₁` in the rhumb formula).
const PARALLEL_EPS: f64 = 1e-12;

/// A pole is a limit, not a latitude a rhumb line can reach.
const MAX_LAT_RAD: f64 = std::f64::consts::FRAC_PI_2 - 1e-9;

/// Convert a measured speed in knots to metres per second.
pub fn knots_to_mps(knots: f64) -> f64 {
    knots * KNOT_MPS
}

/// Where a hull would be after `distance_m` along a constant rhumb bearing.
///
/// The classic rhumb-line destination: `Δψ = δ cos β` is the change in **isometric** latitude
/// `ψ = ln(tan(π/4 + φ/2))`, `q = Δφ / Δψ` (or `cos φ₁` for an east/west leg), and the longitude
/// change is `δ sin β / q`. Normalising the result is part of the answer: a hull crossing the
/// antimeridian is at a west longitude immediately afterwards, not at 180 + something.
pub fn rhumb_destination(from: Pos, course_deg: f64, distance_m: f64) -> Pos {
    if !distance_m.is_finite() || distance_m <= 0.0 || !course_deg.is_finite() {
        return from;
    }
    let lat1 = from.lat.to_radians().clamp(-MAX_LAT_RAD, MAX_LAT_RAD);
    let lon1 = from.lon.to_radians();
    let bearing = course_deg.rem_euclid(360.0).to_radians();
    let delta = distance_m / EARTH_RADIUS_M;

    let d_phi = delta * bearing.cos();
    let lat2 = (lat1 + d_phi).clamp(-MAX_LAT_RAD, MAX_LAT_RAD);
    let psi1 = (std::f64::consts::FRAC_PI_4 + lat1 / 2.0).tan().ln();
    let psi2 = (std::f64::consts::FRAC_PI_4 + lat2 / 2.0).tan().ln();
    let d_psi = psi2 - psi1;
    let q = if d_psi.abs() < PARALLEL_EPS {
        lat1.cos()
    } else {
        d_phi / d_psi
    };
    if q.abs() < PARALLEL_EPS {
        return from;
    }
    let lon2 = (lon1 + delta * bearing.sin() / q).rem_euclid(2.0 * std::f64::consts::PI);
    let lon2 = if lon2 > std::f64::consts::PI {
        lon2 - 2.0 * std::f64::consts::PI
    } else {
        lon2
    };
    Pos::new(lat2.to_degrees(), lon2.to_degrees())
}

/// The server-clock instant "now" means for one fix.
///
/// The anchor is the fix's own `received_at`, advanced by the age the **server** reported with it —
/// the value that travels with the picture (`Water::Hull::reported_age_seconds`). Nothing here reads
/// a local clock, and nothing here adds the elapsed time this process has held the fix: that elapsed
/// is a local `Instant` that a viewer rebuilding the same scene cannot reproduce, which would make
/// the ghost move between a capture and its replay (#201). A new fix or a new read advances it.
///
/// The age is capped at the deployment's `stale_after` so a days-old fix cannot project a hull
/// across an ocean; that is the duration the marker layer already uses to judge staleness, not a
/// new threshold.
pub fn at(view: &UnitView, stale_after: Duration) -> Option<DateTime<Utc>> {
    view.position?;
    let age = view
        .reported_age_seconds
        .max(0.0)
        .min(stale_after.as_secs_f64());
    Some(view.received_at + chrono::Duration::milliseconds((age * 1000.0) as i64))
}

/// Project one fix to `at`, or `None` when the wall has no right to say where it would be.
pub fn predict(view: &UnitView, at: DateTime<Utc>) -> Option<Pos> {
    let position = view.position?;
    if view.backfilled || view.course_deg.is_none() || view.speed_kn.is_none() {
        return None;
    }
    let seconds = (at - view.received_at).num_milliseconds() as f64 / 1000.0;
    let distance_m = knots_to_mps(view.speed_kn?) * seconds.max(0.0);
    Some(rhumb_destination(position, view.course_deg?, distance_m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::types::FeedActor;
    use crate::units::Unit;
    use chrono::TimeZone;

    const AT: DateTime<Utc> = chrono::DateTime::UNIX_EPOCH;

    fn hull() -> UnitView {
        UnitView {
            position: Some(Pos::new(-6.168, 106.862)),
            course_deg: Some(90.0),
            speed_kn: Some(10.0),
            received_at: AT,
            ..UnitView::silent(Unit {
                id_unit: 12,
                name: "KRI Dewaruci".into(),
                hull_number: None,
            })
        }
    }

    #[test]
    fn a_knot_is_1852_metres_an_hour() {
        assert!(
            (knots_to_mps(1.0) - 0.514_444_444_444_444_4).abs() < 1e-12,
            "a knot is 1852/3600 m/s, got {}",
            knots_to_mps(1.0)
        );
        assert_eq!(knots_to_mps(0.0), 0.0, "a measured stop is a zero speed");
    }

    #[test]
    fn a_north_bound_leg_moves_a_degree_per_111_kilometres() {
        let to = rhumb_destination(Pos::new(0.0, 0.0), 0.0, 111_195.0);
        assert!(
            (to.lat - 1.0).abs() < 0.01 && to.lon.abs() < 1e-9,
            "one degree north is about 111.2 km, got {to:?}"
        );
    }

    #[test]
    fn an_eastward_leg_follows_the_parallel() {
        let equator = rhumb_destination(Pos::new(0.0, 0.0), 90.0, 111_320.0);
        let sixty = rhumb_destination(Pos::new(60.0, 0.0), 90.0, 111_320.0 / 2.0);
        assert!((equator.lon - 1.0).abs() < 0.01, "{equator:?}");
        assert!(
            (sixty.lon - 1.0).abs() < 0.01 && (sixty.lat - 60.0).abs() < 1e-9,
            "at 60° a degree of longitude is half as long: {sixty:?}"
        );
    }

    #[test]
    fn a_hull_crossing_the_antimeridian_lands_at_a_west_longitude() {
        let to = rhumb_destination(Pos::new(0.0, 179.9), 90.0, 40_000.0);
        assert!(
            to.lon < 0.0 && to.lon > -180.0,
            "the longitude must wrap, got {to:?}"
        );
    }

    #[test]
    fn a_hull_sailing_at_the_pole_does_not_produce_a_nan() {
        let to = rhumb_destination(Pos::new(89.999, 0.0), 0.0, 10_000.0);
        assert!(
            to.lat.is_finite() && to.lon.is_finite() && to.lat <= 90.0,
            "a rhumb line has no answer past the pole, not a NaN: {to:?}"
        );
    }

    #[test]
    fn a_measured_stop_has_a_ghost_at_the_fix() {
        let mut stopped = hull();
        stopped.speed_kn = Some(0.0);
        let to = predict(&stopped, AT + chrono::Duration::hours(1)).expect("a measurement");
        assert_eq!(
            to,
            stopped.position.unwrap(),
            "INV-01: a measured zero is a measurement, and it projects nowhere"
        );
    }

    #[test]
    fn absence_and_backfill_have_no_ghost() {
        // INV-13: a predicted position is drawn only from measured speed and course. `None` here is
        // not "no displacement"; it is no claim at all — a silent hull, an unmeasured course or a
        // reconstructed fix must not get one.
        let mut no_course = hull();
        no_course.course_deg = None;
        let mut no_speed = hull();
        no_speed.speed_kn = None;
        let mut backfilled = hull();
        backfilled.backfilled = true;
        let mut silent = hull();
        silent.position = None;
        for (name, view) in [
            ("no course", no_course),
            ("no speed", no_speed),
            ("history", backfilled),
            ("silent", silent),
        ] {
            assert_eq!(
                predict(&view, AT + chrono::Duration::minutes(1)),
                None,
                "INV-13: {name} has no right to a projected position"
            );
        }
    }

    #[test]
    fn a_prediction_never_writes_into_the_fix() {
        // INV-05: the drawn prediction is a Derived value. Nothing about the fix it came from —
        // not its position, its age, its stamps or its provenance — may move because we drew one.
        let mut view = hull();
        view.reported_by = Some(FeedActor {
            id: 7,
            name: "Operator Sari".into(),
            username: "operator.sari".into(),
        });
        view.manual = true;
        let before = view.clone();
        let _ = predict(&view, AT + chrono::Duration::minutes(2));
        assert_eq!(
            view, before,
            "INV-05: drawing a ghost never mutates its fix"
        );
        assert_eq!(view.received_at, AT);
        assert_eq!(view.position, before.position);
    }

    #[test]
    fn the_target_time_comes_from_the_reported_age_and_is_capped() {
        // INV-13/#201: `at` is anchored on the fix's own server stamp and advanced only by what the
        // server reported with it. A local `Instant` would make a rebuilt scene draw another ghost;
        // a long age is capped at the deployment's staleness threshold.
        let mut view = hull();
        view.received_at = Utc.with_ymd_and_hms(2026, 11, 6, 12, 0, 0).unwrap();
        view.age_at_receipt = 4.0;
        view.reported_age_seconds = 4.0;
        // Holding the fix locally must not move the prediction: only a new one does.
        view.receipt -= Duration::from_secs(3600);
        let stale_after = Duration::from_secs(120);
        let target = at(&view, stale_after).expect("a fix");
        assert_eq!(
            (target - view.received_at).num_seconds(),
            4,
            "four seconds at the read, however long this process has held the fix"
        );
        view.reported_age_seconds = 900.0;
        let capped = at(&view, stale_after).expect("a fix");
        assert_eq!(
            (capped - view.received_at).num_seconds(),
            120,
            "INV-06: the prediction is capped, not a jump across the ocean"
        );
        let silent = UnitView::silent(Unit {
            id_unit: 9,
            name: "MV Silent".into(),
            hull_number: None,
        });
        assert_eq!(
            at(&silent, stale_after),
            None,
            "a hull with no fix has no target time at all"
        );
    }

    #[test]
    fn a_fix_from_the_future_projects_no_distance() {
        let mut view = hull();
        view.received_at = Utc.with_ymd_and_hms(2026, 11, 6, 12, 0, 0).unwrap();
        let to = predict(&view, view.received_at - chrono::Duration::seconds(30))
            .expect("a measurement");
        assert_eq!(
            to,
            view.position.unwrap(),
            "a clock skew must not sail the hull backwards"
        );
    }
}
