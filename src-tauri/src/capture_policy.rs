//! Policy for a temporary, user-controlled capture mode.
//!
//! It suspends this application's fullscreen matrix and dimmer window while
//! leaving the saved settings intact. Gamma is still requested normally. These
//! decisions and native API acknowledgements do not prove capture pixels: an
//! external filter, GPU, HDR or capture pipeline can still change the result.

/// Published by the serialized fullscreen worker. `Released` means only that
/// this process has released its own/uncertain matrix, not that Windows or any
/// other application's effect is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ReleaseState { Released = 0, Pending = 1, Error = 2 }
impl ReleaseState {
    pub fn from_u8(value: u8) -> Self {
        match value { 0 => Self::Released, 2 => Self::Error, _ => Self::Pending }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectPlan {
    pub screen: bool,
    pub pause_vision: bool,
    pub dimmer: bool,
}

/// Apply the same temporary override even when settings are changed mid-capture.
/// Colour-Safe remains independent; neither override is saved as a preference.
pub fn effect_plan(capture: bool, screen_wanted: bool, color_safe: bool, dimmer_wanted: bool) -> EffectPlan {
    EffectPlan {
        screen: screen_wanted && !capture && !color_safe,
        pause_vision: color_safe || capture,
        dimmer: dimmer_wanted && !capture && !color_safe,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureState { Off, Pending, Released, Error }
impl CaptureState {
    pub fn as_str(self) -> &'static str {
        match self { Self::Off => "off", Self::Pending => "pending", Self::Released => "released", Self::Error => "error" }
    }
}

/// Never say our effects have stopped while a write is in flight, owned or
/// uncertain, or while the dimmer has not been observed hidden. `Released` is
/// an acknowledgement of this application's requests, not a capture guarantee.
pub fn capture_state(requested: bool, matrix: ReleaseState, screen_owned: bool, overlay_hidden: bool) -> CaptureState {
    if !requested { return CaptureState::Off; }
    if matrix == ReleaseState::Error { return CaptureState::Error; }
    if matrix == ReleaseState::Released && !screen_owned && overlay_hidden {
        CaptureState::Released
    } else {
        CaptureState::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_never_requests_any_software_screen_effect_or_dimmer() {
        for screen in [false, true] {
            for safe in [false, true] {
                for dimmer in [false, true] {
                    let plan = effect_plan(true, screen, safe, dimmer);
                    assert!(!plan.screen && plan.pause_vision && !plan.dimmer);
                }
            }
        }
    }

    #[test]
    fn leaving_capture_restores_current_policy_not_stale_captured_preferences() {
        assert_eq!(effect_plan(false, true, false, true), EffectPlan { screen: true, pause_vision: false, dimmer: true });
        assert_eq!(effect_plan(false, false, false, false), EffectPlan { screen: false, pause_vision: false, dimmer: false });
        assert_eq!(effect_plan(false, true, true, true), EffectPlan { screen: false, pause_vision: true, dimmer: false });
    }

    #[test]
    fn readiness_requires_fullscreen_and_window_acknowledgements() {
        use CaptureState::*;
        use ReleaseState::{Error as Failed, Pending as Waiting, Released as Done};
        assert_eq!(capture_state(false, Done, false, true), Off);
        assert_eq!(capture_state(false, Failed, true, false), Off);
        assert_eq!(capture_state(true, Waiting, false, true), Pending);
        assert_eq!(capture_state(true, Done, true, true), Pending);
        assert_eq!(capture_state(true, Done, false, false), Pending);
        assert_eq!(capture_state(true, Failed, true, false), Error);
        assert_eq!(capture_state(true, Done, false, true), Released);
        assert_eq!(ReleaseState::from_u8(77), ReleaseState::Pending);
    }
}
