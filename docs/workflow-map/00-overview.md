# Overview — one ITP session

Status: **partly mapped** from the AHK scripts and one screenshot. Still waiting for the
walkthrough (Q-010) and the UIA probe (Q-022).

## The app

`SIRAR.exe` is an Electron app (web UI in Chromium) that talks to `sitp.rarom.ro` and
updates itself `[install]` — high. It has a modern flat web UI: a menu bar (File / View / Window),
the logged-in account in the top-right corner, a page title on the left (e.g. "Identificare"),
and modal dialogs over the page `[screenshot:claude-2026-12-17]` — high.

## State machine

Seen in session `2026-12-17_180656` `[recording]` — high. Step-by-step detail and timings
are in `flows/F01-happy-path.md`.

```mermaid
stateDiagram-v2
    [*] --> Login: SIRAR.exe — 4 fields + certificate
    Login --> Menu: "Operațiuni SITP"
    Menu --> AuthI: Identificare
    AuthI --> SearchI: "Autentificare inspector" (4 fields) + certificate, again for every operation
    SearchI --> IdentForm: Serie CIV + VIN → Caută → "Începe identificarea"
    IdentForm --> IdentSaved: Pasul următor → Salvează rezultat identificare
    IdentSaved --> Menu: print "Raport ITP" → Efectuează ITP. The 20-min timer starts here
    Menu --> AuthT: ITP (often under another account)
    AuthT --> SearchT: re-login + certificate
    SearchT --> Timer: CIV + VIN typed again → Caută
    Timer --> Step1: only after 20 min since the Identificare save
    Step1 --> Step2: odometer ×2, destination, person who brought the car
    Step2 --> Step3: brake + emission results (typed)
    Step3 --> Step4: technical deficiencies
    Step4 --> Step5: 6–8 photo/listing uploads
    Step5 --> Saved: plate → Salvează rezultat ITP → "ITP salvat" (transaction code)
    Saved --> Cert: Continuă → "Certificat ITP" → print
    Cert --> Menu: Efectuează altă operațiune
```

While one car waits for its timer, the next car's Identificare is done under another
account `[recording]` `[verbal]` — high.

## Where each step happens

| Step | At the PC | In the pit / at equipment | Typical duration | Source |
|------|-----------|---------------------------|------------------|--------|
| — | — | — | — | — |

## Other software running alongside

| Software | Purpose | Interaction with RAR app | Source |
|----------|---------|--------------------------|--------|
| AutoHotkey scripts | Login, CIV/VIN re-entry, odometer, measurements, printing, timers, photo filing | Coordinates + OCR + keystrokes; see `ahk-inventory.md` | `[ahk]` high |
| Equipment software (brake tester, gas analyzer, opacimeter) | Measurements | Reports as images/PDFs in `Desktop\noxe frane\<y>\<month>\<d>\<vehicle>` and Downloads; values typed into SIRAR | `[ahk]` low |
| PhotoX | Vehicle photos | Photos moved to an archive named with the SIRAR transaction code (`CT.ahk`) | `[ahk]` `[install]` low |
| `vehicle-inspection-stamp` (our app, installed as "Vehicle Inspection Stamp") | Stamps photos | ? | `[install]` |
| `vehicle-inspection` (our app) | ? | ? — it was running on 2026-12-17 | `[install]` |
| TeamViewer | Remote access | none known | `[install]` |
| Old "SIRAR-3.0" client (NW.js) | ? | still installed → Q-021 | `[install]` |
