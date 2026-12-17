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
