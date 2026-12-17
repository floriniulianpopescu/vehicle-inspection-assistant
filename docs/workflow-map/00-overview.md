# Overview — one ITP session

Status: **not mapped yet.** Waiting for the walkthrough (Q-010) and the probe (Q-001).

## State machine

Placeholder — every state below is a guess to be replaced with real screens.

```mermaid
stateDiagram-v2
    [*] --> Arrival: vehicle arrives
    Arrival --> Identify: ??? (data from talon / CIV / ID card?)
    Identify --> Inspect: ??? (PC vs. pit split unknown)
    Inspect --> Results: ??? (equipment data automatic or typed?)
    Results --> Verdict: admis / respins
    Verdict --> Output: ??? (certificate / print / card?)
    Output --> [*]
```

## Where each step happens

| Step | At the PC | In the pit / at equipment | Typical duration | Source |
|------|-----------|---------------------------|------------------|--------|
| — | — | — | — | — |

## Other software running alongside

| Software | Purpose | Interaction with RAR app | Source |
|----------|---------|--------------------------|--------|
| AutoHotkey scripts | Speed up RAR tasks | ? | `[verbal]` |
| `vehicle-inspection` (our app) | ? | ? | — |
| `vehicle-inspection-stamp` (our app) | Stamps photos | ? | — |
| Video recording / equipment software | ? | ? | — |
