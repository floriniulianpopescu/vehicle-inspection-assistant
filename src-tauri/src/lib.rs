mod assist;
mod backup;
mod board;
mod diagnosis;
mod folders;
mod limits;
mod link;
mod login;
mod ocr;
mod probe;
mod reports;
mod screen;
mod settings;
mod sirar;
mod stamp;
mod store;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use assist::{Action, Operation, Then};
use board::{Board, WAIT_MS};
use chrono::{Local, NaiveDate, TimeZone};
use diagnosis::{Inbox, Scan};
use folders::Library;
use limits::Check;
use login::{Certificate, Progress, Step};
use serde::Serialize;
use serde::de::DeserializeOwned;
use settings::{Profile, Secrets, Settings};
use sirar::{Page, Reader, WindowId};
use stamp::Stamper;
use store::{Known, Store};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{LogicalSize, PhysicalPosition, PhysicalSize, WebviewWindow, AppHandle, Emitter, Manager, State, UserAttentionType, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const POLL: Duration = Duration::from_millis(500);
/// While a photo is on its way, so the next one follows at once.
const UPLOAD_POLL: Duration = Duration::from_millis(30);
/// SIRAR windows that are not in front only need their saves noticed.
const BACKGROUND_POLL: Duration = Duration::from_secs(5);
/// Reading may take at most about 1/6 of the time, however slow the PC is.
const REST_FACTOR: u32 = 5;
const PHOTOS_POLL: Duration = Duration::from_secs(3);
/// Older cars stay known for the search, but off the list.
const LISTED_MS: i64 = 3 * 24 * 60 * 60 * 1000;
const MAX_REPORTS: usize = 100;
const COMPACT_WIDTH: f64 = 240.0;
/// The same as in tauri.conf.json.
const FULL_MIN: (f64, f64) = (280.0, 240.0);
const LOGIN_POLL: Duration = Duration::from_millis(200);
/// A login form still shown this long after a login is a new one.
const LOGIN_LEFT: Duration = Duration::from_secs(10);
/// How long SIRAR may take to show a text that was written in a box.
const LOGIN_KEPT: Duration = Duration::from_secs(3);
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
struct Note {
    running: bool,
    failed: bool,
    text: String,
}

struct Inner {
    board: Board,
    /// None if the database could not be opened.
    store: Option<Store>,
    /// Every car in the history, to complete the search with.
    known: Vec<Known>,
    /// VINs from the phone. Kept only until the assistant closes: the database gets a car once
    /// SIRAR has found it.
    photographed: Vec<String>,
    /// Shown over SIRAR until the inspector has read it.
    alert: Option<Alert>,
    inbox: Inbox,
    /// The diagnosis reports waiting for the folder of their car.
    scans: Vec<Scan>,
    /// Shared with the phone and the tablet. Without it nothing listens on the network.
    link_key: Option<link::Key>,
    link: LinkView,
    /// What each SIRAR window is doing.
    operations: HashMap<WindowId, Operation>,
    /// The button used for the last login in each window, and when. The reports get the
    /// stamp with its name.
    logins: HashMap<WindowId, (u64, Instant)>,
    /// Login buttons that have no stamp with the same name.
    no_stamp: HashSet<String>,
    /// The operations, as last shown.
    windows: Vec<WindowView>,
    settings: Settings,
    photos: Photos,
    /// The last thing the assistant did or could not do.
    note: Option<Note>,
    /// The measurements on screen, against the official limits.
    checks: Vec<Check>,
    /// Keys another program already holds.
    blocked_keys: Vec<String>,
    status: Status,
    watching: bool,
    /// Saves a masked structure report of each new screen. Off at every start.
    reporting: bool,
    reports: usize,
    save_error: Option<String>,
    backup: BackupView,
    /// The history or the backup's settings changed since the last copy.
    backup_due: bool,
    /// The size to go back to. Set only while the small window is used.
    full_size: Option<PhysicalSize<u32>>,
    dir: PathBuf,
}

type Shared = Arc<Mutex<Inner>>;

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Photos {
    /// Today's folder, once found.
    today: Option<String>,
    /// How many of today's cars have readable reports.
    cars: usize,
    problem: Option<String>,
}

/// An Identificare was started for a car that already has an ITP.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Alert {
    #[serde(skip)]
    window: WindowId,
    vin: String,
    itp: String,
    again: String,
}

/// The connection with the phone and the tablet.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkView {
    paired: bool,
    last_seen: Option<i64>,
    problem: Option<String>,
}

/// How the copy of the history is doing.
#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupView {
    folder: Option<String>,
    has_password: bool,
    saved_at: Option<i64>,
    /// How many cars are in it.
    cars: usize,
    problem: Option<String>,
    /// Something to know that is not a problem.
    news: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CarView {
    id: u64,
    civ: Option<String>,
    chassis_end: Option<String>,
    ready_at: i64,
    done_at: Option<i64>,
}

/// One open SIRAR window.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowView {
    id: WindowId,
    text: String,
    active: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    cars: Vec<CarView>,
    windows: Vec<WindowView>,
    profiles: Vec<Profile>,
    /// Names of login buttons without a stamp.
    no_stamp: HashSet<String>,
    photos_root: Option<String>,
    photos: Photos,
    note: Option<Note>,
    checks: Vec<Check>,
    blocked_keys: Vec<String>,
    status: Status,
    watching: bool,
    reporting: bool,
    reports: usize,
    reports_dir: String,
    save_error: Option<String>,
    backup: BackupView,
    scans: Vec<Scan>,
    link: LinkView,
    alert: Option<Alert>,
}

