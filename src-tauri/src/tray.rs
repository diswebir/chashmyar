//! System tray icon + menu (quick eye-protection toggle, timer control,
//! settings and a safe exit that restores the gamma ramp).

use parking_lot::Mutex;
use std::sync::OnceLock;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::engine::{self, Shared};
use crate::windows;

static EYE_ITEM: OnceLock<Mutex<Option<CheckMenuItem<Wry>>>> = OnceLock::new();
static CAPTURE_ITEM: OnceLock<Mutex<Option<CheckMenuItem<Wry>>>> = OnceLock::new();
static CAPTURE_STATUS_ITEM: OnceLock<Mutex<Option<MenuItem<Wry>>>> = OnceLock::new();
#[derive(Clone, Copy)]
struct CaptureView {
    revision: u64,
    requested: bool,
    status: &'static str,
    language: crate::state::Language,
}
enum TrayAction { Menu(String), CaptureWake }
static CAPTURE_MAILBOX: Mutex<crate::latest_signal::Latest<CaptureView>> =
    Mutex::new(crate::latest_signal::Latest::new());
static TRAY_SENDER: OnceLock<Mutex<Option<std::sync::mpsc::Sender<TrayAction>>>> = OnceLock::new();
// Serialize updates after the runtime lock is released; stale concurrent
// refreshes must not repaint the menu with an older capture state.
struct CaptureMenuCache {
    revision: u64,
    seen: bool,
    rendered: Option<(bool, &'static str, crate::state::Language)>,
}
static CAPTURE_MENU_CACHE: Mutex<CaptureMenuCache> = Mutex::new(CaptureMenuCache {
    revision: 0, seen: false, rendered: None,
});
static TIMER_ITEM: OnceLock<Mutex<Option<MenuItem<Wry>>>> = OnceLock::new();
static SETTINGS_ITEM: OnceLock<Mutex<Option<MenuItem<Wry>>>> = OnceLock::new();
static QUIT_ITEM: OnceLock<Mutex<Option<MenuItem<Wry>>>> = OnceLock::new();

fn eye_slot() -> &'static Mutex<Option<CheckMenuItem<Wry>>> {
    EYE_ITEM.get_or_init(|| Mutex::new(None))
}

pub fn sync_eye_check(app: &AppHandle, enabled: bool) {
    let _ = app;
    let item = eye_slot().lock().clone();
    if let Some(item) = item { let _ = item.set_checked(enabled); }
}

/// A check means the mode was requested; the separate status indicates
/// whether this app's effects have actually been released. Neither proves the
/// pixels seen by a recorder. Runs without the Runtime lock.
pub fn sync_capture_menu(snapshot: &crate::state::Snapshot) {
    // Never wait for native menu setters here: refresh may be called on the
    // GUI event loop. The tray worker serializes actual menu operations.
    let view = CaptureView { revision: snapshot.revision, requested: snapshot.eye.capture_mode,
        status: snapshot.eye.capture_state, language: snapshot.settings.system.language };
    let sender = TRAY_SENDER.get_or_init(|| Mutex::new(None)).lock().clone();
    if let Some(sender) = sender {
        let mut mailbox = CAPTURE_MAILBOX.lock();
        // At most one wake is queued; subsequent snapshots replace its value.
        if mailbox.publish(view.revision, view) && sender.send(TrayAction::CaptureWake).is_err() {
            mailbox.cancel_wake();
        }
    }
}

fn apply_capture_menu(view: CaptureView) {
    let mut cache = CAPTURE_MENU_CACHE.lock();
    if cache.seen && view.revision < cache.revision { return; }
    cache.revision = view.revision;
    cache.seen = true;
    let key = (view.requested, view.status, view.language);
    if cache.rendered == Some(key) { return; }
    let capture = CAPTURE_ITEM.get_or_init(|| Mutex::new(None)).lock().clone();
    let status = CAPTURE_STATUS_ITEM.get_or_init(|| Mutex::new(None)).lock().clone();
    let (Some(capture), Some(status)) = (capture, status) else { return; };
    let english = key.2 == crate::state::Language::En;
    let label = if english { "Capture mode (app effects)" } else { "حالت ثبت بدون افکت‌های برنامه" };
    let detail = match (english, key.1) {
        (true, "pending") => "Capture: stopping app effects…",
        (true, "released") => "Capture: app software effects stopped",
        (true, "error") => "Capture: error — not ready",
        (true, _) => "Capture: off",
        (false, "pending") => "ثبت: توقف افکت‌ها در جریان است…",
        (false, "released") => "ثبت: افکت‌های نرم‌افزاری برنامه متوقف‌اند",
        (false, "error") => "ثبت: خطا — آماده نیست",
        (false, _) => "ثبت: خاموش",
    };
    // Retry on a later refresh if any native menu call failed.
    if capture.set_checked(key.0).is_ok() && capture.set_text(label).is_ok() && status.set_text(detail).is_ok() {
        cache.rendered = Some(key);
    }
}

