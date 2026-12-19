# Flow F02 — target flow with the assistant

Source: the owner's walkthrough, 2026-12-18 `[verbal]`. SIRAR screens that also appear in
`F01-happy-path.md` are high confidence; anything only here is low until seen in a recording.
All of it was built on 2026-12-18 (`src-tauri/src/assist.rs`) and **not yet tried on the real
SIRAR**. The answers behind each choice are in `../open-questions.md`.

## Login (app start, and again before every operation)

| # | Screen | Inspector | Assistant |
|---|--------|-----------|-----------|
| L1 | 4 login fields | presses the login key/button | fills in, presses "Autentificare" (built) |
| L2 | List of inspectors | — | picks the configured one, "Selectează" (built) |
| L3 | List of stations | — | picks the configured one, "Selectează" (built) |

## Identificare

| # | Screen | Inspector | Assistant |
|---|--------|-----------|-----------|
| I1 | Operațiuni SITP | presses "Identificare", then login L1–L3 | L1–L3 |
| I2 | Search ("Vehicul cu CIV" preselected) | types Serie CIV + Număr identificare, presses "Caută" | fills in what it knows; covers SIRAR with a warning if the car had an ITP here in the last 5 months Q-060 |
| I3 | Result card: found or not | "Începe identificarea" or "Renunță" | if found, saves CIV + VIN in the history Q-039 |
| I4 | Vehicle data | checks it, "Pasul următor" or "Renunță" | — |
| I5 | Deficiențe identificare | fills in, "Salvează rezultat identificare" or "Renunță" | — |
| I6 | Card "Identificare salvată" | — | starts 20 min; presses "Tipărește raport ITP" Q-040 |
| I7 | Card "Raport ITP" | — | presses print; in the Windows dialog picks the active printer and prints Q-040 |
| I8 | Back on the card | "Efectuează ITP" | — |

## ITP

| # | Screen | Inspector | Assistant |
|---|--------|-----------|-----------|
| T1 | Login card | presses the login key/button | L1–L3 |
| T2 | Search | types the whole Serie CIV, **or** the last 4 of Număr identificare | fills in the rest from the Identificare Q-039 |
| T3 | Timer card (20 minutes) | waits; works on other cars meanwhile | counts down, notifies (built) |
| T4 | Timer card at 00:00 | "Continuă" | — |
| T5 | Step 1 | types Indicație odometru, Tab | copies it to "Confirmare indicație odometru" Q-035 |
| T6 | Step 1 | — | finds today's photo folder by the odometer value Q-036; stamps the reports for the logged-in inspector Q-056 |
| T7 | Step 1 | Nume, Prenume, Serie CI; sometimes Destinație ITP; "Pasul următor" | — |
| T8 | Step 2 | checks; may add "Coduri DTC"; "Pasul următor" | fills brake and emission values from the report PNGs; selects "Rezultatele sunt conforme" Q-034 |
| T9 | Step 3 Deficiențe tehnice | fills in, "Pasul următor" | — |
| T10 | Step 4 photos | checks, "Pasul următor" | for each "Fotografie obligatorie": "Încarcă", picks the matching file Q-041 |
| T11 | Step 5 | checks, "Salvează rezultat ITP" | fills in Număr de înmatriculare; leaves Număr de înregistrare empty |
| T12 | Card "ITP salvat" | — | saves a screenshot in the car's folder, then renames every file in it with the code after "Cod tranzacție" Q-042 |
| T13 | "Continuă" → Certificat ITP | "Continuă" | prints as in I7 Q-040 |
| T14 | Certificat ITP | "Efectuează altă operațiune" | — |

## Photo folder

Inside the folder of the current day, per plate. Photos by name `[verbal]` 2026-12-18 — high:
`ansamblu_vehicul.jpg` ("Captură foto la finalul ITP cu ansamblu vehicul cu ecusonul vizibil"),
`stand_frane.jpg` ("zona stand frânare"), `compartiment_motor.jpg`, `odometru.jpg`. Report pictures are recognized by their text:
"Stand frână - SFR1" (brakes), "Analizor gaze - AG001" or "Opacimetru - OP001" (emissions), and "Raport de diagnostic
al vehiculului" (OBD). Since 2026-12-18 its pages are uploaded in T10: page 1 to "Listing OBD", the next
to "Listing suplimentar 1" and 2 `[verbal]` — low: the recorded page shows "Captură foto suplimentară 1",
not yet a "Listing suplimentar".

## Several cars at once

Cars overlap, each in its own SIRAR window with another login `[verbal]` — low. F01 shows
one window with a new login per operation `[recording]` — high. → Q-037, Q-038
