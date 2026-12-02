#![cfg(not(windows))]
//! Actual serialized fullscreen worker with a fake backend. This does not
//! exercise Print Screen, OBS, a compositor, a Windows GPU or display hardware.
//! Run in isolation: the real worker's statics shut down permanently at exit.
#[path = "../../../src-tauri/src/color_vision.rs"] mod color_vision;
#[path = "../../../src-tauri/src/color_filter.rs"] mod color_filter;
#[path = "../../../src-tauri/src/capture_policy.rs"] mod capture_policy;
mod diag { pub fn log<T: AsRef<str>>(_: T) {} }

use color_vision::{Profile, ScreenTarget, Status, IDENTITY};
use capture_policy::ReleaseState;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn wait(what: &str, timeout_ms: u64, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out: {what}; release={:?} screen={:?} vision={:?}",
            color_filter::fullscreen_release(), color_filter::screen_status(), color_filter::status());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "run separately with --ignored; the real worker has process-global state"]
fn capture_release_ack_tracks_all_writes_failure_external_ownership_and_rapid_changes() {
    use color_filter::native as m;
    let screen = ScreenTarget::new(true, 72, 3000);
    assert_eq!(color_filter::fullscreen_release(), ReleaseState::Released);

    // Stop during an active menu effect. Readiness must not precede the slow
    // identity write, even when the vision profile is Off.
    color_filter::set_target(Profile::Off, 0, false, screen);
    wait("screen active", 2000, || color_filter::screen_status() == Status::Active);
    assert_eq!(color_filter::fullscreen_release(), ReleaseState::Pending);
    m::DELAY_MS.store(200, Ordering::SeqCst);
    color_filter::set_target(Profile::Off, 0, true, ScreenTarget::OFF);
    assert_eq!(color_filter::fullscreen_release(), ReleaseState::Pending);
    wait("slow screen restore entered", 1000, || m::IN_WRITE.load(Ordering::SeqCst));
    assert_eq!(color_filter::fullscreen_release(), ReleaseState::Pending);
    wait("screen release confirmed", 2000, || color_filter::fullscreen_release() == ReleaseState::Released);
    assert!(color_vision::same_matrix(&m::CURRENT.lock().unwrap(), &IDENTITY));
    assert!(!color_filter::screen_covers_overlay());

    // A vision-only matrix also has to be released. A failed reset is an
    // error, not a falsely ready recording; the worker retries it on its own.
    m::DELAY_MS.store(0, Ordering::SeqCst);
    color_filter::set_target(Profile::Deuteranopia, 60, false, ScreenTarget::OFF);
    wait("vision active", 2000, || color_filter::status() == Status::Active);
    m::FAIL_WRITE.store(true, Ordering::SeqCst);
    color_filter::set_target(Profile::Deuteranopia, 60, true, ScreenTarget::OFF);
    wait("vision reset failed", 2000, || color_filter::fullscreen_release() == ReleaseState::Error);
    assert!(!color_vision::same_matrix(&m::CURRENT.lock().unwrap(), &IDENTITY));
    m::FAIL_WRITE.store(false, Ordering::SeqCst);
    wait("vision reset retry", 4000, || color_filter::fullscreen_release() == ReleaseState::Released);
    assert!(color_vision::same_matrix(&m::CURRENT.lock().unwrap(), &IDENTITY));
    assert_eq!(color_filter::status(), Status::Paused);

    // Queued, stale operations cannot publish a release acknowledgement for a
    // newer active request, including while the first write is still in flight.
    m::DELAY_MS.store(200, Ordering::SeqCst);
    color_filter::set_target(Profile::Tritanopia, 70, false, screen);
    wait("delayed apply entered", 1500, || m::IN_WRITE.load(Ordering::SeqCst));
    color_filter::set_target(Profile::Tritanopia, 70, true, ScreenTarget::OFF);
    assert_eq!(color_filter::fullscreen_release(), ReleaseState::Pending);
    color_filter::set_target(Profile::Protanopia, 50, false, screen);
    wait("latest request active", 3000, || color_filter::screen_status() == Status::Active
        && color_filter::status() == Status::Active && !m::IN_WRITE.load(Ordering::SeqCst));
    assert_eq!(color_filter::fullscreen_release(), ReleaseState::Pending);
    color_filter::set_target(Profile::Protanopia, 50, true, ScreenTarget::OFF);
    wait("latest release", 3000, || color_filter::fullscreen_release() == ReleaseState::Released);
    assert!(color_vision::same_matrix(&m::CURRENT.lock().unwrap(), &IDENTITY));

    // If another application takes ownership, release only means that this
    // app stopped owning its matrix. Never clear or call that external effect.
    m::DELAY_MS.store(0, Ordering::SeqCst);
    color_filter::set_target(Profile::Protanopia, 50, false, ScreenTarget::OFF);
    wait("vision reactivated", 2000, || color_filter::status() == Status::Active);
    let mut external = IDENTITY; external[2][2] = 0.42;
    *m::CURRENT.lock().unwrap() = external;
    color_filter::set_target(Profile::Protanopia, 50, true, ScreenTarget::OFF);
    wait("own effect relinquished", 2000, || color_filter::fullscreen_release() == ReleaseState::Released);
    assert_eq!(*m::CURRENT.lock().unwrap(), external, "must not reset the other application's effect");
    assert!(color_filter::stop_and_restore());
}
