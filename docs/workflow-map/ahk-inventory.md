# AutoHotkey inventory

Source: `C:\Users\Fujitsu\Desktop\script nou` on the station PC, read 2026-12-17 `[ahk]`.
Account names and passwords that appear in the scripts are **not** copied here on purpose.

All scripts are AutoHotkey v2. None of them uses `ControlSend`, `ControlClick` or control
names. They drive SIRAR with **absolute screen coordinates** (`CoordMode Screen`, 1920×1080,
100 % scaling, SIRAR maximized), `Send`/`SendText`, the clipboard, and **Windows OCR**
(`OCR.ahk` 2.0.0 library) to recognize screens and read values `[ahk]` — high.
Scripts are matched to SIRAR by window title `SIRAR` or `ahk_exe SIRAR.exe` `[ahk]` — high.

## Scripts that touch SIRAR

| Script | Hotkey | What it does | Compensates for | Risk class of what it automates |
|--------|--------|--------------|-----------------|--------------------------------|
| Login scripts, one per inspector (3 at the top level, more in the subfolders) | `PgUp` / `Home` / `Insert` (different per inspector) | Types username + 3 more login fields, Enter, then clicks 2–3 fixed points (y differs per inspector → probably picking an entry from a list, then OK) | Slow multi-field login, several inspectors sharing one PC | **Credential handling** — passwords stored in plain text in the `.ahk` files |
| `4.Tab +` | `Numpad+` | Sends `Tab` (only when SIRAR is active) | Typing numbers on the numpad without moving the hand to `Tab` | green |
| `numpad_enter_to_tab` (other station) | `NumpadEnter` | Sends `Tab` | same | green |
| `5.CLICK PASUL URMATOR` | `` ` `` | Clicks (189, 950) — the "next step" button | Button at the bottom-left of the screen, far from the hand | green (navigation) |
| `8.Printare Certificat` | `End` | 5 clicks with 0.8–1 s fixed sleeps, then "printed OK" message | Long click sequence to print the certificate | green/amber (printing; it reports success without checking) |
| `9.selectie` | double-click in SIRAR | Copies the double-clicked text, saves a full-screen PNG to `E:\Capturi SIRAR\<text>.png` | Keeping screenshots of SIRAR screens filed by a code | n/a (evidence capture). Screenshots hold personal data |
| `10.Serii` + `Serii_Core` | watches every 0.8 s; hooks `Click`/`Enter` on **Caută** | On the **Identificare** page, when the inspector presses Caută, it copies **Serie CIV** and **Număr identificare (VIN)**. Later, on the **ITP** page, if both fields are empty and the user is idle for 1 s, it types them in and reads them back to verify. It keeps the values per logged-in account (account read by OCR in the top-right corner) | **The same CIV + VIN must be typed twice** (Identificare, then ITP) | amber — data from documents, with checks. Writes a 5 MB `Serii_diagnostic.txt` log with CIV/VIN in plain text |
| `Odometru` | `Tab` on a screen containing "odometru" | OCRs the first orange box and types the value into the second | **Odometer is entered twice (confirmation field)** | **red?** — defeats a double-entry check. See Q-024 |
| `Valori noxe` (subfolder) | `F1` → menu of today's last 3 vehicles | OCRs equipment report images (brake tester, petrol/LPG gas analyzer, diesel opacimeter) from `Desktop\noxe frane\<year>\<month>\<day>\<vehicle>\` and types brake efficiency, CO, HC, lambda, k into SIRAR | Equipment results are **not** sent to SIRAR automatically; they are typed from the printouts | **red** — measurements. See Q-012, Q-025 |
| `Cronometru` (subfolder) | always on | OCRs the whole desktop every 3 s for a "time left" window, shows up to 3 countdowns in an always-on-top bar | SIRAR shows a time limit per ITP ("Timp rămas", "durata realizării", max ~30 min) and the inspector loses track | green |
| `CT` + `CT_Core` (other station) | key under `Esc` | On the "ITP salvat" message, OCRs plate + transaction code, finds the vehicle's photo folder in `PhotoX`, asks, then moves 4 photos into the archive `D:\Poze <year>` named with the code | Filing photos after the ITP is saved | green (files only; asks first) |

## Scripts that do not touch SIRAR

| Script | What it does |
|--------|--------------|
| `7.paste` | In File Explorer, `F1`: select all files, rename them to the clipboard text |
| `Diagnoza` | Every 5 s: converts a new PDF in Downloads to JPG (ImageMagick), matches it to the vehicle folder by timestamp, prints the PDF, files the JPG |
| `Stampile` | Every 3 s: renames equipment report images (`raport_1_1` → `Frane`, …) and stamps them with the inspector's stamp image |

## What the scripts tell us about the workflow

- Pages seen through OCR: **Identificare**, **ITP** (with a field labelled "Odometru"), a
  "time left" dialog, an **"ITP salvat"** message showing plate and transaction code (10
  alphanumeric characters) `[ahk]` — medium.
- Several inspectors log into SIRAR on the **same PC**. The Serii script reads which account
  is shown in the top-right corner `[ahk]` — medium. See Q-017.
- Equipment data (brake tester, gas analyzer, opacimeter) arrives as report images or PDFs
  on the desktop, not in SIRAR `[ahk]` — low (inferred). See Q-012.
- Fragility: everything breaks if the resolution, scaling, window position, theme or a
  label changes. A text file in one station's folder is literally named
  "REZOLUTIE 1920X1080 CU SCALING 100%" `[ahk]` — high.
