# Failure modes

| ID | What happens | Screen | Trigger | How the inspector recovers | Frequency | Does AHK break? | Source |
|----|--------------|--------|---------|----------------------------|-----------|-----------------|--------|

## Suspected (unverified) — to confirm or drop

- F-? Popups / notifications steal focus mid-entry `[low]`
- F-? RAR server slow or unreachable; scripts using fixed `Sleep` fire too early `[low]`
- F-? Session expires, re-login needed `[low]`
- F-? RAR app update changes screens or titles without notice `[low]`
- F-? DPI scaling / window position / second monitor breaks coordinate clicks `[low]`
- F-? Keyboard layout (RO vs US) changes what `Send` types `[low]`
- F-? Antivirus quarantines AutoHotkey `[low]`

## From the AHK scripts (2026-12-17)

- F-01 Coordinate clicks and OCR rectangles break if resolution, scaling, window size or layout changes. One station keeps a note named "REZOLUTIE 1920X1080 CU SCALING 100%" `[ahk]` — high (that the dependency exists); frequency unknown.
- F-02 OCR misreads: the scripts patch `l/I/|` vs `1` in account names, `O/Q→0`, `S→5`, `B→8` in the odometer, "LTP"/"1TP" for "ITP" `[ahk]` — medium. Each fix suggests a misread that happened.
- F-03 Fixed `Sleep`s (250–1000 ms) between clicks during login and certificate printing; the print script reports "printed successfully" without checking `[ahk]` — high (code), effect unknown.
- F-04 SIRAR auto-updates (last on 2026-12-14); any layout change breaks every script at once `[install]` `[ahk]` — medium.

## Seen in session 2026-12-17_180656

- F-05 The AHK login sequence ended on **Pachete folii** instead of the operation, so the inspector logged in again (~10 s lost) `[recording:2026-12-17_180656]` — high (seen once). The likely cause is the script's last fixed-coordinate click, because the operations menu appears at two different horizontal positions across screenshots — low. → Q-032
- F-06 ITP search done too early: the timer dialog blocks the car, and the inspector cancels and comes back later (car A: one wasted login + search) `[recording]` — high. Not a failure of SIRAR; it costs time because nothing tells the inspector *when* each car becomes available.
- F-07 The `10.Serii` tooltip covers the top-left corner of the SIRAR window all the time `[recording]` — high. Harmless today, but it is a window on top of SIRAR.
