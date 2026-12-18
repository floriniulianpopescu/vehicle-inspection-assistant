# vehicle-inspection-assistant

Windows assistant for the ITP workflow in the RAR application (Romania).

**Current phase: building, one feature at a time** (started 2026-12-18; see `README.md`).
Version 0.1 only reads SIRAR. Features that type into it wait for the structure reports
from a real station (Q-022). Read `docs/plan.md` first, then `docs/workflow-map/README.md`. Update the map as new evidence arrives; follow its
evidence rules (source tag + confidence on every claim, unknowns go to
`docs/workflow-map/open-questions.md`, never guess).

- The assistant may **type measurement values** (brake and emission results read from the
  equipment report PNGs) into SIRAR, but **never advances, saves or submits**: it never presses
  "Pasul următor", "Salvează…" or any final button. The inspector checks
  the typed values against reality and moves on. Decided by the owner on 2026-12-17.
- Never set verdicts (Rezultat, Conformitate dropdowns, deficiencies) automatically.
- Odometer: type only "Indicație odometru", never "Confirmare indicație odometru".
- `sessions/` holds raw recordings with personal data — gitignored, never commit it.
