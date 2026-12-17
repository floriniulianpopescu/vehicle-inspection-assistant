# Open questions

Status: **open**, **answered** (with source and date), **dropped**.

## The RAR app
- **Q-001** open — Exact name, how launched (exe / JNLP / website), process name, does it run elevated? Run the Step 0 probe (Accessibility Insights) on 4–5 key screens.
- **Q-002** open — Is it updated by RAR without notice? How often? Does anything announce it?
- **Q-004** open — Is any part a remote session (Citrix/RDP) or a web view inside a desktop shell?

## Compliance
- **Q-003** open — Do clients accept the line "the tool never enters results/verdicts and never submits"? Are they hoping for more?
- **Q-005** open — Has anyone read RAR's terms regarding third-party software / automated input? Are the AHK scripts tolerated or just unnoticed?
- **Q-006** open — Can RAR see entry timestamps? Could fast entry look like fraud? Who carries that risk?
- **Q-007** open — Has the station owner agreed to recording, and have inspectors been informed (GDPR / Law 190/2018 art. 5)? Who signs the DPA?

## AutoHotkey
- **Q-008** open — The scripts verbatim; who uses which hotkey, how often; what breaks and when.
- **Q-009** open — What is each script compensating for (missing feature, retyping data from elsewhere, a dialog that always needs dismissing)?

## Workflow
- **Q-010** open — Walkthrough of one vehicle, arrival → leaving, minutes per step, PC vs. pit.
- **Q-011** open — Source of each value typed into RAR (talon, CIV, ID card, equipment printout, Excel, our app).
- **Q-012** open — Is equipment data (brake tester, gas analyzer, opacimeter) sent to RAR automatically or typed by hand?
- **Q-013** open — Variants: retest, failed inspection, vehicle categories, first ITP, foreign/temporary plates, correcting a mistake.

## Environment
- **Q-014** open — Windows version/build, DPI scaling, monitors, hardware age.
- **Q-015** open — Antivirus product, who has admin, domain-joined?, internet connection, station IT rules (VPN / remote tools allowed?).
- **Q-016** open — Other software running alongside (video recording, equipment software, our `vehicle-inspection` app).

## Business scope
- **Q-017** open — One station or a product for many? Inspectors per PC? Shared accounts?
- **Q-018** open — How does this relate to `vehicle-inspection`? Does it already hold customer/vehicle data that could feed the RAR app?
- **Q-019** open — Who updates and supports the assistant on station PCs when RAR changes a screen?
- **Q-020** open — Has anyone watched an inspector work at the PC for a full shift?
