# vehicle-inspection-assistant

"Asistent ITP": a small always-on-top Windows window for inspectors working in SIRAR.
Tauri 2 + Rust + React, like the other two apps in the suite. Interface in Romanian.

## What it does

- **Car board (A-08).** Shows each car waiting for its ITP with a 20-minute countdown.
  Cars are named by the last 6 characters of their VIN, never by the plate. The CIV is shown only
  if the VIN was not read.
  When a car becomes available it turns green, beeps and flashes the taskbar button.
- **Two sizes.** It starts with the full window; **Restrânge** switches to a small one with only
  the timers, as high as the cars waiting (up to three, the rest scroll), and **Extinde** back.
- **One-key login (A-10).** In **Configurare**, add a button per inspector: key, user,
  password, station code, station password, and the names of the two certificates. With
  SIRAR's login open, the key (or the button in the window) fills in the 4 fields, presses
  "Autentificare", then "Selectează" next to the inspector's and the station's certificate.
- **Works in the background.** Closing the window leaves it in the tray (**Ieșire** there
  quits). It comes back by itself, without taking the focus, when a car is available.
- **Finds and reads the SIRAR window** once a second, also behind other windows, through
  Windows UI Automation. Only a saved Identificare adds a car; SIRAR's own "Timp rămas" dialog
  corrects its countdown, and a saved ITP marks it done.
- **Follows every SIRAR window** and shows what it recognized in each: operation, car, odometer
  and photo folder (or why there is none). An operation starts over at the login, in the menu
  (also after "Renunță") and at a new search.
- **Diagnostic:** saves the structure of SIRAR's screens with the data masked (below).

- **Helps on each ITP screen** (`docs/workflow-map/flows/F02-assisted-flow.md`), in the active
  SIRAR window only:
  - search: from the CIV, or the last 4 of the VIN, fills in the rest of a car already identified
  - prints Raport ITP and Certificat ITP once, on the default printer, after the PDF has loaded
  - copies the odometer to its confirmation box and finds the car's photo folder by it
  - stamps the reports named `raport…` in that folder, and every page of the diagnosis report, with the stamp of
    the inspector who logged in: the one with the same name as the login button in the suite's
    stamp app, at its saved position. A diagnosis page has another shape: there the stamp keeps its
    proportion and distance from the bottom right corner, and moves up if there is text. The original goes to the Recycle Bin. Nothing is stamped
    twice, or after a login without the assistant's button
  - fills in brake and emission values read from the reports; selects "Rezultatele sunt
    conforme" for each only if the report says "Admis" and the values meet the RNTR 1 limits
  - shows every filled-in value against its RNTR 1 limit, also when the inspector changes it
  - uploads the photos and reports: one at a time, up to 3 tries
    each, with nothing to press. A click on the assistant does not stop it; another program in front does. `uploads.log`, next to `cars.db`, says how each went
  - fills in the plate, saves a screenshot of "ITP salvat", and renames every file in the car's
    folder to `CODE (1).jpg`, `CODE (2).png`… with the transaction code from that card. If a file was
    in use, a double-click on the code tries again

- **Car with a recent ITP:** if the CIV or VIN typed at an Identificare belongs to a car whose ITP was
  saved here less than 5 calendar months ago, a red warning covers the SIRAR window until "Am înțeles"
  is pressed. It knows only the ITPs in this PC's history, and does not know their result

It never presses "Caută", "Pasul următor", "Continuă" or "Salvează…". It tries each thing once
per operation and leaves boxes that already have a value alone. If anything is missing or
unclear it leaves it to the inspector and says so.

- **Phone and tablet** (Configurare, "Arată codul QR"): the Android app in `../vehicle-inspection-diagnosis`
  sends VINs read from a photo and X-PRO5 diagnosis reports, as PNG pages. Received on port 47815
  (TCP, and UDP to be found again when the PC's address changes), only from the local network, and
  only once a QR code was made. Everything is encrypted with the key in that code. The assistant
  itself sends nothing except its answers.
  - a photographed VIN is kept until the assistant closes, not in the database; at the Identificare
    the last 4 fill it in, and the CIV typed there is remembered. For a car seen before, the last 4 fill in both. A new CIV replaces the old
  - diagnosis pages wait in `diagnosis/` until the ITP shows the car's VIN and the folder is found
    by the odometer. Page 1 goes to "Listing OBD", the next ones to "Listing suplimentar 1" and 2,
    only if there is a "Listing OBD". Reports not matched are deleted after 30 days

**Oprește** pauses everything except the login keys.

**First tried on the real SIRAR on 2026-12-18.** Every screen of the flow is readable
through UI Automation (Q-022), and the code follows the structure reports from that day. Filling in
the ITP steps has not been confirmed on the station yet.

## Opening it on the station PC

Double-click **`Asistent ITP.bat`** in the project folder. The first time, and after a `git pull`, it
builds the app first; otherwise it opens at once, with no console window. For an icon on the desktop:
right-click the file, Send to, Desktop (create shortcut).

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

`%LOCALAPPDATA%\VehicleInspectionAssistant\cars.db`: cars in progress, with CIV and VIN,
encrypted for the current Windows user. When the ITP is saved only the CIV and the
last 6 characters of the VIN stay, for 5 more minutes; unfinished
cars after 30 days. Text boxes are never read on
a login screen, except to check the user and station code the assistant has just filled in.
Password boxes are never read at all.

The same file holds the **history**, in the table `history`: CIV, VIN, when SIRAR found the car at the Identificare, when the
ITP was saved, and the transaction code of every car. Also encrypted, kept for good, and not shown in
the window.
To read it: `bun tools/show-cars.ts`, as the same Windows user on the same PC.

**Backup** (Configurare, Copia de siguranță): the history is copied after every change to
`masini-ITP.backup` in a folder of choice, encrypted with the inspector's own password (scrypt,
AES-256-GCM). `bun tools/show-cars.ts "<file>"` opens it on any PC. On a new Windows, choosing the same
folder and password brings the cars back; a copy with another password is kept under another name. The
password is in Windows Credential Manager, and nowhere else.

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
| `src-tauri/src/assist.rs` | Decides what to do on each screen |
| `src-tauri/src/limits.rs` | The official limits (RNTR 1, annexes 11 and 13) |
| `src-tauri/src/reports.rs`, `ocr.rs` | Read the equipment reports |
| `src-tauri/src/folders.rs` | Finds the car's folder, picks and renames files |
| `src-tauri/src/stamp.rs` | Stamps the reports for the inspector who logged in |
| `src-tauri/src/link.rs` | Receives from the phone and the tablet |
| `src-tauri/src/diagnosis.rs` | Keeps the diagnosis reports until their car's folder is known |
| `src-tauri/src/store.rs` | The encrypted car database |
| `src-tauri/src/backup.rs` | The password-protected copy of the history |
| `src-tauri/src/probe.rs` | Masked structure reports |

`tools/observe.ps1` is the discovery recorder used on 2026-12-17. The evidence behind the
design is in `docs/`.
