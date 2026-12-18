# vehicle-inspection-assistant

"Asistent ITP": a small always-on-top Windows window for inspectors working in SIRAR.
Tauri 2 + Rust + React, like the other two apps in the suite. Interface in Romanian.

## What version 0.1 does

- **Car board (A-08).** Shows each car waiting for its ITP with a 20-minute countdown.
  When a car becomes available it turns green, beeps and flashes the taskbar button.
- **Reads SIRAR** once a second, only while SIRAR is in front, through Windows UI
  Automation. It adds a car when an Identificare is saved, corrects the countdown from
  SIRAR's own "Timp rămas" dialog, and marks the car when the ITP is saved.
- **Works without reading SIRAR:** type the plate and press **Pornește 20 min** right
  after saving the Identificare.
- **Diagnostic:** saves the structure of SIRAR's screens with the data masked (below).

It never clicks, types, or moves the focus in SIRAR. It sends nothing over the network.

**Not tested against the real SIRAR yet.** The screen labels come from screenshots, and
whether SIRAR exposes its fields to UI Automation is still open (Q-022).

## First test on the station PC

1. Copy `vehicle-inspection-assistant.exe` to the PC and start it. It is not signed, so
   SmartScreen may warn about it.
2. Open **Diagnostic** and tick **Salvează structura ecranelor SIRAR**.
3. Do one full car: Identificare, the timer dialog, ITP, "ITP salvat".
   Check that the status says "Urmăresc SIRAR" and that SIRAR does not feel slower.
4. Untick it. Read through the `.txt` files in
   `%LOCALAPPDATA%\VehicleInspectionAssistant\probe` before sharing them: values are never
   written and unknown words are masked, but check for anything personal.

## Data kept on the PC

`%LOCALAPPDATA%\VehicleInspectionAssistant\board.json`: the label typed by the inspector,
the last 6 characters of the chassis number, and times. Finished cars are dropped after
5 minutes, the others 12 hours after they became available. Text boxes are never read on
a login screen, and password boxes are never read at all.

## Development

    bun install
    cargo test --manifest-path src-tauri/Cargo.toml   # screen and timer logic, runs on Linux
    scripts/build-windows.sh                          # Windows exe, built on Linux

| File | Contents |
|------|----------|
| `src-tauri/src/sirar.rs` | Finds and reads the SIRAR window (Windows only) |
| `src-tauri/src/screen.rs` | Recognizes the screen, the time left and the chassis number |
| `src-tauri/src/board.rs` | The cars and their countdowns |
| `src-tauri/src/probe.rs` | Masked structure reports |

`tools/observe.ps1` is the discovery recorder used on 2026-12-17. The evidence behind the
design is in `docs/`.