impl Inner {
    fn view(&self) -> View {
        View {
            cars: self
                .board
                .cars
                .iter()
                .filter(|c| now_ms() - c.ready_at < LISTED_MS)
                .map(|c| CarView {
                    id: c.id,
                    civ: c.civ.as_deref().map(screen::civ_text),
                    chassis_end: c.vin.as_deref().map(|v| screen::vin_end(v).to_string()),
                    ready_at: c.ready_at,
                    done_at: c.done_at,
                })
                .collect(),
            windows: self.windows.clone(),
            profiles: self.settings.profiles.clone(),
            no_stamp: self.no_stamp.clone(),
            photos_root: self.settings.photos_root.as_ref().map(|p| p.to_string_lossy().into_owned()),
            photos: self.photos.clone(),
            note: self.note.clone(),
            checks: self.checks.clone(),
            blocked_keys: self.blocked_keys.clone(),
            status: self.status,
            watching: self.watching,
            reporting: self.reporting,
            reports: self.reports,
            reports_dir: self.dir.join("probe").to_string_lossy().into_owned(),
            save_error: self.save_error.clone(),
            backup: self.backup.clone(),
            scans: self.scans.clone(),
            link: LinkView { paired: self.link_key.is_some(), ..self.link.clone() },
            alert: self.alert.clone(),
        }
    }

    /// The name of the button used for the login in this window.
    fn inspector(&self, window: WindowId) -> Option<String> {
        let (id, _) = self.logins.get(&window)?;
        self.settings.profiles.iter().find(|p| p.id == *id).map(|p| p.name.clone())
    }

    fn history_changed(&mut self) {
        self.backup_due = true;
        self.learn_cars();
    }

    fn learn_cars(&mut self) {
        match self.store.as_ref().map(Store::history) {
            Some(Ok(history)) => self.known = store::known(&history),
            Some(Err(problem)) => self.save_error = Some(problem),
            None => {}
        }
        self.add_photographed();
    }

    fn add_photographed(&mut self) {
        for vin in &self.photographed {
            if !self.known.iter().any(|car| car.vin == *vin) {
                self.known.push(Known { civ: None, vin: vin.clone(), itp_at: None });
            }
        }
    }

