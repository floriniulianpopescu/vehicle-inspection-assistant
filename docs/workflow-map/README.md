# ITP workflow map

The living map of the ITP process in the RAR application, built from evidence.
See `../plan.md` for the overall plan and working rules.

## Files

| File | Contents |
|------|----------|
| `00-overview.md` | The whole ITP session as a state machine, arrival → certificate |
| `screens/Sxx-<name>.md` | One file per screen or dialog (template: `screens/_template.md`) |
| `flows/` | Happy path and variants (template: `flows/_template.md`) |
| `failure-modes.md` | Popups, timeouts, server down, session expiry, app updates |
| `automation-candidates.md` | Candidate features with a green / amber / red risk class |
| `open-questions.md` | Numbered questions `Q-001…` with status |
| `glossary.md` | Romanian ↔ English terms |
| `ahk-inventory.md` | Every AutoHotkey script: hotkey, what it does, what it compensates for, risk |

## Evidence rules

Every claim carries a **source tag** and a **confidence**:

| Tag | Meaning |
|-----|---------|
| `[verbal]` | Someone described it |
| `[ahk]` | Inferred from an AutoHotkey script |
| `[recording:<session-id>]` | Seen in a recorder session |
| `[screenshot:<file>]` | Seen in a screenshot |
| `[probe]` | Seen with Accessibility Insights / Inspect.exe |
| `[observed]` | Seen in person at a station |
| `[install]` | Seen in a station PC's installed program files |

Confidence: **high** (seen in a recording/probe/in person), **medium** (two independent
verbal or script sources agree), **low** (one verbal source, or inferred).

When sources disagree, record both and add an open question. Don't pick one.

Example:
> Pressing F5 on S03 reloads the vehicle data `[ahk]` `[verbal]` — medium.
