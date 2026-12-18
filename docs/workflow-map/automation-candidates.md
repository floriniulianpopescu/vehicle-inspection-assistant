# Automation candidates

Risk classes:
- **green** — navigation, admin, dismissing known dialogs, consistency checks. No data the
  inspector is accountable for.
- **amber** — data entry from documents (talon, CIV, ID card, our own app). Assistant
  prepares it; the inspector reviews and confirms.
- **orange** — measurement values typed from equipment reports (decided 2026-12-17). The
  assistant types them; it **never advances or saves**, and the inspector checks them
  against reality before moving on. Safeguards are in `../plan.md`, working rule 3.
- **red** — verdicts (Rezultat, Conformitate dropdowns, deficiencies), advancing a step,
  saving, submission. **Never automated.**

| ID | Candidate | Screen(s) | Replaces AHK? | Time saved / vehicle | Risk | Evidence | Status |
|----|-----------|-----------|---------------|----------------------|------|----------|--------|
| A-01 | Fill CIV + VIN on the ITP page from what was typed on Identificare (replaces `10.Serii`) | Identificare → ITP | yes | ? | amber | `[ahk]` | candidate |
| A-02 | Countdown overlay for the per-ITP time limit (replaces `Cronometru`) | time-left dialog | yes | ? | green | `[ahk]` | candidate |
| A-03 | "Next step" / print-certificate shortcuts that find the button instead of clicking fixed coordinates (replaces `5.CLICK PASUL URMATOR`, `8.Printare Certificat`) | ITP, Certificat | yes | ? | green | `[ahk]` | candidate — only as a hotkey the inspector presses; never fired by the assistant itself (plan rule 3) |
| A-04 | File photos/reports under the plate + transaction code after "ITP salvat" (replaces `CT`, `Stampile`, `Diagnoza`, `9.selectie`) | ITP salvat | yes | ? | green | `[ahk]` | candidate |
| A-05 | Login helper using Windows Credential Manager instead of plain-text passwords (replaces the per-inspector login scripts) | Login | yes | ? | amber (credentials) | `[ahk]` | candidate → Q-023 |
| A-06 | Read brake + emission values from the equipment report PNGs (OCR) and type them into ITP step 2/5; show the source report next to them; never press "Pasul următor" (replaces `Valori noxe`) | ITP pas 2/5 | yes | ? | orange | `[ahk]` `[verbal]` `[recording]` | approved 2026-12-17 with human check; timing set by client → Q-025 |
| A-07 | Odometer: type "Indicație odometru" only; the confirmation box stays with the inspector (`Odometru.ahk` filled both — not carried over) | ITP pas 1/5 | partly (`Odometru`) | ? | orange | `[ahk]` `[verbal]` | decided 2026-12-17 → Q-024 |
| A-08 | **Car board**: list of cars in progress (account, plate, Identificare saved at, countdown to "ITP possible", step reached), with a notification when a car becomes available. Read-only from SIRAR screens | all | replaces `Cronometru`, beyond it | avoids early ITP searches (F-06) | green | `[recording]` | built in v0.1, not yet tested on a station (no account or step shown yet) |
| A-09 | Photo uploads: for each upload slot, pre-select the matching file from the car's folder in the Open dialog (inspector still presses Open) | ITP pas 4/5 | no (manual today) | ~20–30 s / car | amber (files the inspector is accountable for) | `[recording]` | candidate |
| A-10 | One-key login per operation: fill the 4 fields from Windows Credential Manager and pick the right certificate **by name**, not by row position | Autentificare inspector + certificate | yes (login scripts) | ~35 s / operation, 2 operations / car | amber (credentials) | `[recording]` `[ahk]` | built 2026-12-18, not yet tested on a station; supersedes A-05 |
| A-11 | After "ITP salvat": read the transaction code and rename/archive the car's folder (no clipboard tricks) | ITP salvat | yes (`7.paste`, `CT`) | ~10 s / car | green | `[recording]` `[ahk]` | candidate |
| A-12 | **Later, owner asked to be reminded:** read Serie CIV + Număr identificare from a JPG sent by an external service and fill in the Identificare search | Identificare search | no | ? | amber | `[verbal]` 2026-12-18 | built 2026-12-18 for the VIN, from the phone; the CIV is typed once and remembered. Not yet tried at the station |
| A-13 | Print Raport ITP and Certificat ITP without clicks | Raport ITP, Certificat ITP | yes (`8.Printare Certificat`) | ? | amber | `[verbal]` 2026-12-18 | requested → Q-040 |
| A-14 | Compare the filled-in values with a list of official limits and show a tip before the inspector goes on | ITP pas 2/5 | no | — | green | `[verbal]` 2026-12-18 | built 2026-12-18 from RNTR 1, annexes 11 and 13 (`limits.rs`); not yet tested on a station |