/// Translate native tray items as well as the webviews when language changes.
pub fn sync_language(app: &AppHandle, language: crate::state::Language) {
    let english = language == crate::state::Language::En;
    let eye = eye_slot().lock().clone();
    if let Some(item) = eye {
        let _ = item.set_text(if english { "Eye protection" } else { "محافظ چشم" });
    }
    let timer = TIMER_ITEM.get_or_init(|| Mutex::new(None)).lock().clone();
    if let Some(item) = timer {
        let _ = item.set_text(if english { "Start / pause timer" } else { "شروع / توقف پومودورو" });
    }
    let settings = SETTINGS_ITEM.get_or_init(|| Mutex::new(None)).lock().clone();
    if let Some(item) = settings {
        let _ = item.set_text(if english { "ChashmYar settings" } else { "تنظیمات چشم‌یار" });
    }
    let quit = QUIT_ITEM.get_or_init(|| Mutex::new(None)).lock().clone();
    if let Some(item) = quit {
        let _ = item.set_text(if english { "Quit safely" } else { "خروج امن" });
    }
    if let Some(tray) = app.tray_by_id("chashmyar-tray") {
        let _ = tray.set_tooltip(Some(if english { "ChashmYar — eye care and focus" } else { "چشم‌یار — محافظ چشم و پومودورو" }));
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let eye_enabled = app
        .try_state::<Shared>()
        .map(|s| s.lock().settings.eye.enabled)
        .unwrap_or(true);

    let eye = CheckMenuItem::with_id(app, "eye-toggle", "محافظ چشم", true, eye_enabled, None::<&str>)?;
    let capture = CheckMenuItem::with_id(app, "capture-toggle", "حالت ثبت بدون افکت‌های برنامه", true, false, None::<&str>)?;
    let capture_status = MenuItem::with_id(app, "capture-status", "ثبت: خاموش", false, None::<&str>)?;
    let timer = MenuItem::with_id(app, "timer-toggle", "شروع / توقف پومودورو", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "تنظیمات چشم‌یار", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "خروج امن", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(app, &[&eye, &capture, &capture_status, &timer, &sep1, &settings, &sep2, &quit])?;

    *eye_slot().lock() = Some(eye);
    *CAPTURE_ITEM.get_or_init(|| Mutex::new(None)).lock() = Some(capture);
    *CAPTURE_STATUS_ITEM.get_or_init(|| Mutex::new(None)).lock() = Some(capture_status);
    *CAPTURE_MENU_CACHE.lock() = CaptureMenuCache { revision: 0, seen: false, rendered: None };
    *CAPTURE_MAILBOX.lock() = crate::latest_signal::Latest::new();
    *TIMER_ITEM.get_or_init(|| Mutex::new(None)).lock() = Some(timer);
    *SETTINGS_ITEM.get_or_init(|| Mutex::new(None)).lock() = Some(settings);
    *QUIT_ITEM.get_or_init(|| Mutex::new(None)).lock() = Some(quit);

    // The tray callback runs on the native event loop. Never wait there for a
    // worker that may itself be waiting for a window/menu response. A single
    // worker preserves the order of rapid clicks without spawning per click.
    let (sender, receiver) = std::sync::mpsc::channel::<TrayAction>();
    *TRAY_SENDER.get_or_init(|| Mutex::new(None)).lock() = Some(sender.clone());
    let click_sender = sender.clone();
    let worker_app = app.clone();
    std::thread::spawn(move || {
        for action in receiver {
            let action = match action {
                TrayAction::CaptureWake => {
                    let latest = CAPTURE_MAILBOX.lock().take();
                    if let Some(view) = latest { apply_capture_menu(view); }
                    continue;
                }
                TrayAction::Menu(action) => action,
            };
            match action.as_str() {
                "eye-toggle" => {
                    let shared = engine::shared(&worker_app);
                    let next = {
                        let mut rt = shared.lock();
                        rt.settings.eye.enabled = !rt.settings.eye.enabled;
                        rt.settings.eye.enabled
                    };
                    crate::persistence::request_save(&worker_app, &shared);
                    let snapshot = if next { engine::refresh(&worker_app, &shared) }
                        else { engine::refresh_neutral_if_off(&worker_app, &shared) };
                    sync_eye_check(&worker_app, snapshot.settings.eye.enabled);
                }
                "capture-toggle" => {
                    let shared = engine::shared(&worker_app);
                    {
                        let mut rt = shared.lock();
                        rt.capture_mode = !rt.capture_mode;
                    }
                    engine::refresh(&worker_app, &shared);
                }
                "timer-toggle" => {
                    let shared = engine::shared(&worker_app);
                    crate::commands::toggle_timer_shared(&worker_app, &shared);
                    engine::refresh(&worker_app, &shared);
                }
                "settings" => windows::focus_main(&worker_app),
                "quit" => {
                    engine::safe_shutdown(&worker_app);
                    worker_app.exit(0);
                }
                _ => {}
            }
        }
    });

    let mut builder = TrayIconBuilder::with_id("chashmyar-tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("چشم‌یار — محافظ چشم و پومودورو")
        .on_menu_event(move |_app, event| {
            let _ = sender.send(TrayAction::Menu(event.id().as_ref().to_string()));
        })
        .on_tray_icon_event(move |_tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event { let _ = click_sender.send(TrayAction::Menu("settings".to_string())); }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    let language = app.try_state::<Shared>().map(|s| s.lock().settings.system.language)
        .unwrap_or(crate::state::Language::Fa);
    sync_language(app, language);
    Ok(())
}
