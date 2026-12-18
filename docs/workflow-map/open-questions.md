# Open questions

Status: **open**, **answered** (with source and date), **dropped**.

## The RAR app
- **Q-001** answered 2026-12-17 — `SIRAR.exe`, window title `SIRAR`. It is an **Electron** app ("sirar-web", Chromium-based), installed per-user in `%LOCALAPPDATA%\Programs\sirar-web`, started from an `.exe` `[install]` `[verbal]` — high. Not elevated `[verbal]` — low (confirm with the probe). An older NW.js client "SIRAR-3.0" (`SIRAR-Launcher.exe` in `%APPDATA%\aplicatiiRAR\rar-sitp`, v1.0.21) is still installed `[install]` → Q-021. The UIA probe is still to be run → Q-022.
- **Q-002** partly answered — Updates itself (electron-updater) from `https://sitp.rarom.ro/client-app-updater/artifacts/` `[install]` — high. Program files are dated 2026-12-14, so the last update came 3 days before this note `[install]` — high. Still open: how often it updates, whether anything announces changes, and whether an update can be postponed.
- **Q-004** answered 2026-12-17 — A local Electron shell. The UI is HTML rendered by Chromium, and the data comes from the RAR server `sitp.rarom.ro` `[install]` `[screenshot:claude-2026-12-17]` — high. No Citrix/RDP.

## Compliance
- **Q-003** answered 2026-12-17: **no** — the client expects measurement entry from PNGs later (Q-025) `[verbal]`. Original question: Do clients accept the line "the tool never enters results/verdicts and never submits"? Are they hoping for more? (Today `Valori noxe.ahk` and `Odometru.ahk` already enter measurements → Q-024, Q-025.)
- **Q-005** open — Has anyone read RAR's terms regarding third-party software / automated input? Are the AHK scripts tolerated or just unnoticed?
- **Q-006** open — Can RAR see entry timestamps? Could fast entry look like fraud? Who carries that risk?
- **Q-007** open — Has the station owner agreed to recording, and have inspectors been informed (GDPR / Law 190/2018 art. 5)? Who signs the DPA?

## AutoHotkey
- **Q-008** partly answered — The scripts have been read; see `ahk-inventory.md` `[ahk]`. Still open: which scripts actually run today, at which stations, and what breaks most often.
- **Q-009** partly answered — See `ahk-inventory.md`, column "Compensates for" `[ahk]` — low (inferred). Confirm each row verbally.

## Workflow
- **Q-010** open — Walkthrough of one vehicle, arrival → leaving, minutes per step, PC vs. pit.
- **Q-011** open — Source of each value typed into RAR (talon, CIV, ID card, equipment printout, Excel, our app).
- **Q-012** answered 2026-12-17 — Typed by hand in ITP step 2/5 ("Rezultate test frâne", "Rezultate test emisii") from the equipment printouts `[recording:2026-12-17_180656]` — high. Original question: Is equipment data (brake tester, gas analyzer, opacimeter) sent to RAR automatically or typed by hand? Evidence: `Valori noxe.ahk` types these values from report images, so they are probably typed `[ahk]` — low.
- **Q-013** open — Variants: retest, failed inspection, vehicle categories, first ITP, foreign/temporary plates, correcting a mistake.

## Environment
- **Q-014** open — Windows version/build, DPI scaling, monitors, hardware age. (Scripts assume 1920×1080 at 100 % `[ahk]`; this PC runs Windows 10 Home 19045.)
- **Q-015** open — Antivirus product, who has admin, domain-joined?, internet connection, station IT rules (VPN / remote tools allowed?). TeamViewer is installed on this PC `[install]`.
- **Q-016** open — Other software running alongside. Installed on this PC: PhotoX, Vehicle Inspection Stamp, `vehicle-inspection`, TeamViewer, ImageMagick (used by `Diagnoza.ahk`) `[install]`.

## Business scope
- **Q-017** open — One station or a product for many? Inspectors per PC? Shared accounts? (Several inspector accounts are used on one PC `[ahk]`; scripts exist for at least two stations `[ahk]`.)
- **Q-018** open — How does this relate to `vehicle-inspection`? Does it already hold customer/vehicle data that could feed the RAR app?
- **Q-019** open — Who updates and supports the assistant on station PCs when RAR changes a screen?
- **Q-020** open — Has anyone watched an inspector work at the PC for a full shift?

