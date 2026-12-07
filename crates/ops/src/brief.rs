//! **The new-operation brief** — the form's model, and the one place a typed brief becomes a wire body.
//!
//! The screen owns the widgets; this module owns the rules that make a request valid without guessing:
//! a joint type omits `id_service_branch` (it is not sent as `null`), a non-joint one requires it, a
//! window end may not precede its start, and a viewpoint is both coordinates or neither. The server is
//! still the authority; a refusal keeps the fields Minos named.

use std::collections::BTreeMap;

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use rune::TextEdit;
use rune_kit::{DateTimeFieldState, DateTimeValue};

use crate::wire::{CreateOperation, Helpers, OperationType, Viewpoint};

/// Why the brief cannot be sent. `fields` is keyed by the request's own names, so the screen can put
/// each sentence beside the input it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefError {
    pub message: String,
    pub fields: BTreeMap<String, String>,
}

impl BriefError {
    fn many(fields: BTreeMap<String, String>) -> Self {
        Self {
            message: "Some fields need attention.".to_string(),
            fields,
        }
    }
}

impl std::fmt::Display for BriefError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BriefError {}

/// The form's editable values. It is a value the view reads and the window's key handlers edit; the
/// request is [`Brief::body`], never a field-by-field assembly in the view.
pub struct Brief {
    pub name: TextEdit,
    pub code_name: TextEdit,
    pub description: TextEdit,
    pub purpose: TextEdit,
    pub target: TextEdit,
    pub area: TextEdit,
    pub map_tag: TextEdit,
    pub overlay_text: TextEdit,
    pub latitude: TextEdit,
    pub longitude: TextEdit,
    pub id_operation_type: Option<i64>,
    pub id_service_branch: Option<i64>,
    pub start: DateTimeFieldState,
    pub end: DateTimeFieldState,
}

impl Default for Brief {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Brief {
    /// A blank brief, with the deployment's viewpoint as the starting point when it has one.
    pub fn new(viewpoint: Option<&Viewpoint>) -> Self {
        let (latitude, longitude) = match viewpoint {
            Some(view) => (
                view.latitude
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                view.longitude
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
            ),
            None => (String::new(), String::new()),
        };
        Self {
            name: TextEdit::default(),
            code_name: TextEdit::default(),
            description: TextEdit::default(),
            purpose: TextEdit::default(),
            target: TextEdit::default(),
            area: TextEdit::default(),
            map_tag: TextEdit::default(),
            overlay_text: TextEdit::default(),
            latitude: edit(&latitude),
            longitude: edit(&longitude),
            id_operation_type: None,
            id_service_branch: None,
            start: DateTimeFieldState::empty(),
            end: DateTimeFieldState::empty(),
        }
    }

    /// The chosen type, if the vocabulary is loaded.
    pub fn chosen_type<'a>(&self, types: &'a [OperationType]) -> Option<&'a OperationType> {
        let id = self.id_operation_type?;
        types.iter().find(|kind| kind.id == id)
    }

    /// Whether the chosen type is joint. With no type chosen the branch is not offered either.
    pub fn is_joint(&self, types: &[OperationType]) -> bool {
        self.chosen_type(types).is_some_and(|kind| kind.is_joint)
    }

    /// The type's label, or an instruction while the vocabulary is loading.
    pub fn type_label(&self, types: &[OperationType]) -> String {
        self.chosen_type(types)
            .map(|kind| kind.name.clone())
            .unwrap_or_else(|| "Choose a type".to_string())
    }

    /// The branch's label, or the absence a joint operation has.
    pub fn branch_label(&self, helpers: &Helpers) -> String {
        match self.id_service_branch {
            None => "—".to_string(),
            Some(id) => helpers
                .service_branch(id)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Branch {id}")),
        }
    }

    /// The start's UTC readout, if the field holds a value.
    pub fn utc_start(&self) -> Option<String> {
        self.start.value().and_then(utc_label)
    }

    /// The end's UTC readout, if the field holds a value.
    pub fn utc_end(&self) -> Option<String> {
        self.end.value().and_then(utc_label)
    }

    /// The request, or the fields that need attention. The server remains the authority on the 400;
    /// this is the local refusal that saves a round trip for an empty name or an inverted window.
    pub fn body(&self, types: &[OperationType]) -> Result<CreateOperation, BriefError> {
        let mut errors = BTreeMap::new();
        let name = self.name.text.trim().to_string();
        if name.is_empty() {
            errors.insert("name".to_string(), "This field is required.".to_string());
        }
        let code_name = self.code_name.text.trim().to_string();
        if code_name.is_empty() {
            errors.insert(
                "code_name".to_string(),
                "This field is required.".to_string(),
            );
        }
        let Some(id_operation_type) = self.id_operation_type else {
            errors.insert(
                "id_operation_type".to_string(),
                "Choose an operation type.".to_string(),
            );
            return Err(BriefError::many(errors));
        };
        let Some(kind) = types.iter().find(|kind| kind.id == id_operation_type) else {
            errors.insert(
                "id_operation_type".to_string(),
                "That type is no longer in the vocabulary.".to_string(),
            );
            return Err(BriefError::many(errors));
        };
        let id_service_branch = if kind.is_joint {
            None
        } else {
            match self.id_service_branch {
                Some(id) => Some(id),
                None => {
                    errors.insert(
                        "id_service_branch".to_string(),
                        "A specialised operation needs its service branch.".to_string(),
                    );
                    None
                }
            }
        };

        let viewpoint = match viewpoint_of(&self.latitude, &self.longitude) {
            Ok(view) => view,
            Err(sentence) => {
                errors.insert("viewpoint".to_string(), sentence);
                None
            }
        };

        let (time_start, time_end) = match window_of(&self.start, &self.end) {
            Ok(window) => window,
            Err((field, sentence)) => {
                errors.insert(field.to_string(), sentence);
                (None, None)
            }
        };

        if !errors.is_empty() {
            return Err(BriefError::many(errors));
        }

        Ok(CreateOperation {
            name,
            code_name,
            id_operation_type,
            id_service_branch,
            description: text_of(&self.description),
            purpose: text_of(&self.purpose),
            target: text_of(&self.target),
            area: text_of(&self.area),
            map_tag: text_of(&self.map_tag),
            overlay_text: text_of(&self.overlay_text),
            viewpoint,
            time_start,
            time_end,
        })
    }
}

