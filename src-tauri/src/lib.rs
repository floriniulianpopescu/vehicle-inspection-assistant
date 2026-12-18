mod board;
mod probe;
mod screen;
mod sirar;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use board::{Board, Car};
use serde::Serialize;
use sirar::{Reader, Reading};
use tauri::{AppHandle, Emitter, Manager, State, UserAttentionType};

const POLL: Duration = Duration::from_secs(1);
/// Reading may take at most about 1/20 of the time, however slow the PC is.
const REST_FACTOR: u32 = 20;
const MAX_REPORTS: usize = 100;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Paused,
    Waiting,
    Reading,
    Unreadable,
}

struct Inner {
    board: Board,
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
            status: self.status,
            watching: self.watching,
            reporting: self.reporting,
            reports: self.reports,
            reports_dir: self.dir.join("probe").to_string_lossy().into_owned(),
            save_error: self.save_error.clone(),
        }
    }

    fn save(&mut self) {
        self.save_error = write_board(&self.dir, &self.board).err().map(|e| e.to_string());
    }
}

fn write_board(dir: &Path, board: &Board) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    // Written next to the old file and swapped in, so a crash cannot leave half a file.
    let temporary = dir.join("board.json.tmp");
    fs::write(&temporary, serde_json::to_vec(board)?)?;
    fs::rename(temporary, dir.join("board.json"))
}

fn load_board(dir: &Path) -> Board {
    let file = dir.join("board.json");
    let Ok(bytes) = fs::read(&file) else { return Board::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let _ = fs::rename(&file, dir.join("board.damaged.json"));
        Board::default()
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
                    Some(Reading::NotInFront) => Status::Waiting,
                    Some(Reading::Unreadable) => Status::Unreadable,
                    Some(Reading::Nodes(_)) => Status::Reading,
                };
                let mut changed = std::mem::replace(&mut inner.status, status) != status;
                if let Some(Reading::Nodes(nodes)) = &reading {
                    let screen = screen::recognize(nodes);
                    if inner.board.observe(&screen, nodes, now_ms()) {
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
                    // Flashes the taskbar button; does not take the focus from SIRAR.
                    let _ = window.request_user_attention(Some(UserAttentionType::Informational));
                }
            }
        }
        thread::sleep(Duration::from_secs(1));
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
    inner.status = if enabled { Status::Waiting } else { Status::Paused };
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

pub fn run() {
    let dir = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("VehicleInspectionAssistant");
    let shared: Shared = Arc::new(Mutex::new(Inner {
        board: load_board(&dir),
        status: Status::Waiting,
        watching: true,
        reporting: false,
        reports: 0,
        save_error: None,
        dir,
    }));
    tauri::Builder::default()
        .manage(shared.clone())
        .setup(move |app| {
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || watch(handle, state));
            let (handle, state) = (app.handle().clone(), shared.clone());
            thread::spawn(move || alert(handle, state));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            add_car,
            rename_car,
            remove_car,
            set_watching,
            set_reporting
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
