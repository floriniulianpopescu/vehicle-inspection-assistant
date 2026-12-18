# vehicle-inspection-assistant

"Asistent ITP": a small always-on-top Windows window for inspectors working in SIRAR.
Tauri 2 + Rust + React, like the other two apps in the suite. Interface in Romanian.

## What it does

- **Car board (A-08).** Shows each car waiting for its ITP with a 20-minute countdown.
  When a car becomes available it turns green, beeps and flashes the taskbar button.
- **One-key login (A-10).** In **Configurare**, add a button per inspector: key, user,
  password, station code, station password, and the names of the two certificates. With
  SIRAR's login open, the key (or the button in the window) fills in the 4 fields, presses
  "Autentificare", then picks the inspector's certificate and the station's certificate.
- **Works in the background.** Closing the window leaves it in the tray (**Ieșire** there
  quits). It comes back by itself, without taking the focus, when a car is available.
- **Finds and reads the SIRAR window** once a second, also behind other windows, through
  Windows UI Automation. It adds a car when an Identificare is saved, corrects the countdown from
  SIRAR's own "Timp rămas" dialog, and marks the car when the ITP is saved.
- **Works without reading SIRAR:** type the plate and press **Pornește 20 min** right
  after saving the Identificare.
- **Diagnostic:** saves the structure of SIRAR's screens with the data masked (below).

In SIRAR it fills only the 4 login fields and presses only "Autentificare" and
"Selectează" (enforced in `sirar.rs`), and only after the inspector presses a key or button.
Each step is done once per press, so a wrong password is never retried. If a certificate
name matches several rows, or the choice cannot be confirmed, it stops and says so.
It sends nothing over the network.

**Not tested against the real SIRAR yet.** The screen labels come from screenshots, and
whether SIRAR exposes its fields to UI Automation is still open (Q-022).

## First test on the station PC

1. Copy `vehicle-inspection-assistant.exe` to the PC and start it. It is not signed, so
   SmartScreen may warn about it.
2. Open **Diagnostic** and tick **Salvează structura ecranelor SIRAR**.
3. Do one full car: Identificare, the timer dialog, ITP, "ITP salvat".
   Check that the status says "Urmăresc SIRAR" and that SIRAR does not feel slower.
   Close the old AutoHotkey login scripts first if they use the same keys.
4. Untick it. Read through the `.txt` files in
   `%LOCALAPPDATA%\VehicleInspectionAssistant\probe` before sharing them: values are never
   written and unknown words are masked, but check for anything personal.

## Data kept on the PC

`%LOCALAPPDATA%\VehicleInspectionAssistant\board.json`: the label typed by the inspector,
the last 6 characters of the chassis number, and times. Finished cars are dropped after
5 minutes, the others 12 hours after they became available. Text boxes are never read on
a login screen, except to check the user and station code the assistant has just filled in.
Password boxes are never read at all.

`settings.json`, in the same folder: the login buttons, without passwords. Passwords are in
Windows Credential Manager under `VehicleInspectionAssistant`. As with the old scripts,
anyone at the unlocked PC can log in as any configured inspector.

## Development

    bun install
    cargo test --manifest-path src-tauri/Cargo.toml   # screen and timer logic, runs on Linux
    scripts/build-windows.sh                          # Windows exe, built on Linux

| File | Contents |
|------|----------|
| `src-tauri/src/sirar.rs` | Finds, reads and fills in the SIRAR window (Windows only) |
| `src-tauri/src/login.rs` | Decides each login step |
| `src-tauri/src/settings.rs` | The login buttons, keys and passwords |
| `src-tauri/src/screen.rs` | Recognizes the screen, the time left and the chassis number |
| `src-tauri/src/board.rs` | The cars and their countdowns |
| `src-tauri/src/probe.rs` | Masked structure reports |

`tools/observe.ps1` is the discovery recorder used on 2026-12-17. The evidence behind the
design is in `docs/`.
