# Flow F01 — happy path, one car, two accounts in parallel

Source: session `2026-12-17_180656` (47 min, 4 cars, 477 screenshots, recorder `tools/observe.ps1`)
`[recording:2026-12-17_180656]`, plus the inspector's commentary `[verbal]`.
Plates, VINs, people and account names are left out on purpose. Cars are called A–D.

## When it happens / how often

Every car. A car goes through two separate SIRAR operations, **Identificare** and **ITP**.
They are usually done under **different inspector accounts on the same PC and the same
SIRAR window**, because the ITP cannot be saved until 20 minutes after the Identificare was
saved. Meanwhile the next car's Identificare runs under another account
`[recording]` `[verbal]` — high.

## What happened in the session

| Car | Identificare | ITP | AHK |
|-----|--------------|-----|-----|
| A (M1, diesel — opacity test) | 18:08–18:11, account 1 | first try 18:21 → blocked by the timer (9:53 left), cancelled; done 18:30–18:36, account 1 | Identificare without, ITP with |
| B (M1) | before the recording | 18:13–18:19, account 2 | without |
| C (M1) | 18:27–18:28, account 2 | first try 18:41 → blocked (7:28 left), waited; done 18:48–18:52, account 2 | with |

## Steps

Timings are from the recording; "manual" means without AHK.

| # | Screen | Inspector action | Where | Duration seen | Source |
|---|--------|------------------|-------|---------------|--------|
| 0 | S01 Autentificare (app start) | 4 fields: *Nume utilizator, Parolă, Cod SITP, Parolă SITP* → Autentificare | PC | once per app start | `[recording]` high |
| 0b | S02 Selectare certificat utilizator | pick one row of a list of digital certificates (one per inspector + one for the station) → *Selectează* | PC | — | `[recording]` high |
| 1 | S03 Operațiuni SITP (menu) | click **Identificare** (or **ITP**) | PC | — | `[recording]` high |
| 2 | S04 Autentificare inspector + S02 certificate | **every operation asks for the inspector login again** (same 4 fields + certificate). This is how the account is switched | PC | **~40 s manual** (18:13:29 → 18:14:10); ~5 s with the AHK login script | `[recording]` high |
| 3 | S05 Căutare vehicul | radio *Vehicul cu CIV / Mașină autopropulsată*; type **Serie CIV** + **Număr identificare** (VIN) → *Caută* | PC | — | `[recording]` high |
| 4 | S06 Identificare vehicul (dialog) | shows category + current ITP validity → **Începe identificarea** | PC | — | `[recording]` high |
| 5 | S07 Identificare form | vehicle data prefilled from RAR (CIV data, constructive data, CIV mentions); *Rezultat identificare* = Admis; **Pasul următor** → deficiencies → **Salvează rezultat identificare** | PC | ~1–3 min | `[recording]` high |
| 6 | S08 Identificare salvată | → **Tipărește raport ITP** → S09 Raport ITP (PDF preview) → print (native **Print** dialog, ~1 s) | PC | — | `[recording]` high |
| — | (20-minute timer starts at the moment Identificare is saved) | | | | `[recording]` high, see below |
| 7 | S04 again (other account or same) → S03 → **ITP** → S05 Căutare vehicul | CIV + VIN typed again (or filled by `10.Serii`) → *Caută* | PC | — | `[recording]` high |
| 7a | S10 Timer dialog | *"Durata realizării unui ITP pentru această categorie este de 20 minute. Datele vor putea fi înregistrate numai după epuizarea timpului necesar. Timp rămas: mm:ss"* — *Renunță* / *Continuă* (disabled until 00:00) | PC | up to 20 min | `[recording]` high |
| 8 | S11 ITP pas 1/5 | vehicle data prefilled; **Destinație ITP** (dropdown); **Indicație odometru** + **Confirmare indicație odometru** (warns if lower than the previous ITP); **person who brought the car**: Nume, Prenume, Serie CI | PC | — | `[recording]` high |
| 9 | S12 ITP pas 2/5 | **Rezultate test frâne**: coeficient frână de serviciu, coeficient frână de staționare, conformitate (dropdown); **Rezultate test emisii**: e.g. coeficient de opacitate, conformitate (dropdown). Typed by hand from the equipment printouts | PC | — | `[recording]` high |
| 10 | S13 ITP pas 3/5 | **Deficiențe tehnice** — *Adaugă deficiențe* (none in this session) | PC | — | `[recording]` high |
| 11 | S14 ITP pas 4/5 | **Capturi foto**: 6–8 mandatory uploads (vehicle photos + equipment listings). Each: *Încarcă* → Windows **Open** dialog → navigate to the car's folder → pick the file → Open | PC | **~35–40 s for all** | `[recording]` high |
| 12 | S15 ITP pas 5/5 Sumar | *Rezultat ITP* (e.g. Bun Tehnic), *Valabilitate ITP*, type **Număr de înmatriculare** (plate) → **Salvează rezultat ITP** | PC | — | `[recording]` high |
| 13 | S16 ITP salvat | shows plate, result, **Cod tranzacție** (10 chars), validity, **Serie folie** → *Continuă* | PC | — | `[recording]` high |
| 14 | S17 Certificat ITP | PDF preview → print (native Print dialog) → **Efectuează altă operațiune** → back to S03 | PC | — | `[recording]` high |
| 15 | Explorer | the car's photo folder is renamed with the transaction code (`7.paste` F1 = rename all to clipboard) | PC | — | `[recording]` medium |

## The 20-minute timer

- It counts from the **Identificare save**, not from the start of the ITP:
  car A saved at 18:11:43, at 18:21:50 the dialog showed 9:53 left (→ 18:31:43);
  car C saved at 18:28:31, at 18:41:04 it showed 7:28 left (→ 18:48:32) `[recording]` — high.
- It blocks **searching the car in ITP** (the *Continuă* button stays disabled), so the ITP
  steps cannot even start `[recording]` — high.
- Always 20 min for every inspection `[verbal]`. The dialog text says "for this category",
  so it may differ for other categories → Q-026. Only M1 cars were seen.

## Photo uploads (step 11)

Files come from `E:\Poze\folder poze ecoelectro\<year>\<month>\<day>\<PLATE>\`, already
named by type: `ansamblu_vehicul.jpg`, `stand_frane.jpg`, `compartiment_motor.jpg`,
`odometru.jpg`, `raport_<n>_<m>.png` (equipment listings) `[recording]` — high.
Mandatory slots seen: final photo with the whole vehicle and visible badge, brake-test area,
engine bay, odometer, listing frânare, listing poluare, listing OBD (some cars), listing
poluare GPL/GNC/GNL (LPG cars). Car A had 6, C had 7, B had 8 → depends on the vehicle
(fuel/OBD?) → Q-031.

## Differences with AutoHotkey on

- Login per operation drops from ~40 s to ~5 s (one keypress) `[recording]` — medium.
- `10.Serii` filled CIV + VIN on the ITP search for car C and showed a tooltip "press Caută
  yourself" `[recording]` — high.
- Once (18:27:06–18:27:18) the login sequence ended on the **Pachete folii** page instead of
  the operation; the inspector had to log in again (~10 s lost) → F-05.
- The Serii tooltip sits permanently over the top-left corner of SIRAR (logo area) `[recording]` — high.

## Open questions
Q-026, Q-029, Q-030, Q-031, Q-032 in `../open-questions.md`.
