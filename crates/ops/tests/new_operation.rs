//! #349's proof: the brief builds the body the server expects, the type decides the branch, the
//! window is WIB with a UTC readout, and a refusal keeps the fields Minos named.

use ops::brief::{Brief, utc_label};
use ops::scene;
use ops::ui::Form;
use ops::wire::{OperationType, Viewpoint};
use rune_kit::{DateTimeFieldState, DateTimeValue, DateValue, TimeValue};

fn joint_brief() -> Brief {
    let mut brief = Brief::new(None);
    brief.name.text = "Operasi Laut Natuna".to_string();
    brief.code_name.text = "NATUNA-26".to_string();
    brief.id_operation_type = Some(1);
    brief
}

fn special() -> OperationType {
    OperationType {
        id: 99,
        code: "SP".to_string(),
        name: "Special".to_string(),
        id_name: Some("Khusus".to_string()),
        is_joint: false,
        is_system: None,
    }
}

#[test]
fn a_joint_type_omits_the_branch_key_entirely() {
    let brief = joint_brief();
    let body = brief.body(&scene::sample_types()).expect("a joint brief");
    let json = serde_json::to_value(body).expect("serialisable");
    assert!(
        json.get("id_service_branch").is_none(),
        "a joint operation omits the key; null is a different statement"
    );
    assert_eq!(json["name"], "Operasi Laut Natuna");
    assert_eq!(json["code_name"], "NATUNA-26");
    assert_eq!(json["id_operation_type"], 1);
}

#[test]
fn a_specialised_type_requires_its_branch_and_then_sends_it() {
    let mut brief = joint_brief();
    brief.id_operation_type = Some(99);
    let types = vec![special()];
    let refused = brief.body(&types).expect_err("a branch is required");
    assert!(refused.fields.contains_key("id_service_branch"));

    brief.id_service_branch = Some(2);
    let json =
        serde_json::to_value(brief.body(&types).expect("a complete brief")).expect("serialisable");
    assert_eq!(json["id_service_branch"], 2);
}

#[test]
fn the_typed_window_is_wib_and_its_utc_readout_is_the_same_instant() {
    let start = DateTimeValue::new(
        DateValue::new(2026, 12, 3).expect("a date"),
        TimeValue::hm(11, 0).expect("a time"),
    );
    let end = DateTimeValue::new(
        DateValue::new(2026, 12, 5).expect("a date"),
        TimeValue::hm(11, 0).expect("a time"),
    );
    let mut brief = joint_brief();
    brief.start = DateTimeFieldState::new(Some(start));
    brief.end = DateTimeFieldState::new(Some(end));

    let body = brief.body(&scene::sample_types()).expect("a window");
    assert_eq!(
        body.time_start.as_deref(),
        Some("2026-12-03T11:00:00+07:00")
    );
    assert_eq!(body.time_end.as_deref(), Some("2026-12-05T11:00:00+07:00"));
    assert_eq!(utc_label(start).as_deref(), Some("= 03 Dec 2026 04:00:00Z"));
}

#[test]
fn an_end_before_the_start_is_a_time_end_refusal() {
    let mut brief = joint_brief();
    brief.start = DateTimeFieldState::new(Some(DateTimeValue::new(
        DateValue::new(2026, 12, 5).expect("a date"),
        TimeValue::hm(11, 0).expect("a time"),
    )));
    brief.end = DateTimeFieldState::new(Some(DateTimeValue::new(
        DateValue::new(2026, 12, 3).expect("a date"),
        TimeValue::hm(11, 0).expect("a time"),
    )));
    let refused = brief
        .body(&scene::sample_types())
        .expect_err("the window is inverted");
    assert!(refused.fields.contains_key("time_end"));
}

#[test]
fn a_viewpoint_is_both_coordinates_or_neither() {
    let mut brief = joint_brief();
    brief.latitude.text = "-6.1".to_string();
    let refused = brief
        .body(&scene::sample_types())
        .expect_err("half a viewpoint");
    assert!(refused.fields.contains_key("viewpoint"));

    brief.latitude.text.clear();
    brief.longitude.text = "106.8".to_string();
    let refused = brief
        .body(&scene::sample_types())
        .expect_err("half a viewpoint");
    assert!(refused.fields.contains_key("viewpoint"));

    brief.latitude.text = "-6.1".to_string();
    let body = brief.body(&scene::sample_types()).expect("a viewpoint");
    assert_eq!(
        body.viewpoint,
        Some(Viewpoint {
            latitude: Some(-6.1),
            longitude: Some(106.8),
        })
    );

    brief.latitude.text = "91".to_string();
    let refused = brief
        .body(&scene::sample_types())
        .expect_err("out of range");
    assert!(refused.fields.contains_key("viewpoint"));
}

#[test]
fn the_viewpoint_prefills_the_latitude_and_longitude_fields() {
    let viewpoint = Viewpoint {
        latitude: Some(-6.1),
        longitude: Some(106.8),
    };
    let form = Form::new(Some(&viewpoint));
    assert_eq!(form.brief.latitude.text, "-6.1");
    assert_eq!(form.brief.longitude.text, "106.8");
    let empty = Form::new(None);
    assert!(empty.brief.latitude.text.is_empty());
    assert!(empty.brief.longitude.text.is_empty());
}

#[test]
fn the_brief_is_the_screen_the_scene_lists() {
    let state = scene::state_for("new-operation").expect("the new-operation scene");
    assert_eq!(state.screen, ops::ui::Screen::New);
    assert_eq!(state.types.len(), 7);
    assert!(state.form.brief.is_joint(&state.types));
    assert!(state.form.brief.id_operation_type.is_some());
}
