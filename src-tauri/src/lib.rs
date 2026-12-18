mod board;
mod login;
mod probe;
mod screen;
mod settings;
mod sirar;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use board::{Board, Car};
use login::{Certificate, Picked, Progress, Step};
use serde::Serialize;
use serde::de::DeserializeOwned;
use settings::{Profile, Secrets, Settings};
use sirar::{Reader, Reading};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, UserAttentionType, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const POLL: Duration = Duration::from_secs(1);
/// Reading may take at most about 1/20 of the time, however slow the PC is.
const REST_FACTOR: u32 = 20;
const MAX_REPORTS: usize = 100;
const LOGIN_POLL: Duration = Duration::from_millis(200);
/// How long to look for the login form, and then for each next screen.
const LOGIN_FIND: Duration = Duration::from_secs(3);
const LOGIN_STEP: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Paused,
    NotRunning,
    Reading,
    Unreadable,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginNote {
    running: bool,
    failed: bool,
    text: String,
}

struct Inner {
    board: Board,
    settings: Settings,
    login: Option<LoginNote>,
    /// Keys another program already holds.
    blocked_keys: Vec<String>,
    status: Status,
    watching: bool,
    /// Saves a masked structure report of each new screen. Off at every start.
    reporting: bool,
    reports: usize,
    save_error: Option<String>,
    dir: PathBuf,
}

type Shared = Arc<Mutex<Inner>>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    cars: Vec<Car>,
    profiles: Vec<Profile>,
    login: Option<LoginNote>,
    blocked_keys: Vec<String>,
    status: Status,
    watching: bool,
    reporting: bool,
    reports: usize,
    reports_dir: String,
    save_error: Option<String>,
}

impl Inner {
    fn view(&self) -> View {
        View {
            cars: self.board.cars.clone(),
            profiles: self.settings.profiles.clone(),
            login: self.login.clone(),
            blocked_keys: self.blocked_keys.clone(),
            status: self.status,
            watching: self.watching,
            reporting: self.reporting,
            reports: self.reports,
            reports_dir: self.dir.join("probe").to_string_lossy().into_owned(),
            save_error: self.save_error.clone(),
        }
    }

    fn save(&mut self) {
        self.save_error = write_file(&self.dir, "board", &self.board).err().map(|e| e.to_string());
    }
}

fn write_file(dir: &Path, name: &str, data: &impl Serialize) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    // Written next to the old file and swapped in, so a crash cannot leave half a file.
    let temporary = dir.join(format!("{name}.json.tmp"));
    fs::write(&temporary, serde_json::to_vec(data)?)?;
    fs::rename(temporary, dir.join(format!("{name}.json")))
}

fn load_file<T: DeserializeOwned + Default>(dir: &Path, name: &str) -> T {
    let file = dir.join(format!("{name}.json"));
    let Ok(bytes) = fs::read(&file) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let _ = fs::rename(&file, dir.join(format!("{name}.damaged.json")));
        T::default()
    })
}

fn lock(shared: &Shared) -> MutexGuard<'_, Inner> {
    shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or_default()
}

/// Looks at SIRAR once a second.
fn watch(app: AppHandle, shared: Shared) {
    let reader = Reader::new();
    let mut seen = HashSet::new();
    loop {
        let (watching, reporting) = {
            let inner = lock(&shared);
            (inner.watching, inner.reporting)
        };
        if !reporting {
            seen.clear();
        }
        let started = Instant::now();
        let reading = match &reader {
            _ if !watching => None,
            Ok(reader) => Some(reader.read()),
            Err(_) => Some(Reading::Unreadable),
        };
        let took = started.elapsed();
        {
            let mut inner = lock(&shared);
            // Paused or resumed while reading: drop what was read.
            if inner.watching == watching {
                let status = match &reading {
                    None => Status::Paused,
                    Some(Reading::NotRunning) => Status::NotRunning,
                    Some(Reading::Unreadable) => Status::Unreadable,
                    Some(Reading::Page(_)) => Status::Reading,
                };
                let mut changed = std::mem::replace(&mut inner.status, status) != status;
                if let Some(Reading::Page(page)) = &reading {
                    let nodes = &page.nodes;
                    let screen = screen::recognize(nodes);
                    // In the background SIRAR's countdown may stand still, so it is not trusted.
                    let stale = !page.front && matches!(screen, screen::Screen::Timer { .. });
                    if !stale
                        && inner.board.observe(&screen, nodes, now_ms()) {
                        inner.save();
                        changed = true;
                    }
                    if reporting
                        && inner.reporting
                        && inner.reports < MAX_REPORTS
                        && seen.insert(probe::fingerprint(&screen, nodes))
                    {
                        let dir = inner.dir.join("probe");
                        let file = dir.join(format!("{}_{}.txt", now_ms(), screen.id()));
                        let text = probe::report(&screen, nodes, took.as_millis());
                        match fs::create_dir_all(&dir).and_then(|_| fs::write(file, text)) {
                            Ok(()) => inner.reports += 1,
                            Err(e) => inner.save_error = Some(e.to_string()),
                        }
                        changed = true;
                    }
                }
                if changed {
                    let _ = app.emit("state", inner.view());
                }
            }
        }
        thread::sleep(POLL.max(took * REST_FACTOR));
    }
}

