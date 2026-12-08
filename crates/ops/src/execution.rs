//! **Execution and closure** — the same operation, and a surface that subtracts.
//!
//! From `execution` the force and the tree are fixed. The screen does not grey out a toolbar; it stops
//! drawing the edits: no add, no drag, no commander, no delete. Pan, zoom, selection and the inspector
//! remain, because reading is not an edit. The one move the contract offers is closure, and closure
//! is final — there is no reopen.
//!
//! The operation payload carries no state-change instant, so the banner says what is true and never
//! "since 09:12".

/// The quiet sentence the read-only editor carries. No timestamp: the API carries none.
pub const FIXED: &str = "The force and the tree are fixed from execution onward.";

/// The confirm's sentence, in the contract's words.
pub const CONFIRM: &str = "The plan is fixed and there is no reopen.";

/// Whether the state is past the editable rungs. `planning` and `preparation` are the editor;
/// `execution` and `closure` are the same operation without its edits.
pub fn read_only(state: &str) -> bool {
    matches!(state, "execution" | "closure")
}

/// Closure is offered from execution and nowhere else.
pub fn can_close(state: &str) -> bool {
    state == "execution"
}

/// The state closure moves to, when it is offered.
pub fn closure_state(state: &str) -> Option<&'static str> {
    can_close(state).then_some("closure")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_execution_offers_closure() {
        assert!(!can_close("planning"));
        assert!(!can_close("preparation"));
        assert!(can_close("execution"));
        assert!(!can_close("closure"));
        assert_eq!(closure_state("execution"), Some("closure"));
        assert_eq!(closure_state("closure"), None);
    }

    #[test]
    fn a_closed_operation_is_read_only_too() {
        assert!(!read_only("planning"));
        assert!(!read_only("preparation"));
        assert!(read_only("execution"));
        assert!(read_only("closure"));
    }

    #[test]
    fn the_banner_claims_no_time() {
        assert!(!FIXED.contains("since"));
        assert!(!FIXED.contains("09:"));
        assert!(!FIXED.chars().any(|c| c.is_ascii_digit()));
    }
}