## New (2026-12-17, from the AHK scripts and install folders)
- **Q-021** open — Is the old NW.js client "SIRAR-3.0" still used for anything, or only `SIRAR.exe` (sirar-web)?
- **Q-022** open — Does SIRAR expose its controls to UI Automation? Electron usually does once an accessibility client connects. Check with Accessibility Insights on Identificare, ITP, the time-left dialog, "ITP salvat", Raport ITP. Since v0.1 the assistant can save this itself: Diagnostic → "Salvează structura ecranelor SIRAR" (see `README.md`). A-01, A-06, A-07, A-09 and A-10 wait for the answer.
- **Q-023** partly answered 2026-12-17 — The login has 4 fields (Nume utilizator, Parolă, Cod SITP, Parolă SITP), followed by "Selectare certificat utilizator/SITP" (a list of digital certificates, one per inspector plus the station's). **Every operation (Identificare, ITP) asks for this login again**, and that is how the account is switched `[recording:2026-12-17_180656]` — high. Two lists appear one after the other, first the user, then the station `[verbal]` 2026-12-18 — medium (with the recording). Still open: the exact titles of the two lists as SIRAR exposes them (the assistant expects "utilizator" and "SITP" or "stație"), the plain-text passwords in the scripts, and whether the certificates are tokens/USB keys or installed files. Original question: Login: what are the login fields, and what is the list the scripts click in after Enter? How do inspectors switch accounts on one PC? Passwords are stored in plain text in the login scripts — is that known and accepted?
- **Q-024** decided 2026-12-17 — The assistant types only the first box ("Indicație odometru"); the inspector always types the confirmation box `[verbal]`. Source of the value (odometer photo OCR, external service, previous ITP?) still to be decided. Original question: The odometer is typed twice (a confirmation field), and `Odometru.ahk` copies the first value into the second by OCR. If RAR means the second box as an independent re-entry check, automating it is red, not amber.
- **Q-025** decided 2026-12-17 — The owner allows typing measurement values (never advancing or saving; the inspector checks them). See `../plan.md` working rule 3. Earlier note: The client wants the assistant, at some point, to read the brake/emission values from the equipment report PNGs (OCR) and **type them into ITP step 2/5**; they will say when `[verbal]`. This conflicts with the current project rule ("never enters inspection results") — see `../plan.md` "Working rules". The rule stays in force until the owner changes it explicitly, together with the safeguards (A-06). Original question: `Valori noxe.ahk` types brake and emissions measurements into SIRAR from OCR of equipment reports. Is it used in production? Under the current plan this is red. What do the clients expect the new assistant to do here? (links Q-003, Q-006)
- **Q-026** answered 2026-12-17 (see `flows/F01-happy-path.md`) — The timer counts from the **Identificare save** and blocks the ITP vehicle search until it runs out `[recording:2026-12-17_180656]` — high. Earlier notes: RAR sets a **minimum of 20 minutes** per usual inspection. Until it has passed, the inspection procedure cannot be finished `[verbal]` — low. Meanwhile the next car's **Identificare is done under another inspector account** `[verbal]` — low. This explains the several login scripts, the per-account memory in `10.Serii`, and up to 3 countdowns in `Cronometru` `[ahk]`, so the parallel-cars pattern is medium. It is **always a minimum of 20 minutes, for every inspection** (does not vary by category or type) `[verbal]` 2026-12-17 — low (one source; confirm from the recording / RAR rules). Still open: which button or step is blocked exactly (to see in session 2026-12-17_180656); is it 20 min from Identificare, or from the start of the ITP?
- **Q-029** partly answered — Same SIRAR window, re-login per operation (see Q-023); up to 2 cars in parallel were seen `[recording]` — high. Account switching: how do inspectors switch between accounts on one PC (log out/in, several SIRAR windows, several Windows users)? How many cars are in progress at the same time at most? Must the account that did Identificare be the same one that finishes the ITP? (links Q-017, Q-023)
- **Q-027** open — Where do equipment reports come from (which equipment software, PDFs in Downloads, images in `Desktop\noxe frane`)? How do PhotoX, Vehicle Inspection Stamp and our `vehicle-inspection` app fit in?
- **Q-030** answered 2026-12-17 — The inspector has never seen a time other than 20 min, for any category `[verbal]` — low (only M1 seen in a recording).
- **Q-031** partly answered 2026-12-17 — The per-plate photo folder with standard file names is created by **an external service** (not our app, not the inspector) `[verbal]` — low. Still open: which service, how it gets the plate, whether it is reliable enough for the assistant to depend on, and what decides 6/7/8 mandatory uploads. Original question: The number of mandatory photo/listing uploads was 6, 7 and 8 for the three cars. What decides it (fuel type, OBD, LPG)? Who creates the per-plate folder in `E:\Poze\folder poze ecoelectro\…` with files already named `ansamblu_vehicul.jpg`, `stand_frane.jpg`…: our `vehicle-inspection` app, PhotoX, or the inspector? (links Q-018, Q-027)
- **Q-032** open — On 2026-12-17 at 18:27 the AHK login sequence ended on the **Pachete folii** page. Does this happen often? (F-05)
- **Q-033** open — Step 2/5 (brakes, emissions) was typed by hand from the printouts during the session (`Valori noxe` was not running). Which stations use `Valori noxe`, if any? (links Q-025)
- **Q-028** open — `Serii_diagnostic.txt` (5 MB, ~52 k lines since 2026-10-29) and `E:\Capturi SIRAR` keep VIN/CIV values and full-screen screenshots in plain text on the station PC. Retention? (GDPR, links Q-007)

## New (2026-12-18, from the owner's walkthrough, `flows/F02-assisted-flow.md`)
- **Q-034** open — Auto-selecting "Rezultatele sunt conforme" is a verdict, which the current rules forbid. Who declares it, and what happens when a value is out of limits?
- **Q-035** open — Reopens Q-024: Tab should copy the odometer into the confirmation box `[verbal]` 2026-12-18, but on 2026-12-17 the decision was that the inspector always types it.
- **Q-036** open — Matching the photo folder to the car: what do the report PNGs contain (VIN, plate, odometer, date)? Which root folder: `E:\Poze\folder poze ecoelectro` or `Desktop\noxe frane`?
- **Q-037** open — Can SIRAR be open in several windows at once? Sources disagree: `[recording]` one window, `[verbal]` several.
- **Q-038** open — With overlapping cars, does each inspector inspect their own car and use their own login? (links Q-006, Q-017)
- **Q-039** open — Filling in CIV/VIN needs both kept in full on the PC until the ITP is saved (today only the last 6 characters of the VIN). Accepted? For how long? (GDPR, links Q-028)
- **Q-040** open — Printing: which printer, how many copies, special paper for the certificate, what to do when it fails?
- **Q-041** open — Which file goes to which upload slot, and what if one is missing?
- **Q-042** open — After the ITP: rename the files, the folder, or both, and to what exactly?
- **Q-043** open — Does the login built on 2026-12-18 work on the real SIRAR? Everything else uses the same technique (links Q-022).