/// Separate from `watch`, so a slow SIRAR never delays an alert.
fn alert(app: AppHandle, shared: Shared) {
    loop {
        {
            let mut inner = lock(&shared);
            let (changed, ready) = inner.board.tick(now_ms());
            if changed {
                inner.save();
                let _ = app.emit("state", inner.view());
            }
            drop(inner);
            if ready {
                sirar::beep();
                if let Some(window) = app.get_webview_window("main") {
                    sirar::show(&window, false);
                    // Flashes the taskbar button; does not take the focus from SIRAR.
                    let _ = window.request_user_attention(Some(UserAttentionType::Informational));
                }
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
}

/// Holds the login keys only while SIRAR is in front, so they stay free everywhere else.
fn hold_keys(app: AppHandle, shared: Shared) {
    let mut held: Vec<String> = Vec::new();
    loop {
        // The lock must be free here: registering waits for the main thread.
        let wanted: Vec<String> = if sirar::in_front() {
            let inner = lock(&shared);
            inner.settings.profiles.iter().map(|p| p.hotkey.clone()).filter(|k| !k.is_empty()).collect()
        } else {
            Vec::new()
        };
        if wanted != held {
            let keys = app.global_shortcut();
            let _ = keys.unregister_all();
            let blocked: Vec<String> = wanted
                .iter()
                .filter(|text| !settings::shortcut(text).is_ok_and(|key| keys.register(key).is_ok()))
                .cloned()
                .collect();
            held = wanted;
            // Keep the warning visible after leaving SIRAR.
            if !held.is_empty() {
                let mut inner = lock(&shared);
                if inner.blocked_keys != blocked {
                    inner.blocked_keys = blocked;
                    let _ = app.emit("state", inner.view());
                }
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
}

fn key_pressed(app: &AppHandle, key: &Shortcut) {
    let shared = app.state::<Shared>().inner().clone();
    let id = lock(&shared)
        .settings
        .profiles
        .iter()
        .find(|p| settings::shortcut(&p.hotkey).as_ref() == Ok(key))
        .map(|p| p.id);
    if let Some(id) = id {
        start_login(app.clone(), shared, id);
    }
}

fn start_login(app: AppHandle, shared: Shared, id: u64) {
    let profile = {
        let mut inner = lock(&shared);
        if inner.login.as_ref().is_some_and(|l| l.running) {
            return;
        }
        let Some(profile) = inner.settings.profiles.iter().find(|p| p.id == id).cloned() else { return };
        inner.login = Some(LoginNote { running: true, failed: false, text: format!("{}: autentificare…", profile.name) });
        let _ = app.emit("state", inner.view());
        profile
    };
    thread::spawn(move || {
        let result = settings::secrets(id).and_then(|secrets| log_in(&profile, &secrets));
        let mut inner = lock(&shared);
        inner.login = Some(match result {
            Ok(()) => LoginNote { running: false, failed: false, text: format!("{}: certificate alese.", profile.name) },
            Err(text) => LoginNote { running: false, failed: true, text: format!("{}: {text}", profile.name) },
        });
        let _ = app.emit("state", inner.view());
    });
}

/// Runs the steps from `login.rs` until both certificates are chosen.
fn log_in(profile: &Profile, secrets: &Secrets) -> Result<(), String> {
    const NOT_KEPT: &str = "SIRAR nu a păstrat datele completate. Completați dvs.";
    let reader = Reader::new()?;
    let mut progress = Progress::default();
    let mut last_step = Instant::now();
    loop {
        let (step, page) = match reader.read() {
            Reading::NotRunning => (Step::Wait("SIRAR nu este deschis.".into()), None),
            Reading::Unreadable => (Step::Wait("Nu pot citi SIRAR.".into()), None),
            Reading::Page(page) => (
                login::next(&page.nodes, &progress, &profile.user_certificate, &profile.station_certificate),
                Some(page),
            ),
        };
        let limit = if progress.started() { LOGIN_STEP } else { LOGIN_FIND };
        match (step, &page) {
            (Step::Stop(text), _) => return Err(text),
            (Step::Wait(text), _) if last_step.elapsed() > limit => return Err(text),
            (Step::Wait(_), _) | (_, None) => {
                thread::sleep(LOGIN_POLL);
                continue;
            }
            (Step::Fill(form), Some(page)) => {
                // The plain boxes go first: if they do not work, no password is written.
                for (index, text) in [(form.username, &profile.username), (form.station_code, &profile.station_code)] {
                    reader.write(page, index, text)?;
                    if !reader.holds(page, index, text) {
                        return Err(NOT_KEPT.into());
                    }
                }
                reader.write(page, form.password, &secrets.password)?;
                reader.write(page, form.station_password, &secrets.station_password)?;
                progress.filled = true;
            }
            (Step::Submit { form, button }, Some(page)) => {
                // Checked again, because the page may have put the old text back.
                if !reader.holds(page, form.username, &profile.username)
                    || !reader.holds(page, form.station_code, &profile.station_code)
                {
                    return Err(NOT_KEPT.into());
                }
                reader.press(page, button)?;
                progress.submitted = true;
            }
            (Step::Pick { which, row, button_was_enabled }, Some(page)) => {
                let how = match reader.pick(page, row)? {
                    true => Picked::Confirmed,
                    false if !button_was_enabled => Picked::IfButtonEnabled,
                    false => Picked::Unknown,
                };
                progress.picked = Some((which, how));
            }
            (Step::Confirm { which, button }, Some(page)) => {
                reader.press(page, button)?;
                match which {
                    Certificate::User => progress.user_confirmed = true,
                    Certificate::Station => return Ok(()),
                }
            }
        }
        last_step = Instant::now();
        thread::sleep(LOGIN_POLL);
    }
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        sirar::show(&window, true);
    }
}

fn change(shared: &Shared, edit: impl FnOnce(&mut Board)) -> View {
    let mut inner = lock(shared);
    edit(&mut inner.board);
    inner.save();
    inner.view()
}

#[tauri::command]
fn get_state(shared: State<Shared>) -> View {
    lock(&shared).view()
}

#[tauri::command]
fn add_car(shared: State<Shared>, label: String) -> View {
    change(&shared, |board| board.add(&label, now_ms()))
}

#[tauri::command]
fn rename_car(shared: State<Shared>, id: u64, label: String) -> View {
    change(&shared, |board| board.rename(id, &label))
}

#[tauri::command]
fn remove_car(shared: State<Shared>, id: u64) -> View {
    change(&shared, |board| board.remove(id))
}

#[tauri::command]
fn set_watching(shared: State<Shared>, enabled: bool) -> View {
    let mut inner = lock(&shared);
    inner.watching = enabled;
    inner.status = if enabled { Status::NotRunning } else { Status::Paused };
    inner.view()
}

#[tauri::command]
fn set_reporting(shared: State<Shared>, enabled: bool) -> View {
    let mut inner = lock(&shared);
    inner.reporting = enabled;
    if enabled {
        inner.reports = 0;
    }
    inner.view()
}

#[tauri::command]
fn save_profile(
    shared: State<Shared>,
    profile: Profile,
    password: String,
    station_password: String,
) -> Result<View, String> {
    let mut inner = lock(&shared);
    inner.settings.save(profile, &Secrets { password, station_password })?;
    write_file(&inner.dir, "settings", &inner.settings).map_err(|e| e.to_string())?;
    Ok(inner.view())
}

#[tauri::command]
fn delete_profile(shared: State<Shared>, id: u64) -> Result<View, String> {
    let mut inner = lock(&shared);
    inner.settings.delete(id)?;
    write_file(&inner.dir, "settings", &inner.settings).map_err(|e| e.to_string())?;
    Ok(inner.view())
}

#[tauri::command]
fn run_login(app: AppHandle, shared: State<Shared>, id: u64) -> View {
    start_login(app, shared.inner().clone(), id);
    lock(&shared).view()
}

pub fn run() {
    let dir = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("VehicleInspectionAssistant");
    let shared: Shared = Arc::new(Mutex::new(Inner {
        board: load_file(&dir, "board"),
        settings: load_file(&dir, "settings"),
        login: None,
        blocked_keys: Vec::new(),
        status: Status::NotRunning,
        watching: true,
        reporting: false,
        reports: 0,
        save_error: None,
        dir,
    }));
    tauri::Builder::default()
        // First, so a second start only brings back the window that is already running.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                // On release, so the key is no longer held when SIRAR is being filled in.
                .with_handler(|app, key, event| {
                    if event.state == ShortcutState::Released {
                        key_pressed(app, key);
                    }
                })
                .build(),
        )
        .manage(shared.clone())
        .on_window_event(|window, event| {
            // Closing keeps the countdowns and keys working; "Ieșire" in the tray quits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(window) = window.app_handle().get_webview_window("main") {
                    sirar::hide(&window);
                }
            }
        })
        .setup(move |app| {
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || watch(handle, state));
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || alert(handle, state));
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || hold_keys(handle, state));

            let open = MenuItem::with_id(app, "open", "Deschide", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Ieșire", true, None::<&str>)?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Asistent ITP")
                .menu(&Menu::with_items(app, &[&open, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left, button_state: MouseButtonState::Up, ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            add_car,
            rename_car,
            remove_car,
            set_watching,
            set_reporting,
            save_profile,
            delete_profile,
            run_login
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
