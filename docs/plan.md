# Plan: ITP RAR assistant

Status: building, started 2026-12-18 at the owner's request. Version 0.1 is the car board
(A-08) plus masked structure reports, which replace the manual Step 0 probe. Mapping
continues alongside, from real evidence.

## Goal

A Windows assistant that makes the ITP (Inspecția Tehnică Periodică) workflow in the
RAR application faster and less fragile than the clients' current AutoHotkey scripts.
Development happens on Linux (Mint); the target is Windows station PCs.

## Working rules

1. Observer mindset: think in terms of what the inspector does, sees and waits for —
   clicks, keys, focus changes, window switches, copy/paste, popups, errors, hesitations.
2. Every fact in the workflow map carries a source tag and a confidence level
   (see `workflow-map/README.md`). Unknowns are written down as open questions, never guessed.
3. Human in the loop (decided by the owner on 2026-12-17, see Q-003 / Q-025):
   - The assistant **may type measurement values** read from the equipment reports
     (brake coefficients, emission values) into the SIRAR fields.
   - It **never advances or saves**: no "Pasul următor", no "Salvează…", no final button.
     The inspector checks that the typed values match reality, then moves on.
   - It never sets verdicts (Rezultat, deficiencies), with one exception the owner asked for on
     2026-12-18: "Rezultatele sunt conforme" for the brakes, only when the brake report says
     "Admis" and both coefficients reach the printed minimum. Planned: compare with a list of
     official limits from the owner and show a tip (A-14).
   - Odometer: the inspector types "Indicație odometru" and the assistant copies it to
     "Confirmare indicație odometru". Decided 2026-12-18, Q-035; replaces Q-024.
   - Login (asked for by the owner on 2026-12-18): on the inspector's key press the assistant
     fills the 4 login fields, presses "Autentificare", and picks the user and station
     certificates with "Selectează". Elsewhere it presses
     only "Tipărește raport ITP", the print buttons and "Încarcă".
   - Safeguards: show the source report next to the values it typed; type nothing if a
     value is unreadable or the report does not match the car (plate/date); only fill empty
     fields; keep a local log of what was read and typed.

## Phases

### Step 0 — Probe (no code, ~1 hour at a station)
Run Microsoft **Accessibility Insights for Windows** (or `Inspect.exe` from the Windows SDK)
on the RAR app. Capture, for 4–5 key screens: control tree screenshots, window title and
class, process name, whether it runs elevated, UI technology.

This decides the architecture:

| RAR app is…                         | Observation approach                          |
|-------------------------------------|-----------------------------------------------|
| WinForms / WPF / Win32              | UI Automation (UIA) tree — ideal               |
| Delphi / VB6 / custom-drawn grids   | Partial UIA; gaps in grids                     |
| Java (Swing/JNLP)                   | Nearly blind unless Java Access Bridge is on   |
| Web app in Chrome/Edge              | Browser extension reading the page (different product) |
| Electron / WebView2                 | UIA usable, with quirks                        |
| Citrix / RDP / remote session       | Pixels only → OCR                              |

### Step 1 — Minimal recorder
- Records: UIA events (window open/close, focus, invoke, value change) scoped to the RAR
  process (and AutoHotkey), window titles/classes, monotonic timings, a downscaled
  screenshot when a new window/dialog appears.
- Keys: **kind only** (`Tab`, `Enter`, `F5`, `Ctrl+V`, `printable×7`), never characters.
- Clipboard: metadata only (type, length, hash, source/target app).
- Never records: anything outside the RAR process, password fields (`IsPassword`),
  the login window.
- Prefer UIA event subscriptions over low-level hooks (`SetWindowsHookEx`) — much less
  likely to be flagged by antivirus.
- Per-user, no admin, no installer if possible; signed from day one.
- Budget: ≤1–2 % CPU, must never make the RAR app lag.

### Step 2 — Fuller recorder, only if Step 1 data shows gaps.

### Later — assistant features, chosen from `workflow-map/automation-candidates.md`.

## Dev loop (Linux → Windows)

- **Build:** plain Rust exe, cross-compiled from Mint with `cargo-xwin`
  (`x86_64-pc-windows-msvc`). Tauri only when a UI is needed. Signed release builds
  from a GitHub Actions Windows runner.
- **Local test:** Windows 11 VM (KVM/virt-manager). The real RAR app probably can't run
  there (station credentials / authorized machine), so use it for smoke tests, Defender
  checks, UIA tests against stand-in apps, and later a mock RAR app built from the map.
- **Real target:** offline-first. Recorder writes rolling local sessions (JSONL events +
  PNGs), redacts locally; the station owner presses **Export** → zip + manifest → HTTPS
  upload to an endpoint we control, or manual transfer. No VPN agents (Tailscale) on
  station PCs without the owner's explicit OK; supervised sessions via their existing
  remote tool (AnyDesk/TeamViewer) if they have one.
- **Feeding sessions to Claude:** raw sessions live in `sessions/` (gitignored — personal
  data). A Linux-side tool condenses each session into a readable timeline, e.g.
  `14:02:11 [S03 Vehicul] Tab×4, paste (from Excel, 17 chars), Enter → popup "Confirmare" (1.8 s)`.
  Share the timeline plus selected screenshots; the map gets updated from them.

## Risks to keep in view

- **Antivirus / SmartScreen:** unsigned exe + hooks + screenshots + upload looks like
  malware. Sign it (Azure Trusted Signing or Certum — check eligibility in Romania).
- **UIPI:** if the RAR app runs elevated, a non-elevated recorder (or AutoHotkey) can't
  reliably read or drive it.
- **GDPR:** RAR screens show owners' personal data (name, CNP, address, VIN, plate).
  The station is controller, we are processor → DPA, redaction before data leaves the PC.
- **Employee monitoring:** recording inspectors is workplace monitoring (GDPR + Law
  190/2018 art. 5: legitimate interest, prior information, limited retention,
  consulting employee representatives). Confirm with a lawyer.
- **RAR rules / audits:** third-party automation may breach RAR terms; implausibly fast
  data entry may look like fraud and put the station's authorization or the inspector's
  license at risk.
- **RAR app updates:** selectors have a shelf life → need a "app changed, assistant
  disabled" mode, a self-updater and a kill switch (not `git pull` + `bun` on client PCs).