fn edit(text: &str) -> TextEdit {
    let mut edit = TextEdit::default();
    edit.text.push_str(text);
    edit
}

fn text_of(edit: &TextEdit) -> Option<String> {
    let text = edit.text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn viewpoint_of(latitude: &TextEdit, longitude: &TextEdit) -> Result<Option<Viewpoint>, String> {
    let latitude = latitude.text.trim();
    let longitude = longitude.text.trim();
    if latitude.is_empty() && longitude.is_empty() {
        return Ok(None);
    }
    if latitude.is_empty() || longitude.is_empty() {
        return Err("Latitude and longitude are both required, or both empty.".to_string());
    }
    let latitude = latitude
        .parse::<f64>()
        .map_err(|_| "Latitude must be a number between -90 and 90.".to_string())?;
    let longitude = longitude
        .parse::<f64>()
        .map_err(|_| "Longitude must be a number between -180 and 180.".to_string())?;
    if !(-90.0..=90.0).contains(&latitude) {
        return Err("Latitude must be between -90 and 90.".to_string());
    }
    if !(-180.0..=180.0).contains(&longitude) {
        return Err("Longitude must be between -180 and 180.".to_string());
    }
    Ok(Some(Viewpoint {
        latitude: Some(latitude),
        longitude: Some(longitude),
    }))
}

type WindowResult = Result<(Option<String>, Option<String>), (&'static str, String)>;

fn window_of(start: &DateTimeFieldState, end: &DateTimeFieldState) -> WindowResult {
    let start_value = start.value();
    let end_value = end.value();
    if let (Some(start), Some(end)) = (start_value, end_value)
        && tuple(end) < tuple(start)
    {
        return Err(("time_end", "The end cannot precede the start.".to_string()));
    }
    Ok((start_value.map(wib_iso), end_value.map(wib_iso)))
}

fn tuple(value: DateTimeValue) -> (i32, u8, u8, u8, u8, u8) {
    let date = value.date();
    let time = value.time();
    (
        date.year(),
        date.month(),
        date.day(),
        time.hour(),
        time.minute(),
        time.second(),
    )
}

/// The wire's timestamp: the field edits **WIB**, and the request says so with `+07:00`. Seconds are
/// included; the value is not a UTC clock the operator has to work out.
pub fn wib_iso(value: DateTimeValue) -> String {
    let date = value.date();
    let time = value.time();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+07:00",
        date.year(),
        date.month(),
        date.day(),
        time.hour(),
        time.minute(),
        time.second()
    )
}

/// The same instant as UTC, for the readout under the field. A date crossing is shown rather than
/// hidden: the operator is typing a window, and a UTC clock that says only `04:00` is ambiguous.
pub fn utc_label(value: DateTimeValue) -> Option<String> {
    let date = value.date();
    let time = value.time();
    let date =
        NaiveDate::from_ymd_opt(date.year(), u32::from(date.month()), u32::from(date.day()))?;
    let time = NaiveTime::from_hms_opt(
        u32::from(time.hour()),
        u32::from(time.minute()),
        u32::from(time.second()),
    )?;
    let utc = NaiveDateTime::new(date, time) - Duration::hours(7);
    Some(format!(
        "= {:02} {} {:04} {:02}:{:02}:{:02}Z",
        utc.day(),
        month_short(utc.month()),
        utc.year(),
        utc.hour(),
        utc.minute(),
        utc.second()
    ))
}

fn month_short(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}