    fn save(&mut self) {
        if let Some(store) = &mut self.store {
            self.save_error = store.save(&self.board.cars).err();
        }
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

/// The pause before the next look. Only reading slows SIRAR down, so only that counts: the time
/// spent on an upload or a print must not delay the next step.
fn rest(reading: Duration, uploading: bool) -> Duration {
    let reading = reading.min(Duration::from_secs(2));
    if uploading { UPLOAD_POLL.max(reading) } else { POLL.max(reading * REST_FACTOR) }
}

/// Follows every SIRAR window, and helps in the one in front.
fn watch(app: AppHandle, shared: Shared) {
    let reader = Reader::new();
    let mut seen = HashSet::new();
    let mut read_at: HashMap<WindowId, Instant> = HashMap::new();
    let mut held_up: HashMap<WindowId, &str> = HashMap::new();
    // The SIRAR window last worked in.
    let mut last_front = None;
    loop {
        let (watching, reporting) = {
            let inner = lock(&shared);
            (inner.watching, inner.reporting)
        };
        if !reporting {
            seen.clear();
        }
        let mut reading_time = Duration::ZERO;
        let mut uploading = false;
        let windows = if watching { sirar::windows() } else { Vec::new() };
        let front = sirar::front();
        last_front = front.or(last_front);
        // A click on the assistant does not mean the inspector left SIRAR.
        let beside = |window: WindowId| last_front == Some(window) && sirar::assistant_in_front();
        read_at.retain(|w, _| windows.contains(w));
        let mut status = if watching { Status::NotRunning } else { Status::Paused };
        for &window in &windows {
            let in_front = front == Some(window);
            let recent = read_at.get(&window).is_some_and(|t| t.elapsed() < BACKGROUND_POLL);
            // The one in front comes first, and its photos do not wait for the others.
            if !in_front && !beside(window) && (recent || uploading) {
                // Not read this time: keep what the status was.
                if status == Status::NotRunning {
                    status = lock(&shared).status;
                }
                continue;
            }
            let reading = Instant::now();
            let page = reader.as_ref().ok().and_then(|r| r.read(window));
            let took = reading.elapsed();
            reading_time += took;
            read_at.insert(window, Instant::now());
            let Some(page) = page else {
                if status != Status::Reading {
                    status = Status::Unreadable;
                }
                continue;
            };
            status = Status::Reading;
            let screen = screen::recognize(&page.nodes);
            let selected = (in_front && screen == screen::Screen::ItpSaved)
                .then(|| reader.as_ref().ok()?.selected_text(&page))
                .flatten();
            let mut warn = false;
            let action = {
                let mut guard = lock(&shared);
                let inner = &mut *guard;
                // Paused while reading: drop what was read.
                if !inner.watching {
                    break;
                }
                // Somebody else may be logging in without the assistant.
                if screen == screen::Screen::Login
                    && inner.logins.get(&window).is_some_and(|(_, at)| at.elapsed() > LOGIN_LEFT)
                {
                    inner.logins.remove(&window);
                }
                let operation = inner.operations.entry(window).or_default();
                if inner.board.observe(operation, &screen, &page.nodes, in_front, now_ms()) {
                    inner.save();
                    let _ = app.emit("state", inner.view());
                }
                if let Some(operation) = inner.operations.get_mut(&window)
                    && let Some(store) = &mut inner.store
                    && let Some(kept) = keep_in_history(store, operation, &screen, &page.nodes)
                {
                    match kept {
                        Ok(()) => inner.history_changed(),
                        Err(problem) => inner.save_error = Some(problem),
                    }
                    let _ = app.emit("state", inner.view());
                }
                if let Some(operation) = inner.operations.get_mut(&window)
                    && let Some(found) =
                        assist::recent_itp(operation, &screen, &inner.known, Local::now().date_naive())
                {
                    let date = |day: NaiveDate| day.format("%d.%m.%Y").to_string();
                    let alert = Alert { window, vin: found.vin, itp: date(found.itp), again: date(found.again) };
                    if !inner.note.as_ref().is_some_and(|n| n.running) {
                        let text = format!("Mașina {} are deja ITP din {}.", screen::vin_end(&alert.vin), alert.itp);
                        inner.note = Some(Note { running: false, failed: true, text });
                    }
                    inner.alert = Some(alert);
                    warn = true;
                    let _ = app.emit("state", inner.view());
                }
                if reporting
                    && inner.reporting
                    && inner.reports < MAX_REPORTS
                    && seen.insert(probe::fingerprint(&screen, &page.nodes))
                {
                    let dir = inner.dir.join("probe");
                    let file = dir.join(format!("{}_{}.txt", now_ms(), screen.id()));
                    let text = probe::report(&screen, &page.nodes, took.as_millis());
                    match fs::create_dir_all(&dir).and_then(|_| fs::write(file, text)) {
                        Ok(()) => inner.reports += 1,
                        Err(e) => inner.save_error = Some(e.to_string()),
                    }
                    let _ = app.emit("state", inner.view());
                }
                if let Some(operation) = inner.operations.get_mut(&window) {
                    operation.facts.learn(&page.nodes);
                    let checks = assist::checks(&page.nodes, operation);
                    if in_front && inner.checks != checks {
                        inner.checks = checks;
                        let _ = app.emit("state", inner.view());
                    }
                }
                let logging_in = inner.note.as_ref().is_some_and(|n| n.running);
                // Still the active window? Nothing is done in any other.
                // An open Windows dialog belongs to the inspector.
                let dialog = sirar::dialog(window).is_some();
                let photos = assist::has_empty_slots(&page.nodes);
                let active = sirar::front() == Some(window) || photos && beside(window);
                let action = if screen == screen::Screen::Login || logging_in || !active || dialog || inner.alert.is_some() {
                    None
                } else {
                    inner.operations.get_mut(&window).and_then(|op| {
                        op.now = now_ms();
                        let action = assist::next(&page.nodes, selected.as_deref(), op, &inner.board.cars)
                            .or_else(|| assist::recall(&page.nodes, op, &inner.known));
                        uploading |= photos && op.uploading().is_some();
                        action
                    })
                };
                if photos {
                    let reason = if dialog {
                        "a Windows dialog is open"
                    } else if !active {
                        "SIRAR is not the active window"
                    } else if logging_in {
                        "a login is running"
                    } else {
                        inner.operations.get(&window).map_or("", |op| op.held_up)
                    };
                    if held_up.insert(window, reason) != Some(reason) && !reason.is_empty() {
                        log_upload(&inner.dir, &format!("waiting: {reason}"));
                    }
                }
                action
            };
            // The lock is free: showing a window waits for the main thread.
            if warn {
                show_alert(&app, window);
            }
            if let (Some(action), Ok(reader)) = (action, &reader) {
                let upload = match &action {
                    Action::Press { index, then: Then::Upload(_) } => Some(*index),
                    _ => None,
                };
                let started = Instant::now();
                let result = perform(reader, window, &page, action);
                if let Some(button) = upload {
                    let chosen = started.elapsed();
                    let shown = result.is_ok() && reader.uploaded(&page, button);
                    let times = format!(
                        "page read {} ms, file window {} ms, picture {} after {} ms",
                        took.as_millis(),
                        chosen.as_millis(),
                        if shown { "shown" } else { "not shown" },
                        (started.elapsed() - chosen).as_millis()
                    );
                    let mut inner = lock(&shared);
                    let slot = inner.operations.get_mut(&window).and_then(|op| {
                        if result.is_err() { op.upload_failed() } else { op.uploading() }
                    });
                    log_upload(&inner.dir, &format!("{slot:?}: {result:?}, {times}"));
                }
                let (failed, text) = match result {
                    Ok(None) => continue,
                    Ok(Some(text)) => (false, text),
                    Err(text) => (true, text),
                };
                let mut inner = lock(&shared);
                // A login started meanwhile shows its own note.
                if !inner.note.as_ref().is_some_and(|n| n.running) {
                    inner.note = Some(Note { running: false, failed, text });
                    let _ = app.emit("state", inner.view());
                }
            }
        }
        let mut close_alert = false;
        {
            let mut inner = lock(&shared);
            inner.operations.retain(|w, _| windows.contains(w));
            inner.logins.retain(|w, _| windows.contains(w));
            // Given up, or another car was typed.
            let over = |a: &Alert| inner.operations.get(&a.window).and_then(|op| op.warned.as_ref()) != Some(&a.vin);
            if inner.alert.as_ref().is_some_and(over) {
                inner.alert = None;
                let _ = app.emit("state", inner.view());
                close_alert = true;
            }
            let mut shown: Vec<WindowView> = inner
                .operations
                .iter()
                .map(|(id, op)| WindowView { id: *id, text: op.describe(), active: front == Some(*id) })
                .collect();
            // While the inspector is in another program, the last SIRAR window stays marked.
            if front.is_none() {
                let last = inner.windows.iter().find(|w| w.active).map(|w| w.id);
                shown.iter_mut().for_each(|w| w.active = last == Some(w.id));
            }
            shown.sort_by_key(|w| w.id);
            if inner.windows != shown {
                inner.windows = shown;
                let _ = app.emit("state", inner.view());
            }
            if inner.watching == watching && inner.status != status {
                inner.status = status;
                let _ = app.emit("state", inner.view());
            }
        }
        if close_alert && let Some(window) = app.get_webview_window("alert") {
            let _ = window.hide();
        }
        thread::sleep(rest(reading_time, uploading));
    }
}

/// Covers the SIRAR window with the warning and takes the keyboard, so the inspector cannot go on
/// without seeing it.
fn show_alert(app: &AppHandle, over: WindowId) {
    sirar::beep();
    let Some(window) = app.get_webview_window("alert") else { return };
    if let Some((x, y, width, height)) = sirar::area(over) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
        let _ = window.set_size(PhysicalSize::new(width, height));
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Writes down a car for which SIRAR has found the typed CIV and VIN, and a saved ITP, once. None if there is nothing to write.
fn keep_in_history(
    store: &mut Store,
    op: &mut Operation,
    screen: &screen::Screen,
    nodes: &[screen::Node],
) -> Option<Result<(), String>> {
    let vin = op.vin.clone()?;
    let civ = op.civ.clone();
    match screen {
        screen::Screen::ItpSaved if op.process != Some(screen::Process::Identification) => {
            let code = assist::saved_code(nodes)?;
            op.once("itp in history").then(|| store.itp_saved(civ.as_deref(), &vin, now_ms(), &code))
        }
        screen::Screen::ItpSaved => None,
        // Also once it is saved, for when the assistant was started after the car was found.
        _ if op.process == Some(screen::Process::Identification)
            && (op.identification_saved || assist::car_found(nodes))
            && op.once("identification in history") =>
        {
            Some(store.identified(civ.as_deref(), &vin, now_ms()))
        }
        _ => None,
    }
}

/// Which upload worked and which did not, for finding out why. Holds file names, no car data.
fn log_upload(dir: &Path, text: &str) {
    use std::io::Write;
    let file = dir.join("uploads.log");
    // Starts over now and then, so it never grows large.
    let fresh = fs::metadata(&file).is_ok_and(|m| m.len() > 200_000);
    let opened = fs::File::options().create(true).write(true).append(!fresh).truncate(fresh).open(file);
    if let Ok(mut file) = opened {
        let _ = writeln!(file, "{} {text}", Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

/// Carries out one step. The text is for the inspector.
fn perform(reader: &Reader, window: WindowId, page: &Page, action: Action) -> Result<Option<String>, String> {
    Ok(match action {
        Action::Write { index, text } => {
            reader.write(page, index, &text)?;
            None
        }
        Action::OldCiv { index, text } => {
            reader.write(page, index, &text)?;
            Some("CIV din istoric. Verificați că este cel actual.".into())
        }
        Action::Press { index, then } => {
            // A dialog already open belongs to the inspector.
            if sirar::dialog(window).is_some() {
                return Err("O fereastră Windows este deja deschisă în SIRAR. Continuați dvs.".into());
            }
            reader.press(page, index)?;
            match then {
                Then::Nothing => None,
                Then::Print => {
                    sirar::confirm_print(window)?;
                    Some("Trimis la imprimantă.".into())
                }
                Then::Upload(file) => {
                    sirar::choose_file(window, &file)?;
                    Some(format!("Încărcat: {}", file.file_name().unwrap_or_default().to_string_lossy()))
                }
            }
        }
        Action::Open { index } => {
            reader.open(page, index)?;
            None
        }
        Action::Choose { index, what } => {
            reader.pick(page, index)?;
            Some(format!("{what}: am ales „Rezultatele sunt conforme”. Verificați înainte de a continua."))
        }
        Action::Rename { folder, code, screenshot } => {
            let picture = if screenshot { sirar::screenshot(window, &folder.join("itp_salvat.png")) } else { Ok(()) };
            let renamed = folders::rename_all(&folder, &code).map(|count| format!("{count} fișiere redenumite cu {code}."));
            match (picture, renamed) {
                (Ok(()), renamed) => Some(renamed?),
                (Err(problem), Ok(text) | Err(text)) => return Err(format!("{problem} {text}")),
            }
        }
        Action::Tell(text) => return Err(text),
    })
}

/// Reads today's reports as they arrive, finds the folder for each car by its mileage, and
/// stamps the reports in it.
fn find_photos(app: AppHandle, shared: Shared) {
    let mut library = Library::default();
    let mut stamper = Stamper::new();
    loop {
        let names: Vec<String> = lock(&shared).settings.profiles.iter().map(|p| p.name.clone()).collect();
        let no_stamp = stamper.missing(names.iter().map(String::as_str));
        let (root, wanted) = {
            let mut guard = lock(&shared);
            let inner = &mut *guard;
            if inner.no_stamp != no_stamp {
                inner.no_stamp = no_stamp;
                let _ = app.emit("state", inner.view());
            }
            let mut wanted = Vec::new();
            for (window, op) in &inner.operations {
                // Looked for again until the ITP is saved: a report may still arrive.
                if let Some(km) = op.km.filter(|_| !op.itp_saved) {
                    // The photos may be from the day of the Identificare.
                    let saved = inner.board.current(op).and_then(|c| day_of(c.ready_at - WAIT_MS));
                    wanted.push((*window, km, op.vin.clone(), saved));
                }
            }
            (inner.settings.photos_root.clone().filter(|_| inner.watching), wanted)
        };
        if root.is_none() {
            let mut inner = lock(&shared);
            for (window, ..) in &wanted {
                if let Some(op) = inner.operations.get_mut(window) {
                    op.no_folder = Some("Alegeți dosarul de poze în Configurare.".into());
                }
            }
        }
        if let Some(root) = root {
            let today = Local::now().date_naive();
            let mut dates = vec![today];
            dates.extend(wanted.iter().filter_map(|w| w.3));
            dates.sort();
            dates.dedup();
            let mut photos = Photos::default();
            let mut cars = Vec::new();
            if !ocr::available() {
                photos.problem = Some("Windows nu are instalată recunoașterea de text (OCR).".into());
            }
            for date in dates {
                let day = folders::day_folder(&root, date);
                let found = day.as_deref().map(|d| library.scan(d, &|file| ocr::words(file))).unwrap_or_default();
                if date == today {
                    photos.today = day.map(|d| d.to_string_lossy().into_owned());
                    photos.cars = found.iter().filter(|c| !c.reports.is_empty()).count();
                }
                cars.extend(found);
            }
            // Before the folder is used, so that no report is uploaded without its stamp.
            let mut stamped = Vec::new();
            for (window, km, vin, _) in &wanted {
                let Ok(folder) = folders::find(&cars, *km, vin.as_deref()) else { continue };
                let inspector = {
                    let inner = lock(&shared);
                    // Reading the pictures takes time: is this still the same ITP?
                    let same = |op: &Operation| op.km == Some(*km) && op.process != Some(screen::Process::Identification);
                    if !inner.watching || !inner.operations.get(window).is_some_and(same) {
                        continue;
                    }
                    inner.inspector(*window)
                };
                let (count, problem) = stamper.stamp(folder, inspector.as_deref());
                let done = (count > 0).then(|| {
                    let reports = if count == 1 { "O pagină ștampilată".into() } else { format!("{count} pagini ștampilate") };
                    format!("{reports} cu „{}”.", inspector.unwrap_or_default())
                });
                stamped.push((*window, done, problem));
            }
            let mut guard = lock(&shared);
            let inner = &mut *guard;
            let mut changed = inner.photos != photos;
            inner.photos = photos;
            for (window, done, problem) in stamped {
                let Some(op) = inner.operations.get_mut(&window) else { continue };
                op.unstamped = problem.is_some();
                // The same problem is told once per ITP.
                let problem = problem.filter(|text| op.once(text));
                let failed = problem.is_some();
                if let Some(text) = problem.or(done)
                    && !inner.note.as_ref().is_some_and(|n| n.running)
                {
                    inner.note = Some(Note { running: false, failed, text });
                    changed = true;
                }
            }
            for (window, km, vin, _) in wanted {
                let Some(op) = inner.operations.get_mut(&window).filter(|op| op.km == Some(km)) else { continue };
                let folder = match folders::find(&cars, km, vin.as_deref()) {
                    Ok(folder) => folder,
                    Err(_) if op.folder.is_some() => continue,
                    Err(count) => {
                        op.no_folder = Some(if let Some(problem) = &inner.photos.problem {
                            problem.clone()
                        } else if cars.is_empty() {
                            "Nu găsesc dosarul zilei de azi sau este gol.".into()
                        } else if count == 0 {
                            format!("Niciun dosar de azi nu are rapoarte cu {km} km.")
                        } else {
                            format!("{count} dosare au rapoarte cu {km} km.")
                        });
                        continue;
                    }
                };
                if op.folder.as_ref() == Some(folder) {
                    continue;
                }
                op.folder = Some(folder.clone());
                inner.save();
                changed = true;
            }
            if changed {
                let _ = app.emit("state", inner.view());
            }
            drop(guard);
            file_scans(&app, &shared, &stamper);
        }
        thread::sleep(PHOTOS_POLL);
    }
}

/// Takes in what the phone and the tablet send, once they were given a key.
fn receive(app: AppHandle, shared: Shared) {
    while lock(&shared).link_key.is_none() {
        thread::sleep(Duration::from_secs(1));
    }
    thread::spawn(link::answer_searches);
    let server = loop {
        match link::listen(link::PORT) {
            Ok(server) => break server,
            Err(problem) => {
                let mut inner = lock(&shared);
                let text = format!("Nu pot primi de la telefon și tabletă: {problem}");
                if inner.link.problem.as_ref() != Some(&text) {
                    inner.link.problem = Some(text);
                    let _ = app.emit("state", inner.view());
                }
            }
        }
        thread::sleep(Duration::from_secs(10));
    };
    lock(&shared).link.problem = None;
    // More than one, so a device with a weak signal does not hold up the other.
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for request in server.incoming_requests() {
                    let Some(key) = lock(&shared).link_key else { continue };
                    link::answer(request, &key, |message, pages| {
                        let result = take_in(&shared, message, &pages);
                        let mut inner = lock(&shared);
                        inner.link.last_seen = Some(now_ms());
                        let _ = app.emit("state", inner.view());
                        result
                    });
                }
            });
        }
    });
}

fn take_in(shared: &Shared, message: link::Message, pages: &[Vec<u8>]) -> Result<(), String> {
    let (failed, text) = match message {
        link::Message::Hello => return Ok(()),
        link::Message::Vin { vin } => {
            let vin = vin.trim().to_uppercase();
            if !screen::is_vin(&vin) {
                return Err("VIN-ul nu este valid.".into());
            }
            let mut inner = lock(shared);
            if !inner.photographed.contains(&vin) {
                inner.photographed.push(vin.clone());
            }
            inner.add_photographed();
            (false, format!("VIN primit: …{}. La Identificare scrieți ultimele 4.", screen::vin_end(&vin)))
        }
        link::Message::Scan { id, vin, .. } => {
            // The pages are written without the lock, so SIRAR is followed meanwhile.
            let inbox = lock(shared).inbox.clone();
            let scan = inbox.add(&id, vin.as_deref(), pages, now_ms())?;
            let mut inner = lock(shared);
            inner.scans = inner.inbox.waiting(now_ms());
            match &scan.vin {
                _ if scan.filed_at.is_some() => return Ok(()),
                Some(vin) => (false, format!("Diagnoză primită: …{}.", screen::vin_end(vin))),
                None => {
                    sirar::beep();
                    (true, "Diagnoză primită fără VIN valid. Scrieți VIN-ul în „Diagnoze în așteptare”.".into())
                }
            }
        }
    };
    let mut inner = lock(shared);
    if !inner.note.as_ref().is_some_and(|n| n.running) {
        inner.note = Some(Note { running: false, failed, text });
    }
    Ok(())
}

/// Moves the diagnosis reports whose car's folder is now known, with the stamp already on them, so
/// that no page is uploaded without it.
fn file_scans(app: &AppHandle, shared: &Shared, stamper: &Stamper) {
    let (inbox, ready) = {
        let inner = lock(shared);
        let mut ready = Vec::new();
        for (window, op) in inner.operations.iter().filter(|(_, op)| !op.itp_saved) {
            let (Some(vin), Some(folder)) = (&op.vin, &op.folder) else { continue };
            for scan in inner.scans.iter().filter(|s| s.vin.as_ref() == Some(vin)) {
                ready.push((*window, scan.clone(), folder.clone(), inner.inspector(*window)));
            }
        }
        (inner.inbox.clone(), ready)
    };
    for (window, scan, folder, inspector) in ready {
        // Takes a while, so without the lock. Nothing is written yet.
        let (stamped, unstamped) = stamper.pages(&inbox.pages(&scan), &folder, inspector.as_deref());
        let mut guard = lock(shared);
        let inner = &mut *guard;
        // Still the same ITP, the same inspector and the same report?
        let same = inner.inspector(window) == inspector && inner.scans.contains(&scan);
        let Some(op) = inner.operations.get_mut(&window).filter(|op| {
            same && !op.itp_saved && op.vin == scan.vin && op.folder.as_ref().is_some_and(|f| f.path == folder.path)
        }) else {
            continue;
        };
        let (failed, text) = match inbox.file(&scan, &stamped, &folder.path, now_ms()) {
            Ok(()) => match unstamped {
                None => (false, "Raportul de diagnoză este ștampilat, în dosarul mașinii.".to_string()),
                Some(problem) => {
                    op.unstamped = true;
                    (true, format!("Raportul de diagnoză este în dosar, dar fără ștampilă. {problem}"))
                }
            },
            // Tried again at the next look, but told once.
            Err(problem) if op.once(&problem) => (true, problem),
            Err(_) => continue,
        };
        if !inner.note.as_ref().is_some_and(|n| n.running) {
            inner.note = Some(Note { running: false, failed, text });
        }
        inner.scans = inner.inbox.waiting(now_ms());
        let _ = app.emit("state", inner.view());
    }
}

/// Copies the history to the chosen folder after every change, and brings back what a copy
/// already there has more, for example from before Windows was reinstalled.
fn back_up(app: AppHandle, shared: Shared) {
    const RETRY: Duration = Duration::from_secs(30);
    let mut failed_at: Option<Instant> = None;
    loop {
        thread::sleep(Duration::from_secs(1));
        let folder = {
            let mut inner = lock(&shared);
            // With new settings it is tried again at once.
            let waiting = failed_at.is_some_and(|t| t.elapsed() < RETRY) && inner.backup.problem.is_some();
            if !inner.backup_due || !inner.backup.has_password || waiting {
                continue;
            }
            let Some(folder) = inner.settings.backup_folder.clone() else { continue };
            inner.backup_due = false;
            folder
        };
        let result = copy_history(&shared, &folder);
        let mut inner = lock(&shared);
        // Another folder was chosen meanwhile.
        if inner.settings.backup_folder.as_ref() != Some(&folder) {
            continue;
        }
        failed_at = result.is_err().then(Instant::now);
        match result {
            Ok((cars, news)) => {
                inner.backup.saved_at = Some(now_ms());
                inner.backup.cars = cars;
                inner.backup.problem = None;
                if news.is_some() {
                    inner.backup.news = news;
                }
            }
            Err(problem) => {
                inner.backup.problem = Some(problem);
                inner.backup_due = true;
            }
        }
        let _ = app.emit("state", inner.view());
    }
}

/// The lock is free while the key is calculated, which takes some tenths of a second.
fn copy_history(shared: &Shared, folder: &Path) -> Result<(usize, Option<String>), String> {
    const CLOSED: &str = "baza de date nu se deschide.";
    let password = settings::backup_password()?.ok_or("parola copiei nu este salvată.")?;
    let found = backup::look(folder, &password, &Local::now().format("%Y%m%d").to_string())?;
    let (cars, news) = {
        let mut inner = lock(shared);
        let store = inner.store.as_mut().ok_or(CLOSED)?;
        let news = match found {
            backup::Found::Nothing => None,
            backup::Found::Cars(cars) => {
                let count = store.merge(&cars)?;
                (count > 0).then(|| format!("{count} mașini aduse înapoi din copia găsită în dosar."))
            }
            backup::Found::Locked(name) => {
                Some(format!("Copia găsită în dosar are altă parolă. Am păstrat-o cu numele {name}."))
            }
        };
        let cars = store.history()?;
        inner.learn_cars();
        (cars, news)
    };
    backup::save(folder, &password, &cars)?;
    Ok((cars.len(), news))
}

fn day_of(ms: i64) -> Option<NaiveDate> {
    Local.timestamp_millis_opt(ms).single().map(|t| t.date_naive())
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
        let wanted: Vec<String> = if sirar::front().is_some() {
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
        if inner.note.as_ref().is_some_and(|l| l.running) {
            return;
        }
        let Some(profile) = inner.settings.profiles.iter().find(|p| p.id == id).cloned() else { return };
        inner.note = Some(Note { running: true, failed: false, text: format!("{}: autentificare…", profile.name) });
        let _ = app.emit("state", inner.view());
        profile
    };
    thread::spawn(move || {
        // The same window from start to end, whatever the inspector clicks on meanwhile.
        let window = sirar::front().or_else(|| sirar::windows().first().copied());
        let result = window.ok_or_else(|| "SIRAR nu este deschis.".to_string()).and_then(|window| {
            lock(&shared).logins.remove(&window);
            log_in(window, &profile, &settings::secrets(id)?)
        });
        let mut inner = lock(&shared);
        if let (Ok(()), Some(window)) = (&result, window) {
            inner.logins.insert(window, (id, Instant::now()));
        }
        inner.note = Some(match result {
            Ok(()) => Note { running: false, failed: false, text: format!("{}: certificate alese.", profile.name) },
            Err(text) => Note { running: false, failed: true, text: format!("{}: {text}", profile.name) },
        });
        let _ = app.emit("state", inner.view());
    });
}

/// Runs the steps from `login.rs` until both certificates are chosen.
fn log_in(window: WindowId, profile: &Profile, secrets: &Secrets) -> Result<(), String> {
    const NOT_KEPT: &str = "SIRAR nu a păstrat datele completate. Completați dvs.";
    let reader = Reader::new()?;
    let mut progress = Progress::default();
    let mut last_step = Instant::now();
    loop {
        let (step, page) = match reader.read(window) {
            None => (Step::Wait("Nu pot citi SIRAR.".into()), None),
            Some(page) => (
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
                let plain = [(form.username, &profile.username), (form.station_code, &profile.station_code)];
                for (index, text) in plain {
                    reader.write(page, index, text)?;
                }
                // SIRAR shows the new text only a moment after it was written.
                let written = Instant::now();
                while !plain.iter().all(|(index, text)| reader.holds(page, *index, text)) {
                    if written.elapsed() > LOGIN_KEPT {
                        return Err(NOT_KEPT.into());
                    }
                    thread::sleep(Duration::from_millis(20));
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

/// Makes the window small, as high as its content, or with no height brings the full one back.
#[tauri::command]
fn resize(window: WebviewWindow, shared: State<Shared>, height: Option<f64>) -> tauri::Result<()> {
    // The lock is never held while the window changes.
    if let Some(height) = height {
        let size = window.inner_size()?;
        lock(&shared).full_size.get_or_insert(size);
        window.set_min_size(None::<LogicalSize<f64>>)?;
        window.set_resizable(false)?;
        window.set_size(LogicalSize::new(COMPACT_WIDTH, height.clamp(30.0, 400.0)))?;
    } else {
        let Some(size) = lock(&shared).full_size.take() else { return Ok(()) };
        window.set_resizable(true)?;
        window.set_size(size)?;
        window.set_min_size(Some(LogicalSize::new(FULL_MIN.0, FULL_MIN.1)))?;
    }
    // Grown over the edge of the screen: move it back in.
    if let Some(monitor) = window.current_monitor()? {
        let (area, size, at) = (monitor.work_area(), window.outer_size()?, window.outer_position()?);
        let inside = |at: i32, size: u32, start: i32, length: u32| at.min(start + length as i32 - size as i32).max(start);
        let x = inside(at.x, size.width, area.position.x, area.size.width);
        let y = inside(at.y, size.height, area.position.y, area.size.height);
        if (x, y) != (at.x, at.y) {
            window.set_position(PhysicalPosition::new(x, y))?;
        }
    }
    Ok(())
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

/// Asks for the photo folder. Async, because the dialog must not block the window.
#[tauri::command]
async fn choose_photos_root(app: AppHandle, shared: State<'_, Shared>) -> Result<View, String> {
    let mut dialog = app.dialog().file();
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let chosen = dialog.blocking_pick_folder();
    let mut inner = lock(&shared);
    if let Some(folder) = chosen {
        inner.settings.photos_root = Some(folder.into_path().map_err(|e| e.to_string())?);
        inner.photos = Photos::default();
        write_file(&inner.dir, "settings", &inner.settings).map_err(|e| e.to_string())?;
    }
    Ok(inner.view())
}

/// Asks where the copy of the history should go.
#[tauri::command]
async fn choose_backup_folder(app: AppHandle, shared: State<'_, Shared>) -> Result<View, String> {
    let mut dialog = app.dialog().file();
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let chosen = dialog.blocking_pick_folder();
    let mut inner = lock(&shared);
    if let Some(folder) = chosen {
        let folder = folder.into_path().map_err(|e| e.to_string())?;
        inner.backup = BackupView {
            folder: Some(folder.to_string_lossy().into_owned()),
            has_password: inner.backup.has_password,
            ..Default::default()
        };
        inner.settings.backup_folder = Some(folder);
        inner.backup_due = true;
        write_file(&inner.dir, "settings", &inner.settings).map_err(|e| e.to_string())?;
    }
    Ok(inner.view())
}

#[tauri::command]
fn set_backup_password(shared: State<Shared>, password: String) -> Result<View, String> {
    if password.chars().count() < backup::MIN_PASSWORD {
        return Err(format!("Parola copiei trebuie să aibă cel puțin {} caractere.", backup::MIN_PASSWORD));
    }
    settings::set_backup_password(&password)?;
    let mut inner = lock(&shared);
    inner.backup = BackupView { folder: inner.backup.folder.clone(), has_password: true, ..Default::default() };
    inner.backup_due = true;
    Ok(inner.view())
}

/// The QR code for the phone and the tablet. A fresh one shuts out the devices connected before.
#[tauri::command]
fn pairing_code(shared: State<Shared>, fresh: bool) -> Result<Vec<String>, String> {
    let address = link::address().ok_or("Calculatorul nu este conectat la rețea.")?;
    let mut inner = lock(&shared);
    let key = match inner.link_key.filter(|_| !fresh) {
        Some(key) => key,
        None => {
            let key = link::new_key()?;
            settings::set_link_key(&link::key_text(&key))?;
            inner.link_key = Some(key);
            key
        }
    };
    link::pairing_code(&key, address)
}

/// For a diagnosis report without a valid VIN, or with another car's.
#[tauri::command]
fn set_scan_vin(shared: State<Shared>, id: String, vin: String) -> Result<View, String> {
    let mut inner = lock(&shared);
    inner.inbox.set_vin(&id, &vin)?;
    inner.scans = inner.inbox.waiting(now_ms());
    Ok(inner.view())
}

/// The inspector has read the warning.
#[tauri::command]
fn close_alert(app: AppHandle, shared: State<Shared>) {
    let alert = {
        let mut inner = lock(&shared);
        let alert = inner.alert.take();
        let _ = app.emit("state", inner.view());
        alert
    };
    // First, while Windows still lets the assistant choose who is next.
    if let Some(alert) = alert {
        sirar::focus(alert.window);
    }
    if let Some(window) = app.get_webview_window("alert") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn run_login(app: AppHandle, shared: State<Shared>, id: u64) -> View {
    start_login(app, shared.inner().clone(), id);
    lock(&shared).view()
}

pub fn run() {
    let dir = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("VehicleInspectionAssistant");
    let opened = Store::open(&dir).and_then(|mut store| {
        let cars = store.load()?;
        // The cars from before there was a history.
        if store.history()?.is_empty() {
            for car in cars.iter().filter(|c| c.done_at.is_none()) {
                if let Some(vin) = &car.vin {
                    store.identified(car.civ.as_deref(), vin, car.ready_at - WAIT_MS)?;
                }
            }
        }
        Ok((cars, store))
    });
    let (cars, store, save_error) = match opened {
        Ok((cars, store)) => (cars, Some(store), None),
        Err(e) => (Vec::new(), None, Some(format!("baza de date nu se deschide: {e}"))),
    };
    let settings: Settings = load_file(&dir, "settings");
    let backup = BackupView {
        folder: settings.backup_folder.as_ref().map(|f| f.to_string_lossy().into_owned()),
        has_password: matches!(settings::backup_password(), Ok(Some(_))),
        ..Default::default()
    };
    let link_key = settings::link_key().ok().flatten().and_then(|text| link::read_key(&text));
    let mut inner = Inner {
        board: Board { cars },
        store,
        known: Vec::new(),
        scans: Vec::new(),
        link_key,
        link: LinkView::default(),
        photographed: Vec::new(),
        alert: None,
        inbox: Inbox::new(dir.join("diagnosis")),
        operations: HashMap::new(),
        logins: HashMap::new(),
        no_stamp: HashSet::new(),
        windows: Vec::new(),
        photos: Photos::default(),
        settings,
        backup,
        backup_due: true,
        note: None,
        checks: Vec::new(),
        blocked_keys: Vec::new(),
        status: Status::NotRunning,
        watching: true,
        reporting: false,
        reports: 0,
        save_error,
        full_size: None,
        dir,
    };
    inner.learn_cars();
    inner.scans = inner.inbox.waiting(now_ms());
    let shared: Shared = Arc::new(Mutex::new(inner));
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
        .plugin(tauri_plugin_dialog::init())
        .manage(shared.clone())
        .on_window_event(|window, event| {
            // Closing keeps the countdowns and keys working; "Ieșire" in the tray quits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                // The warning closes only with its button.
                if window.label() == "main"
                    && let Some(window) = window.app_handle().get_webview_window("main")
                {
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
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || find_photos(handle, state));
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || receive(handle, state));
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || back_up(handle, state));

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
            close_alert,
            set_scan_vin,
            pairing_code,
            get_state,
            resize,
            remove_car,
            set_watching,
            set_reporting,
            save_profile,
            delete_profile,
            run_login,
            choose_photos_root,
            choose_backup_folder,
            set_backup_password
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use screen::{Kind, tests::node};

    #[test]
    fn a_car_is_saved_only_when_sirar_has_found_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        let (mut board, mut op) = (Board { cars: Vec::new() }, Operation::default());
        let typed = |civ: &str, vin: &str, card: &[&str]| {
            let mut page = vec![
                node(Kind::Text, "Identificare", ""),
                node(Kind::Edit, "Serie CIV", civ),
                node(Kind::Edit, "Număr identificare", vin),
                node(Kind::Other, "Caută", ""),
            ];
            page.extend(card.iter().map(|text| node(Kind::Other, text, "")));
            page
        };
        let mut look = |page: &[screen::Node], store: &mut Store| {
            let screen = screen::recognize(page);
            board.observe(&mut op, &screen, page, true, 0);
            keep_in_history(store, &mut op, &screen, page)
        };
        // Typed, with a mistake in it, and then not found.
        assert_eq!(look(&typed("K-123456", "WVWZZZ1JZ3W000007", &[]), &mut store), None);
        assert_eq!(look(&typed("K-123456", "WVWZZZ1JZ3W000007", &["Renunță"]), &mut store), None);
        assert_eq!(store.history().unwrap(), []);
        let found = typed("K-123456", "WVWZZZ1JZ3W000001", &["Începe identificarea", "Renunță"]);
        assert_eq!(look(&found, &mut store), Some(Ok(())));
        assert_eq!(look(&found, &mut store), None);
        let saved = [node(Kind::Text, "Identificare salvată", "")];
        assert_eq!(look(&saved, &mut store), None, "already there");
        let history = store.history().unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!((history[0].civ.as_deref(), history[0].vin.as_str()), (Some("K123456"), "WVWZZZ1JZ3W000001"));
        assert!(history[0].identified_at.is_some() && history[0].itp_at.is_none());
        assert_eq!(look(&[node(Kind::Text, "ITP salvat", "")], &mut store), None);
    }

    #[test]
    fn rests_longer_only_when_reading_is_slow() {
        let ms = Duration::from_millis;
        assert_eq!([0, 20, 100, 300, 9000].map(|t| rest(ms(t), false)), [500, 500, 500, 1500, 10_000].map(ms));
        assert_eq!([0, 20, 100].map(|t| rest(ms(t), true)), [30, 30, 100].map(ms));
    }
}
