# vehicle-inspection-assistant

Windows assistant for the ITP workflow in the RAR application (Romania).

**Current phase: building, one feature at a time** (started 2026-12-18; see `README.md`).
Nothing has been tested against the real SIRAR yet (Q-022). Read `docs/plan.md` first, then `docs/workflow-map/README.md`. Update the map as new evidence arrives; follow its
evidence rules (source tag + confidence on every claim, unknowns go to
`docs/workflow-map/open-questions.md`, never guess).

- The assistant may **type measurement values** (brake and emission results read from the
  equipment report PNGs) into SIRAR, but **never advances, saves or submits**: it never presses
  "Pasul următor", "Salvează…" or any final button. The inspector checks
  the typed values against reality and moves on. Decided by the owner on 2026-12-17.
- Login only: after the inspector presses a key or button, the assistant fills the 4 login
  fields, presses "Autentificare" and "Selectează", and picks both certificates (asked for by
  the owner on 2026-12-18). - It fills in and presses things only in the active SIRAR window. The only SIRAR buttons it may
  press are the ones in `sirar.rs` (`pressable`): login, "Selectează", "Tipărește raport ITP",
  the print buttons and "Încarcă".
- Verdicts: only "Rezultatele sunt conforme" for the brakes, because the owner asked for it on
  2026-12-18, and only when the brake report itself says "Admis" and both coefficients are at
  or above the printed minimum. Never set Rezultat, deficiencies or any other verdict.
- Odometer: the inspector types "Indicație odometru"; the assistant copies it to
  "Confirmare indicație odometru" (owner, 2026-12-18; replaces the 2026-12-17 decision).
- Never commit real reports, plates or VINs; tests use made-up ones.
- `sessions/` holds raw recordings with personal data — gitignored, never commit it.
