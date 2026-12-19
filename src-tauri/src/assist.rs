//! What the assistant does on each SIRAR screen, after the login. Plain data in and out;
//! `lib.rs` carries the actions out, and only in the active window.
//!
//! It never goes to the next step and never saves. Everything is tried once per
//! operation, and boxes the inspector has filled in are left alone.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use chrono::{Local, Months, NaiveDate, TimeZone};

use crate::board::Car;
use crate::folders::{self, CarFolder, Slot};
use crate::limits::{self, Check, Facts, Verdict};
use crate::login::only_button;
use crate::reports::{Kind, Report};
use crate::store::Known;
use crate::screen::{Node, Process, Screen, civ_text, clean, labelled_boxes, normalize, recognize, vin_end};

const BUTTON: i32 = 50000;
const COMBO_BOX: i32 = 50003;
const PROGRESS_BAR: i32 = 50012;
const LIST: i32 = 50008;
const LIST_ITEM: i32 = 50007;
pub const OPEN_REPORT: &str = "tipareste raport itp";
pub const UPLOAD: &str = "incarca";
pub const PRINT: [&str; 6] = ["print", "tipareste", "imprima", "printeaza", "imprimare", "tiparire"];
const CONFORM: &str = "rezultatele sunt conforme";

#[derive(Debug, PartialEq)]
pub enum Action {
    Write { index: usize, text: String },
    /// A CIV from an earlier inspection: the document may have been replaced since.
    OldCiv { index: usize, text: String },
    Press { index: usize, then: Then },
    Open { index: usize },
    /// An answer in a list; `what` names the section for the inspector.
    Choose { index: usize, what: &'static str },
    /// Names every file in the folder after the transaction code, after taking a picture of
    /// "ITP salvat" if asked to.
    Rename { folder: PathBuf, code: String, screenshot: bool },
    Tell(String),
}

#[derive(Debug, PartialEq)]
pub enum Then {
    Nothing,
    /// Confirm the Windows print dialog.
    Print,
    /// Give this file to the Windows file dialog.
    Upload(PathBuf),
}

/// One SIRAR window between two logins.
#[derive(Debug, Default)]
pub struct Operation {
    pub process: Option<Process>,
    /// Beyond the search, so a search seen again is for another car.
    pub past_search: bool,
    pub civ: Option<String>,
    pub vin: Option<String>,
    /// A short (pre-1981) chassis number seen once; it may still be half typed.
    pub unsure_vin: Option<String>,
    pub identification_saved: bool,
    pub itp_saved: bool,
    /// "Cod tranzacție" of the saved ITP.
    code: Option<String>,
    pub km: Option<u32>,
    pub folder: Option<CarFolder>,
    /// Why there is no folder, once it was looked for.
    pub no_folder: Option<String>,
    /// Some report in the folder could not be stamped.
    pub unstamped: bool,
    pub facts: Facts,
    preview: Preview,
    /// The size of the page with "ITP salvat" at the last look, to tell when it is complete.
    saved_card: usize,
    /// The time of this look at the page, in milliseconds.
    pub now: i64,
    /// The picture being sent, and since when.
    uploading: Option<(Slot, i64)>,
    upload_tries: HashMap<Slot, u32>,
    /// Since when the photo page has shown a progress bar.
    busy: Option<i64>,
    /// Why no picture is being sent right now, for the log.
    pub held_up: &'static str,
    copied_km: Option<String>,
    last_vin_box: String,
    /// The VIN box held the same at the last two looks, so it is not being typed in.
    vin_settled: bool,
    /// The VIN of the car the inspector was warned about: it already has an ITP.
    pub warned: Option<String>,
    tried: HashSet<String>,
}

/// How the PDF pop-up has looked so far, to tell when SIRAR has finished loading it.
#[derive(Debug, Default)]
struct Preview {
    nodes: usize,
    reads: u32,
}

impl Operation {
    /// True the first time only.
    pub fn once(&mut self, what: &str) -> bool {
        self.tried.insert(what.to_string())
    }
    /// The picture could not be given to SIRAR: no need to wait for it. Returns its slot.
    pub fn upload_failed(&mut self) -> Option<Slot> {
        self.uploading.take().map(|(slot, _)| slot)
    }
    pub fn uploading(&self) -> Option<Slot> {
        self.uploading.map(|(slot, _)| slot)
    }
    fn did(&self, what: &str) -> bool {
        self.tried.contains(what)
    }

    /// What the assistant knows about this window, for the inspector.
    pub fn describe(&self) -> String {
        let mut parts = vec![match self.process {
            Some(Process::Identification) => "Identificare".to_string(),
            Some(Process::Itp) => "ITP".to_string(),
            None => "Nicio operațiune".to_string(),
        }];
        if let Some(vin) = &self.vin {
            parts.push(vin_end(vin).to_string());
        } else if let Some(civ) = &self.civ {
            parts.push(format!("CIV {}", civ_text(civ)));
        }
        if let Some(km) = self.km {
            parts.push(format!("{km} km"));
            parts.push(match (&self.folder, &self.no_folder) {
                (Some(folder), _) => {
                    format!("dosar {}", folder.path.file_name().unwrap_or_default().to_string_lossy())
                }
                (None, Some(reason)) => reason.clone(),
                (None, None) => "caut dosarul…".into(),
            });
            if self.unstamped {
                parts.push("rapoarte neștampilate".into());
            }
        }
        parts.join(" · ")
    }

    /// Says once why values or photos cannot be filled in.
    fn tell_no_folder(&mut self) -> Option<Action> {
        let reason = match (self.km, &self.no_folder) {
            (None, _) => "Nu am citit kilometrajul, deci nu știu dosarul mașinii.".to_string(),
            (Some(_), Some(reason)) => reason.clone(),
            (Some(_), None) => return None,
        };
        self.once(&reason).then(|| Action::Tell(format!("{reason} Completați dvs.")))
    }
}

pub fn next(nodes: &[Node], selected: Option<&str>, op: &mut Operation, cars: &[Car]) -> Option<Action> {
    let names: Vec<String> = nodes.iter().map(|n| normalize(&n.name)).collect();
    let boxes = labelled_boxes(nodes);
    let has = |text: &str| names.iter().any(|n| n.contains(text));

    search(nodes, &boxes, op, cars)
        .or_else(|| printing(nodes, &names, op))
        .or_else(|| after_itp(nodes, &names, selected, op))
        .or_else(|| odometer(nodes, &boxes, op))
        .or_else(|| measurements(nodes, &names, &boxes, op))
        .or_else(|| uploads(nodes, &names, op))
        .or_else(|| if has("salveaza rezultat itp") { plate(nodes, &boxes, op) } else { None })
}

/// A car with an ITP from this station gets no new Identificare for this long.
const ITP_MONTHS: Months = Months::new(5);

/// A car being identified although its last ITP is too recent.
#[derive(Debug, PartialEq)]
pub struct RecentItp {
    pub vin: String,
    pub itp: NaiveDate,
    /// The first day without this warning.
    pub again: NaiveDate,
}

/// Returned once for a car, as soon as its VIN or its CIV is typed.
pub fn recent_itp(op: &mut Operation, screen: &Screen, known: &[Known], today: NaiveDate) -> Option<RecentItp> {
    let identifying = match op.process {
        Some(Process::Identification) => !op.identification_saved,
        Some(Process::Itp) => false,
        None => *screen == Screen::Search,
    };
    let found = known.iter().filter(|_| identifying).find_map(|car| {
        let typed = match &op.vin {
            Some(vin) => *vin == car.vin,
            None => op.civ.is_some() && op.civ == car.civ,
        };
        let itp = typed.then_some(car.itp_at?).and_then(|at| Local.timestamp_millis_opt(at).single())?.date_naive();
        let again = itp.checked_add_months(ITP_MONTHS)?;
        (today < again).then(|| RecentItp { vin: car.vin.clone(), itp, again })
    });
    let before = std::mem::replace(&mut op.warned, found.as_ref().map(|f| f.vin.clone()));
    found.filter(|f| before.as_ref() != Some(&f.vin))
}

/// SIRAR accepted the typed CIV and VIN: the card with the car found offers to go on.
pub fn car_found(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| n.enabled && normalize(&n.name) == "incepe identificarea")
}

/// CIV typed: adds the VIN. Last 4 of the VIN typed: adds both.
fn search(nodes: &[Node], boxes: &[(usize, String)], op: &mut Operation, cars: &[Car]) -> Option<Action> {
    let civ_box = boxes.iter().find(|(_, l)| l.contains("serie civ"))?.0;
    let vin_box = boxes.iter().find(|(_, l)| l.contains("numar identificare"))?.0;
    only_button(nodes, "cauta")?;
    let (civ, vin) = (clean(&nodes[civ_box].value), clean(&nodes[vin_box].value));
    let settled = std::mem::replace(&mut op.last_vin_box, vin.clone()) == vin;
    op.vin_settled = settled;
    let waiting = || cars.iter().filter(|c| c.done_at.is_none()).filter_map(|c| Some((c.civ.as_ref()?, c.vin.as_ref()?)));
    let only = |mut found: Vec<(&String, &String)>| {
        found.dedup();
        if let [one] = found[..] { Some((one.0.clone(), one.1.clone())) } else { None }
    };
    let ends = |whole: &str| vin.len() == 4 && whole.ends_with(&vin);
    if !civ.is_empty() {
        let (_, whole) = only(waiting().filter(|(c, _)| **c == civ).collect())?;
        return ((vin.is_empty() || ends(&whole)) && op.once(&format!("vin {civ}")))
            .then_some(Action::Write { index: vin_box, text: whole });
    }
    if settled && vin.len() == 4 {
        // The VIN follows once the CIV is in.
        let (whole, _) = only(waiting().filter(|(_, v)| ends(v)).collect())?;
        return op.once(&format!("civ {vin}")).then_some(Action::Write { index: civ_box, text: civ_text(&whole) });
    }
    None
}

/// The same from all the cars ever seen, for what `next` could not complete from the cars waiting:
/// VINs photographed for an Identificare, and cars back for another inspection. If more than
/// one car ends in the typed 4, the inspector types the CIV.
pub fn recall(nodes: &[Node], op: &mut Operation, known: &[Known]) -> Option<Action> {
    let boxes = labelled_boxes(nodes);
    let civ_box = boxes.iter().find(|(_, l)| l.contains("serie civ"))?.0;
    let vin_box = boxes.iter().find(|(_, l)| l.contains("numar identificare"))?.0;
    only_button(nodes, "cauta")?;
    let (civ, vin) = (clean(&nodes[civ_box].value), clean(&nodes[vin_box].value));
    let ending = op.vin_settled && vin.len() == 4;
    if !vin.is_empty() && !ending {
        return None;
    }
    let only = |fits: &dyn Fn(&Known) -> bool| {
        let mut found = known.iter().filter(|k| fits(k));
        found.next().filter(|_| found.next().is_none())
    };
    if civ.is_empty() {
        let car = only(&|k| ending && k.vin.ends_with(&vin))?;
        return match &car.civ {
            // The VIN follows once the CIV is in.
            Some(old) => op.once(&format!("civ {vin}")).then(|| {
                let (index, text) = (civ_box, civ_text(old));
                if op.process == Some(Process::Itp) { Action::Write { index, text } } else { Action::OldCiv { index, text } }
            }),
            None => op.once(&format!("vin of {vin}")).then(|| Action::Write { index: vin_box, text: car.vin.clone() }),
        };
    }
    let has_civ = |k: &Known| k.civ.as_ref() == Some(&civ);
    let car = if known.iter().any(has_civ) {
        only(&has_civ).filter(|k| k.vin.ends_with(&vin))?
    } else {
        // A new CIV, for a photographed VIN or a car whose document was replaced.
        only(&|k| ending && k.vin.ends_with(&vin))?
    };
    op.once(&format!("vin {civ}")).then(|| Action::Write { index: vin_box, text: car.vin.clone() })
}

fn printing(nodes: &[Node], names: &[String], op: &mut Operation) -> Option<Action> {
    let exact = |text: &str| names.iter().any(|n| n == text);
    if names.iter().any(|n| n.contains("identificare salvata"))
        && let Some(index) = only_button(nodes, OPEN_REPORT)
        && op.once("open report")
    {
        return Some(Action::Press { index, then: Then::Nothing });
    }
    let what = if op.itp_saved && exact("certificat itp") {
        "print certificate"
    } else if op.did("open report") && exact("raport itp") {
        "print report"
    } else {
        op.preview = Preview::default();
        return None;
    };
    if op.did(what) {
        return None;
    }
    let button = print_button(nodes, names);
    let preview = &mut op.preview;
    preview.reads += 1;
    let busy = nodes.iter().any(|n| n.control_type == PROGRESS_BAR);
    let still = std::mem::replace(&mut preview.nodes, nodes.len()) == nodes.len();
    if loaded(nodes) && still && !busy && button.is_some_and(|i| nodes[i].enabled) {
        op.once(what);
        op.preview = Preview::default();
        return button.map(|index| Action::Press { index, then: Then::Print });
    }
    (preview.reads >= PREVIEW_READS && op.once(what))
        .then(|| Action::Tell("Documentul nu s-a încărcat sau nu găsesc butonul de imprimare. Imprimați dvs.".into()))
}

/// Counted in looks at the page, which are at least half a second apart.
const PREVIEW_READS: u32 = 60;

/// SIRAR shows documents with pdf.js, whose ids are fixed. The viewer gets its pages only
/// once the document is loaded.
fn loaded(nodes: &[Node]) -> bool {
    nodes.windows(2).any(|n| n[0].automation_id == "viewerContainer" && n[1].depth > n[0].depth)
}

fn print_button(nodes: &[Node], names: &[String]) -> Option<usize> {
    let mut found = (0..nodes.len())
        .filter(|i| nodes[*i].control_type == BUTTON && nodes[*i].automation_id == "printButton")
        .filter(|i| PRINT.contains(&names[*i].as_str()));
    found.next().filter(|_| found.next().is_none())
}

fn after_itp(nodes: &[Node], names: &[String], selected: Option<&str>, op: &mut Operation) -> Option<Action> {
    if op.process == Some(Process::Identification) {
        return None;
    }
    if recognize(nodes) != Screen::ItpSaved {
        // The inspector went on before the picture was taken: the files still get their names.
        if !names.iter().any(|n| n == "certificat itp") {
            return None;
        }
        let (folder, code) = (op.folder.as_ref()?.path.clone(), op.code.clone()?);
        return op.once("rename").then_some(Action::Rename { folder, code, screenshot: false });
    }
    let code = transaction_code(names)?;
    op.itp_saved = true;
    op.code = Some(code.to_uppercase());
    let Some(folder) = op.folder.as_ref().map(|f| f.path.clone()) else {
        return op
            .once("no folder")
            .then(|| Action::Tell("Nu știu dosarul mașinii. Salvați captura și redenumiți pozele dvs.".into()));
    };
    if !op.did("rename") {
        // The card is still appearing while the page changes. The next look is half a second later.
        let busy = nodes.iter().any(|n| n.control_type == PROGRESS_BAR);
        let still = std::mem::replace(&mut op.saved_card, nodes.len()) == nodes.len();
        if busy || !still || only_button(nodes, "continua").is_none() {
            return None;
        }
        op.once("rename");
        return Some(Action::Rename { folder, code: code.to_uppercase(), screenshot: true });
    }
    // A double-click on the code does it once more, if some file was in use.
    (selected.is_some_and(|s| normalize(s) == code) && op.once("rename again"))
        .then(|| Action::Rename { folder, code: code.to_uppercase(), screenshot: false })
}

/// The code of the ITP just saved, in capitals.
pub fn saved_code(nodes: &[Node]) -> Option<String> {
    let names: Vec<String> = nodes.iter().map(|n| normalize(&n.name)).collect();
    transaction_code(&names).map(|code| code.to_uppercase())
}

/// The code shown after "Cod tranzacție", in the same text or one of the next two.
fn transaction_code(names: &[String]) -> Option<String> {
    const LABEL: &str = "cod tranzactie";
    let start = names.iter().position(|n| n.contains(LABEL))?;
    let near = names[start..names.len().min(start + 3)].join(" ");
    let after = &near[near.find(LABEL)? + LABEL.len()..];
    after
        .split(|c: char| !c.is_alphanumeric())
        .find(|w| (8..=14).contains(&w.len()) && w.is_ascii() && w.chars().any(|c| c.is_ascii_digit()))
        .map(str::to_string)
}

fn odometer(nodes: &[Node], boxes: &[(usize, String)], op: &mut Operation) -> Option<Action> {
    // Before these two there is one more: "Indicație odometru" at the previous ITP.
    let find = |second: bool| {
        let fits = |l: &str| {
            l.contains("odometru") && !l.contains(" itp") && !l.contains("preceden") && l.contains("confirm") == second
        };
        boxes.iter().find(|(_, l)| fits(l)).map(|b| b.0)
    };
    let first = find(false)?;
    let typed = nodes[first].value.trim();
    // Still in the box: the inspector is not done typing.
    if nodes[first].focused || typed.is_empty() {
        return None;
    }
    let km: u32 = typed.replace(|c: char| c.is_whitespace() || matches!(c, '.' | ','), "").parse().ok()?;
    if op.km != Some(km) {
        op.km = Some(km);
        op.folder = None;
        op.no_folder = None;
        op.unstamped = false;
    }
    let second = find(true)?;
    let confirmation = nodes[second].value.trim();
    let ours = confirmation.is_empty() || op.copied_km.as_deref() == Some(confirmation);
    if ours && confirmation != typed && op.copied_km.as_deref() != Some(typed) {
        op.copied_km = Some(typed.to_string());
        return Some(Action::Write { index: second, text: typed.to_string() });
    }
    None
}

/// The two brake boxes, which only the measurements page has.
fn brake_boxes(boxes: &[(usize, String)]) -> Option<(usize, usize)> {
    let find = |word: &str| boxes.iter().find(|(_, l)| l.contains("fran") && l.contains(word)).map(|b| b.0);
    Some((find("serviciu")?, find("stationare")?))
}

fn measurements(nodes: &[Node], names: &[String], boxes: &[(usize, String)], op: &mut Operation) -> Option<Action> {
    brake_boxes(boxes)?;
    let Some(folder) = op.folder.clone() else {
        return op.tell_no_folder();
    };
    for (index, label) in boxes {
        if let Some(text) = value_for(label, boxes, &folder)
            && nodes[*index].value.trim().is_empty()
            && op.once(&format!("value {index} {label}"))
        {
            return Some(Action::Write { index: *index, text });
        }
    }
    for (index, label) in boxes {
        let ours = label.contains("fran") || symbol(label).is_some();
        if ours
            && nodes[*index].value.trim().is_empty()
            && value_for(label, boxes, &folder).is_none()
            && op.once(&format!("missing {label}"))
        {
            return Some(Action::Tell(format!("Nu am o valoare pentru „{}”. Completați dvs.", nodes[*index].name)));
        }
    }
    for what in [Section::Brakes, Section::Emissions] {
        let Some((last, outcome)) = outcome(what, nodes, boxes, &folder, &op.facts) else { continue };
        let action = match outcome {
            Ok(()) => conform(nodes, names, boxes, last, what, op),
            Err(reason) => op.once(&format!("not conform {what:?}")).then(|| {
                Action::Tell(format!("{}: alegeți conformitatea dvs. {reason}", what.name()))
            }),
        };
        if action.is_some() {
            return action;
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Section {
    Brakes,
    Emissions,
}

impl Section {
    fn name(self) -> &'static str {
        match self {
            Section::Brakes => "Frâne",
            Section::Emissions => "Emisii",
        }
    }
}

/// Whether "Rezultatele sunt conforme" may be chosen for a section: the report says Admis,
/// its values meet the official limits, and SIRAR holds exactly those values. Comes with
/// the section's last box. None while a box is still empty, or the section is not there.
fn outcome(
    what: Section,
    nodes: &[Node],
    boxes: &[(usize, String)],
    folder: &CarFolder,
    facts: &Facts,
) -> Option<(usize, Result<(), String>)> {
    let ours: Vec<&(usize, String)> = boxes
        .iter()
        .filter(|(_, label)| match what {
            Section::Brakes => label.contains("fran") && (label.contains("serviciu") || label.contains("stationare")),
            Section::Emissions => symbol(label).is_some(),
        })
        .collect();
    let last = ours.last()?.0;
    if ours.iter().any(|(i, _)| nodes[*i].value.trim().is_empty()) {
        return None;
    }
    let decide = || -> Result<(), String> {
        let checks = match what {
            Section::Brakes => {
                let (_, report) = folder.report(|r| r.kind == Kind::Brakes).ok_or("Nu găsesc raportul de frâne.")?;
                brake_report(report, facts)?
            }
            Section::Emissions => {
                let smoke = |entry: &&(usize, String)| symbol(&entry.1) == Some("opacitate");
                if ours.iter().any(smoke) {
                    let (_, report) = folder.report(|r| r.kind == Kind::Smoke).ok_or("Nu găsesc raportul de opacitate.")?;
                    if !ours.iter().all(smoke) {
                        return Err("Pagina cere și opacitate, și gaze.".into());
                    }
                    return same_values(nodes, boxes, folder, &ours, smoke_report(report, facts)?);
                }
                let mut checks = Vec::new();
                for alternative in [false, true] {
                    let fits = |r: &Report| r.kind == Kind::Gas && folders::alternative(&r.fuel) == alternative;
                    let asked = ours.iter().any(|(_, label)| folders::alternative(label) == alternative);
                    match folder.report(fits) {
                        Some((_, report)) => checks.extend(gas_report(report, facts)?),
                        None if asked => return Err("Nu găsesc raportul de emisii.".into()),
                        None => {}
                    }
                }
                checks
            }
        };
        same_values(nodes, boxes, folder, &ours, checks)
    };
    Some((last, decide()))
}

/// The last two conditions: every check is good, and SIRAR holds the report's values.
fn same_values(
    nodes: &[Node],
    boxes: &[(usize, String)],
    folder: &CarFolder,
    ours: &[&(usize, String)],
    checks: Vec<Check>,
) -> Result<(), String> {
    if let Some(check) = checks.iter().find(|c| c.verdict != Verdict::Good) {
        return Err(format!("{}.", check.text));
    }
    // As numbers: a number box may show 0.00 as 0.
    let number = |text: &str| text.trim().replace(',', ".").parse::<f64>().ok();
    let same = |(i, label): &&(usize, String)| {
        value_for(label, boxes, folder).is_some_and(|v| number(&v).is_some() && number(&v) == number(&nodes[*i].value))
    };
    if !ours.iter().all(same) {
        return Err("Valorile din SIRAR diferă de raport.".into());
    }
    Ok(())
}

const NOT_PASSED: &str = "Raportul nu arată „Admis”.";
const UNREADABLE: &str = "Nu am putut citi tot raportul.";

fn brake_report(report: &Report, facts: &Facts) -> Result<Vec<Check>, String> {
    if report.passed != Some(true) {
        return Err(NOT_PASSED.into());
    }
    let read = || {
        let coefficient = |value: &Option<(String, Option<f64>)>| {
            let (value, minimum) = value.as_ref()?;
            Some((value.parse::<f64>().ok()?, (*minimum)?))
        };
        let (service, printed) = coefficient(&report.service)?;
        let (parking, printed_parking) = coefficient(&report.parking)?;
        if service < printed || parking < printed_parking {
            return None;
        }
        let mut checks = vec![facts.service(service), facts.parking(parking)];
        checks.extend(facts.imbalance(SERVICE_IMBALANCE, report.service_imbalance?));
        checks.extend(facts.imbalance(PARKING_IMBALANCE, report.parking_imbalance?));
        Some(checks)
    };
    read().ok_or(UNREADABLE.into())
}

fn smoke_report(report: &Report, facts: &Facts) -> Result<Vec<Check>, String> {
    if report.passed != Some(true) {
        return Err(NOT_PASSED.into());
    }
    let read = || {
        let (value, printed) = report.opacity.as_ref()?;
        let value: f64 = value.parse().ok()?;
        (value <= (*printed)?).then(|| vec![facts.opacity(value)])
    };
    read().ok_or(UNREADABLE.into())
}

const SERVICE_IMBALANCE: &str = "frână de serviciu";
const PARKING_IMBALANCE: &str = "frână de staționare";

fn gas_report(report: &Report, facts: &Facts) -> Result<Vec<Check>, String> {
    if report.passed != Some(true) {
        return Err(NOT_PASSED.into());
    }
    let read = || {
        let [idle, high] = report.co.as_ref()?;
        let [_, lambda] = report.lambda.as_ref()?;
        let mut checks = vec![
            facts.co(idle.parse().ok()?, false),
            facts.co(high.parse().ok()?, true),
            limits::lambda(lambda.parse().ok()?),
        ];
        // HC is checked on petrol only.
        if !folders::alternative(&report.fuel) {
            checks.push(limits::hc(report.hc.as_ref()?[1].parse().ok()?));
        }
        Some(checks)
    };
    read().ok_or(UNREADABLE.into())
}

/// Chooses "Rezultatele sunt conforme" in the choice box that follows the section.
fn conform(
    nodes: &[Node],
    names: &[String],
    boxes: &[(usize, String)],
    last: usize,
    what: Section,
    op: &mut Operation,
) -> Option<Action> {
    let (opened, chose) = (format!("open {what:?}"), format!("chose {what:?}"));
    if op.did(&chose) {
        return None;
    }
    let end = boxes.iter().map(|b| b.0).find(|i| *i > last).unwrap_or(nodes.len());
    let combo = (last..end).find(|i| nodes[*i].control_type == COMBO_BOX && names[*i].contains("conformitate"))?;
    let inside = |outer: usize| {
        outer + 1..(outer + 1..nodes.len()).find(|i| nodes[*i].depth <= nodes[outer].depth).unwrap_or(nodes.len())
    };
    // Never replaces a choice. It is both the value and a text inside.
    if !nodes[combo].value.trim().is_empty() || inside(combo).any(|i| names[i].contains("conforme")) {
        return None;
    }
    // The open list is elsewhere on the page, with the same name as its box.
    let list = (0..nodes.len()).find(|i| nodes[*i].control_type == LIST && names[*i] == names[combo]);
    match list.and_then(|l| inside(l).find(|i| nodes[*i].control_type == LIST_ITEM && names[*i] == CONFORM)) {
        Some(index) => op.once(&chose).then(|| Action::Choose { index, what: what.name() }),
        None => op.once(&opened).then_some(Action::Open { index: combo }),
    }
}

/// Compares what is in the boxes now with the official limits, for the inspector to see.
pub fn checks(nodes: &[Node], op: &Operation) -> Vec<Check> {
    let boxes = labelled_boxes(nodes);
    let Some((service, parking)) = brake_boxes(&boxes) else { return Vec::new() };
    let value = |i: usize| nodes[i].value.trim().replace(',', ".").parse::<f64>().ok();
    let mut found = Vec::new();
    found.extend(value(service).map(|v| op.facts.service(v)));
    found.extend(value(parking).map(|v| op.facts.parking(v)));
    if let Some((_, report)) = op.folder.as_ref().and_then(|f| f.report(|r| r.kind == Kind::Brakes)) {
        found.extend(report.service_imbalance.and_then(|v| op.facts.imbalance(SERVICE_IMBALANCE, v)));
        found.extend(report.parking_imbalance.and_then(|v| op.facts.imbalance(PARKING_IMBALANCE, v)));
    }
    for (i, label) in &boxes {
        let (Some(symbol), Some(v)) = (symbol(label), value(*i)) else { continue };
        let speed = speed(label, &boxes);
        found.extend(match (symbol, speed) {
            ("opacitate", _) => Some(op.facts.opacity(v)),
            ("co", Some(speed)) => Some(op.facts.co(v, speed == Speed::High)),
            ("lambda", Some(Speed::High)) => Some(limits::lambda(v)),
            ("hc", Some(Speed::High)) if !folders::alternative(label) => Some(limits::hc(v)),
            _ => None,
        });
    }
    found
}

/// The value a box on the measurements page asks for, if its label says so clearly.
fn value_for(label: &str, boxes: &[(usize, String)], folder: &CarFolder) -> Option<String> {
    if label.contains("fran") {
        let (_, report) = folder.report(|r| r.kind == Kind::Brakes)?;
        let value = if label.contains("serviciu") {
            &report.service
        } else if label.contains("stationare") {
            &report.parking
        } else {
            return None;
        };
        return value.as_ref().map(|(v, _)| v.clone());
    }
    let symbol = symbol(label)?;
    if symbol == "opacitate" {
        let (_, report) = folder.report(|r| r.kind == Kind::Smoke)?;
        return report.opacity.as_ref().map(|(value, _)| value.clone());
    }
    let alternative = folders::alternative(label);
    let (_, report) = folder.report(|r| r.kind == Kind::Gas && folders::alternative(&r.fuel) == alternative)?;
    let values = match symbol {
        "co" => &report.co,
        "hc" => &report.hc,
        "lambda" => &report.lambda,
        _ => return None,
    };
    let [idle, high] = values.as_ref()?;
    Some(if speed(label, boxes)? == Speed::High { high.clone() } else { idle.clone() })
}

/// Which emission a label is about.
fn symbol(label: &str) -> Option<&'static str> {
    if label.contains("fran") {
        return None;
    }
    if label.contains("opacitate") {
        return Some("opacitate");
    }
    let words: Vec<&str> = label.split(|c: char| !c.is_alphanumeric()).collect();
    if words.contains(&"λ") {
        return Some("lambda");
    }
    ["lambda", "hc", "co"].into_iter().find(|s| words.contains(s))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Speed {
    Idle,
    High,
}

/// At which engine speed a gas value was measured.
fn speed(label: &str, boxes: &[(usize, String)]) -> Option<Speed> {
    let has = |words: &[&str]| words.iter().any(|w| label.contains(w));
    if has(&["accelerat", "ridicat"]) {
        return Some(Speed::High);
    }
    if has(&["gol", "ralanti"]) {
        return Some(Speed::Idle);
    }
    // CO is asked for at both speeds: the box next to the "accelerat" one is for idle.
    // Lambda and HC count at high idle (RNTR 1, annex 13).
    let alike = |other: &str| symbol(other) == symbol(label) && folders::alternative(other) == folders::alternative(label);
    let same: Vec<&str> = boxes.iter().map(|(_, l)| l.as_str()).filter(|l| alike(l)).collect();
    match (symbol(label), &same[..]) {
        (Some("co"), [a, b]) if a.contains("accelerat") != b.contains("accelerat") => Some(Speed::Idle),
        (Some("co"), _) => None,
        (_, [_]) => Some(Speed::High),
        _ => None,
    }
}

/// How long to wait for SIRAR to finish with a picture.
const UPLOAD_MS: i64 = 15_000;
const UPLOAD_TRIES: u32 = 3;
/// How long a progress bar holds up the first picture: the page may still be loading. After
/// that the slots themselves show when SIRAR is done.
const BUSY_MS: i64 = 1_500;

/// Whether this is the photo page, with pictures still to be sent.
pub fn has_empty_slots(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| n.control_type == BUTTON && normalize(&n.name) == UPLOAD)
}

/// One picture at a time. SIRAR removes "Încarcă" from a slot once it has the picture.
fn uploads(nodes: &[Node], names: &[String], op: &mut Operation) -> Option<Action> {
    let empty = empty_slots(nodes, names);
    if empty.is_empty() && !names.iter().any(|n| n.starts_with("capturi foto")) {
        return None;
    }
    op.held_up = "";
    if let Some((slot, since)) = op.uploading {
        if !empty.iter().any(|(s, ..)| *s == slot) {
            // Never again, so a picture the inspector deletes stays deleted.
            op.once(&format!("uploaded {slot:?}"));
            op.uploading = None;
        } else if op.now - since < UPLOAD_MS {
            op.held_up = "SIRAR does not show the last picture yet";
            return None;
        } else {
            op.uploading = None;
        }
    }
    if empty.is_empty() {
        return None;
    }
    let bar = nodes.iter().any(|n| n.control_type == PROGRESS_BAR);
    op.busy = bar.then(|| op.busy.unwrap_or(op.now));
    if op.upload_tries.is_empty() && op.busy.is_some_and(|since| op.now - since < BUSY_MS) {
        op.held_up = "a progress bar is shown";
        return None;
    }
    let Some(folder) = op.folder.clone() else {
        op.held_up = "the folder of the car is not known";
        return op.tell_no_folder();
    };
    // The other pages go up only for a car that has a place for the first one.
    let obd = names.iter().any(|n| folders::slot(n) == Some(Slot::Diagnosis))
        || empty.iter().any(|(s, ..)| *s == Slot::Diagnosis);
    if obd && op.did("uploaded Diagnosis") && !op.did("pages counted") {
        op.once("pages counted");
        let pages = folders::diagnosis_pages(&folder).len();
        let places = 1 + (1..).take_while(|n| names.iter().any(|t| folders::slot(t) == Some(Slot::Extra(*n)))).count();
        if places > 1 && pages > places {
            return Some(Action::Tell(format!(
                "Raportul de diagnoză are {pages} pagini, dar în SIRAR încap {places}. Restul sunt doar în dosar."
            )));
        }
    }
    op.held_up = "no file for the empty slots";
    for (slot, button, title) in empty {
        let extra = matches!(slot, Slot::Extra(_));
        if extra && !obd || !nodes[button].enabled || op.did(&format!("uploaded {slot:?}")) {
            continue;
        }
        let Some(file) = folders::file_for(&folder, slot) else {
            // Looked for again: the picture may still arrive.
            if !extra && op.once(&format!("missing {slot:?}")) {
                return Some(Action::Tell(format!("Nu găsesc în dosar poza pentru: {title}.")));
            }
            continue;
        };
        let tries = op.upload_tries.entry(slot).or_default();
        *tries += 1;
        if *tries <= UPLOAD_TRIES {
            op.uploading = Some((slot, op.now));
            op.held_up = "";
            return Some(Action::Press { index: button, then: Then::Upload(file) });
        }
        if op.once(&format!("gave up {slot:?}")) {
            return Some(Action::Tell(format!("Nu am reușit să încarc: {title}. Încărcați dvs.")));
        }
    }
    None
}

/// The slots that still have their "Încarcă" button, with the button and the title.
fn empty_slots(nodes: &[Node], names: &[String]) -> Vec<(Slot, usize, String)> {
    let mut from = 0;
    let mut found = Vec::new();
    for button in (0..nodes.len()).filter(|i| nodes[*i].control_type == BUTTON && names[*i] == UPLOAD) {
        // The title of a slot is "Captură foto ...", or else among the last few texts before
        // its button.
        let texts: Vec<&str> = names[from..button].iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
        let titled = texts.iter().rev().find(|t| t.split(' ').skip(1).any(|w| w == "foto") && !t.starts_with("capturi"));
        let title = titled.map_or_else(|| texts[texts.len().saturating_sub(4)..].join(" "), |t| t.to_string());
        from = button + 1;
        if let Some(slot) = folders::slot(&title) {
            found.push((slot, button, title));
        }
    }
    found
}

fn plate(nodes: &[Node], boxes: &[(usize, String)], op: &mut Operation) -> Option<Action> {
    let index = boxes.iter().find(|(_, l)| l.contains("inmatriculare") && l.contains("num"))?.0;
    let text = op.folder.as_ref()?.plate.clone()?;
    (nodes[index].value.trim().is_empty() && op.once("plate")).then_some(Action::Write { index, text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::{self, tests::{brakes, gas, smoke}};
    use crate::screen::{self, tests::node};

    const VIN: &str = "WVWZZZ1JZ3W000001";

    fn edit(label: &str, value: &str) -> Node {
        node(screen::Kind::Edit, label, value)
    }
    fn at(control_type: i32, name: &str) -> Node {
        Node { control_type, ..node(screen::Kind::Other, name, "") }
    }
    fn button(name: &str) -> Node {
        at(50000, name)
    }
    fn car(id: u64, civ: &str, vin: &str) -> Car {
        Car { id, civ: Some(civ.into()), vin: Some(vin.into()), ready_at: 0, alerted: false, done_at: None }
    }
    fn folder(result: &str) -> CarFolder {
        let report = |w: Vec<reports::Word>| reports::parse(&w).unwrap();
        CarFolder {
            path: "x".into(),
            plate: Some("B01ABC".into()),
            reports: vec![("f.png".into(), report(brakes("B01ABC", "1", result))), ("g.png".into(), report(gas("B01ABC", "1")))],
        }
    }
    fn write(index: usize, text: &str) -> Option<Action> {
        Some(Action::Write { index, text: text.into() })
    }

    #[test]
    fn completes_the_search() {
        let page = |civ: &str, vin: &str| vec![edit("Serie CIV", civ), edit("Număr identificare", vin), button("Caută")];
        let cars = [car(1, "K123456", VIN), car(2, "L999999", "WVWZZZ1JZ3W000002")];
        let mut op = Operation::default();
        assert_eq!(next(&page("K12345", ""), None, &mut op, &cars), None);
        assert_eq!(next(&page("k123456", ""), None, &mut op, &cars), write(1, VIN));
        assert_eq!(next(&page("k123456", ""), None, &mut op, &cars), None);

        // Last 4 of the VIN: first the CIV, then the whole VIN.
        let mut op = Operation::default();
        assert_eq!(next(&page("", "0002"), None, &mut op, &cars), None);
        assert_eq!(next(&page("", "0002"), None, &mut op, &cars), write(0, "L-999999"));
        assert_eq!(next(&page("L999999", "0002"), None, &mut op, &cars), write(1, "WVWZZZ1JZ3W000002"));

        // Two cars end the same, or the VIN already typed is different.
        let same = [car(1, "K123456", VIN), car(2, "L999999", "TMBZZZ1JZ3W000001")];
        let mut op = Operation::default();
        next(&page("", "0001"), None, &mut op, &same);
        assert_eq!(next(&page("", "0001"), None, &mut op, &same), None);
        assert_eq!(next(&page("K123456", "ABCDEFG"), None, &mut Operation::default(), &cars), None);
    }

    #[test]
    fn completes_the_search_from_all_the_cars() {
        let page = |civ: &str, vin: &str| vec![edit("Serie CIV", civ), edit("Număr identificare", vin), button("Caută")];
        let known = |civ: Option<&str>, vin: &str| Known { civ: civ.map(Into::into), vin: vin.into(), itp_at: None };
        let cars = [known(None, VIN), known(Some("L999999"), "WVWZZZ1JZ3W000002")];
        let look = |page: &[Node], op: &mut Operation, known: &[Known]| next(page, None, op, &[]).or_else(|| recall(page, op, known));

        // Photographed: the VIN at once, whether the CIV is typed before or after.
        let mut op = Operation::default();
        assert_eq!(look(&page("", "0001"), &mut op, &cars), None, "may still be typing");
        assert_eq!(look(&page("", "0001"), &mut op, &cars), write(1, VIN));
        assert_eq!(look(&page("", "0001"), &mut op, &cars), None);
        let mut op = Operation::default();
        look(&page("K123456", "0001"), &mut op, &cars);
        assert_eq!(look(&page("K123456", "0001"), &mut op, &cars), write(1, VIN));

        // Back for another inspection: the old CIV, then the VIN.
        let mut op = Operation::default();
        look(&page("", "0002"), &mut op, &cars);
        assert_eq!(look(&page("", "0002"), &mut op, &cars), Some(Action::OldCiv { index: 0, text: "L-999999".into() }));
        assert_eq!(look(&page("L-999999", "0002"), &mut op, &cars), write(1, "WVWZZZ1JZ3W000002"));
        // With a new CIV typed over it.
        let mut op = Operation::default();
        look(&page("M111111", "0002"), &mut op, &cars);
        assert_eq!(look(&page("M111111", "0002"), &mut op, &cars), write(1, "WVWZZZ1JZ3W000002"));
        assert_eq!(look(&page("L999999", ""), &mut Operation::default(), &cars), write(1, "WVWZZZ1JZ3W000002"));

        // Two cars end the same: only the CIV tells which.
        let same = [known(Some("K123456"), VIN), known(Some("L999999"), "TMBZZZ1JZ3W000001")];
        let mut op = Operation::default();
        look(&page("", "0001"), &mut op, &same);
        assert_eq!(look(&page("", "0001"), &mut op, &same), None);
        assert_eq!(look(&page("M111111", "0001"), &mut op, &same), None);
        assert_eq!(look(&page("L999999", "0001"), &mut op, &same), write(1, "TMBZZZ1JZ3W000001"));
        // The CIV belongs to another VIN than the one typed, or a whole VIN is there.
        let mut op = Operation::default();
        look(&page("L999999", "0001"), &mut op, &cars);
        assert_eq!(look(&page("L999999", "0001"), &mut op, &cars), None);
        assert_eq!(look(&page("L999999", VIN), &mut Operation::default(), &cars), None);
    }

    #[test]
    fn warns_once_about_a_car_with_a_recent_itp() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let at = Local.with_ymd_and_hms(2026, 12, 19, 18, 0, 0).unwrap().timestamp_millis();
        let known = [
            Known { civ: Some("K123456".into()), vin: VIN.into(), itp_at: Some(at) },
            Known { civ: Some("L999999".into()), vin: "WVWZZZ1JZ3W000002".into(), itp_at: None },
        ];
        let start = |process, civ: &str, vin: Option<&str>| Operation {
            process,
            civ: Some(civ.into()),
            vin: vin.map(Into::into),
            ..Default::default()
        };
        let warn = |op: &mut Operation, today| recent_itp(op, &Screen::Search, &known, today);
        let expected = RecentItp { vin: VIN.into(), itp: day(2026, 12, 19), again: day(2027, 5, 19) };
        let identification = Some(Process::Identification);

        // Already with the CIV, and not once more when the VIN is in too.
        let mut op = start(identification, "K123456", None);
        assert_eq!(warn(&mut op, day(2026, 12, 19)), Some(expected));
        op.vin = Some(VIN.into());
        assert_eq!(warn(&mut op, day(2026, 12, 19)), None);
        // Another car, then this one again.
        op.vin = Some("WVWZZZ1JZ3W000002".into());
        assert_eq!((warn(&mut op, day(2026, 12, 19)), op.warned.clone()), (None, None));
        op.vin = Some(VIN.into());
        assert!(warn(&mut op, day(2026, 12, 19)).is_some());
        // With a new CIV, and until the five months have passed.
        assert!(warn(&mut start(identification, "M111111", Some(VIN)), day(2027, 5, 18)).is_some());
        assert_eq!(warn(&mut start(identification, "K123456", Some(VIN)), day(2027, 5, 19)), None);
        // Not during its ITP, and not for a car without one.
        assert_eq!(warn(&mut start(Some(Process::Itp), "K123456", Some(VIN)), day(2026, 12, 19)), None);
        assert_eq!(warn(&mut start(identification, "L999999", None), day(2026, 12, 19)), None);
        let mut saved = start(identification, "K123456", Some(VIN));
        saved.identification_saved = true;
        assert_eq!(warn(&mut saved, day(2026, 12, 19)), None);
        assert!(warn(&mut start(None, "K123456", None), day(2026, 12, 19)).is_some());
        assert_eq!(recent_itp(&mut start(None, "K123456", None), &Screen::Unknown, &known, day(2026, 12, 19)), None);
    }

    /// How many looks it takes until the assistant does something.
    fn looks(page: &[Node], op: &mut Operation) -> (u32, Option<Action>) {
        for count in 1..=100 {
            if let Some(action) = next(page, None, op, &[]) {
                return (count, Some(action));
            }
        }
        (100, None)
    }
    fn print(index: usize) -> Option<Action> {
        Some(Action::Press { index, then: Then::Print })
    }

    fn with_id(id: &str, node: Node) -> Node {
        Node { automation_id: id.into(), ..node }
    }
    /// A document pop-up, as SIRAR shows it.
    fn viewer(title: &str) -> Vec<Node> {
        let deep = |depth: usize, node: Node| Node { depth, ..node };
        vec![
            at(50032, ""),
            deep(1, at(50020, title)),
            deep(1, at(50026, "Print")),
            deep(2, with_id("printButton", button("Print"))),
            deep(1, with_id("viewerContainer", at(50026, ""))),
            deep(2, at(50026, "Page 1")),
            deep(1, button("Efectuează ITP")),
        ]
    }

    #[test]
    fn prints_each_document_once() {
        let mut op = Operation::default();
        let saved = [at(50020, "Identificare salvată"), button("Tipărește raport ITP"), button("Efectuează ITP")];
        assert_eq!(next(&saved, None, &mut op, &[]), Some(Action::Press { index: 1, then: Then::Nothing }));
        assert_eq!(next(&saved, None, &mut op, &[]), None);
        let report = viewer("Raport ITP");
        assert_eq!(looks(&report, &mut op), (2, print(3)));
        assert_eq!(looks(&report, &mut op).1, None);
        // Opened by the inspector, e.g. from the history: not ours to print.
        let certificate = viewer("Certificat ITP");
        assert_eq!(looks(&report, &mut Operation::default()).1, None);
        assert_eq!(looks(&certificate, &mut op).1, None);
        op.itp_saved = true;
        assert_eq!(looks(&certificate, &mut op).1, print(3));
    }

    #[test]
    fn waits_for_the_document_to_load() {
        let opened = || {
            let mut op = Operation::default();
            op.once("open report");
            op
        };
        // While loading the viewer has no pages, and the button is already there.
        let mut loading = viewer("Raport ITP");
        loading.remove(5);
        let full = viewer("Raport ITP");
        let mut busy = full.clone();
        busy.push(at(PROGRESS_BAR, ""));

        let mut op = opened();
        for page in [&loading, &loading, &loading, &loading, &busy, &busy, &full] {
            assert_eq!(next(page, None, &mut op, &[]), None);
        }
        assert_eq!(next(&full, None, &mut op, &[]), print(3));

        // Never loads, or the button stays disabled: says so once.
        let mut disabled = full.clone();
        disabled[3].enabled = false;
        for page in [&loading, &disabled] {
            let mut op = opened();
            let (count, action) = looks(page, &mut op);
            assert!(count == PREVIEW_READS && matches!(action, Some(Action::Tell(_))));
            assert_eq!(looks(page, &mut op).1, None);
        }
    }

    #[test]
    fn copies_the_odometer_after_leaving_the_box() {
        let page = |km: &str, confirm: &str, focused: bool| {
            let mut first = edit("Indicație odometru", km);
            first.focused = focused;
            vec![first, edit("Confirmare indicație odometru", confirm)]
        };
        let mut op = Operation::default();
        assert_eq!(next(&page("5610", "", true), None, &mut op, &[]), None);
        assert_eq!(next(&page("56104", "", false), None, &mut op, &[]), write(1, "56104"));
        assert_eq!(op.km, Some(56104));
        // Corrected afterwards; but something typed by the inspector stays.
        assert_eq!(next(&page("56105", "56104", false), None, &mut op, &[]), write(1, "56105"));
        assert_eq!(next(&page("56106", "77", false), None, &mut op, &[]), None);
        // The reading of the previous ITP comes first and is never used.
        let real = |km: &str| {
            vec![
                edit("Indicație odometru la ITP precedentă", "40000"),
                edit("Data ultimei inspecții", "01.02.2025"),
                edit("Indicație odometru", km),
                edit("Confirmare indicație odometru", ""),
            ]
        };
        let mut op = Operation::default();
        assert_eq!(next(&real(""), None, &mut op, &[]), None);
        assert_eq!(op.km, None);
        assert_eq!(next(&real("56104"), None, &mut op, &[]), write(3, "56104"));
        assert_eq!(op.km, Some(56104));
        // Other ways to write it, and a page where the second box cannot be read.
        let mut op = Operation::default();
        next(&[edit("Indicație odometru (km) *", "156.104")], None, &mut op, &[]);
        assert_eq!(op.km, Some(156_104));
    }

    #[test]
    fn says_once_why_there_is_no_folder() {
        let page = step2([""; 6], "", "");
        let mut op = Operation::default();
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Tell(t)) if t.contains("kilometrajul")));
        assert_eq!(next(&page, None, &mut op, &[]), None);
        op.km = Some(5);
        // Still looking.
        assert_eq!(next(&page, None, &mut op, &[]), None);
        op.no_folder = Some("Niciun dosar.".into());
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Tell(t)) if t.starts_with("Niciun dosar.")));
        assert_eq!(next(&page, None, &mut op, &[]), None);
        assert!(op.describe().ends_with("5 km · Niciun dosar."));
    }

    fn step2(values: [&str; 6], brakes: &str, emissions: &str) -> Vec<Node> {
        let combo = |name: &str, chosen: &str| Node { value: chosen.into(), ..at(COMBO_BOX, name) };
        vec![
            edit("Coeficient frână de serviciu", values[0]),
            edit("Coeficient frână de staționare", values[1]),
            combo(BRAKES, brakes),
            edit("CO la mers în gol (%)", values[2]),
            edit("CO la mers în gol accelerat (%)", values[3]),
            edit("Lambda", values[4]),
            edit("HC", values[5]),
            combo(EMISSIONS, emissions),
        ]
    }
    const FULL: [&str; 6] = ["62.5", "34.1", "0.02", "0.01", "1.014", "3"];
    const BRAKES: &str = "Conformitate rezultate frâne";
    const EMISSIONS: &str = "Conformitate rezultate emisii";
    const YES: &str = "Rezultatele sunt conforme";
    const NO: &str = "Rezultatele nu sunt conforme";

    /// The page with one of its lists open.
    fn open_list(mut page: Vec<Node>, name: &str) -> Vec<Node> {
        let item = |name: &str| Node { depth: 1, ..at(LIST_ITEM, name) };
        page.extend([at(LIST, name), item(YES), item(NO)]);
        page
    }
    fn choose(index: usize, what: &'static str) -> Option<Action> {
        Some(Action::Choose { index, what })
    }
    fn complete() -> CarFolder {
        let mut folder = folder("Admis");
        folder.reports[1].1.hc = Some(["5".into(), "3".into()]);
        folder
    }
    fn ready() -> Operation {
        Operation { folder: Some(complete()), ..Default::default() }
    }

    #[test]
    fn fills_in_measurements_then_both_results() {
        let mut op = ready();
        let mut values = [""; 6];
        for (i, (index, text)) in [0, 1, 3, 4, 5, 6].into_iter().zip(FULL).enumerate() {
            assert_eq!(next(&step2(values, "", ""), None, &mut op, &[]), write(index, text));
            values[i] = text;
        }
        assert_eq!(next(&step2(FULL, "", ""), None, &mut op, &[]), Some(Action::Open { index: 2 }));
        assert_eq!(next(&open_list(step2(FULL, "", ""), BRAKES), None, &mut op, &[]), choose(9, "Frâne"));
        assert_eq!(next(&step2(FULL, YES, ""), None, &mut op, &[]), Some(Action::Open { index: 7 }));
        assert_eq!(next(&open_list(step2(FULL, YES, ""), EMISSIONS), None, &mut op, &[]), choose(9, "Emisii"));
        assert_eq!(next(&step2(FULL, YES, YES), None, &mut op, &[]), None);
    }

    #[test]
    fn the_answer_shown_for_the_brakes_is_not_an_option() {
        // The brake box shows its answer as a text next to it.
        let mut op = ready();
        op.once("chose Brakes");
        let mut page = step2(FULL, YES, "");
        page.insert(3, Node { depth: 1, ..at(50020, YES) });
        assert_eq!(next(&page, None, &mut op, &[]), Some(Action::Open { index: 8 }));
        // The other list, still closing.
        assert_eq!(next(&open_list(page.clone(), BRAKES), None, &mut op, &[]), None);
        assert_eq!(next(&open_list(page, EMISSIONS), None, &mut op, &[]), choose(10, "Emisii"));
    }

    fn refused(op: &mut Operation, values: [&str; 6]) -> String {
        let Some(Action::Tell(text)) = next(&step2(values, "", ""), None, op, &[]) else { panic!("not refused") };
        text
    }

    #[test]
    fn never_chooses_conform_below_the_official_limits() {
        // Admis on the report, with its printed minimum of 50%, but 58% is needed.
        let mut op = ready();
        op.folder.as_mut().unwrap().reports[0].1.service = Some(("55".into(), Some(50.)));
        op.facts = Facts { category: Some("M1".into()), registered: chrono::NaiveDate::from_ymd_opt(2015, 1, 1), euro: None, built: None };
        let values = ["55", "34.1", "0.02", "0.01", "1.014", "3"];
        assert!(refused(&mut op, values).contains("minim 58%"));
        // The emissions are judged on their own.
        assert_eq!(next(&step2(values, "", ""), None, &mut op, &[]), Some(Action::Open { index: 7 }));
        op.facts.registered = chrono::NaiveDate::from_ymd_opt(2005, 1, 1);
        assert_eq!(checks(&step2(values, "", ""), &op)[0].verdict, Verdict::Good);

        let mut op = ready();
        op.folder.as_mut().unwrap().reports[0].1.service_imbalance = Some(35.);
        assert!(refused(&mut op, FULL).contains("maxim 30%"));

        let mut op = ready();
        op.once("chose Brakes");
        op.folder.as_mut().unwrap().reports[1].1.lambda = Some(["1".into(), "1.05".into()]);
        assert!(refused(&mut op, ["62.5", "34.1", "0.02", "0.01", "1.05", "3"]).contains("Lambda"));
    }

    #[test]
    fn never_chooses_conform_without_a_clear_pass() {
        for (result, values) in [("Respins", FULL), ("Adm1s", FULL), ("Admis", ["99", "34.1", "0.02", "0.01", "1.014", "3"])] {
            let mut op = ready();
            op.folder.as_mut().unwrap().reports[0].1 = reports::parse(&brakes("B01ABC", "1", result)).unwrap();
            assert!(refused(&mut op, values).starts_with("Frâne"), "{result}");
        }
        // HC missing from the report: filled in by the inspector, who then also decides.
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        op.once("chose Brakes");
        assert!(refused(&mut op, FULL).contains(UNREADABLE));
        // Already chosen by the inspector.
        assert_eq!(next(&step2(FULL, NO, NO), None, &mut ready(), &[]), None);
    }

    #[test]
    fn shows_checks_only_for_what_is_filled_in() {
        let op = Operation::default();
        assert!(checks(&step2([""; 6], "", ""), &op).is_empty());
        assert_eq!(checks(&step2(["62,5", "", "", "", "", "150"], "", ""), &op).iter().map(|c| c.verdict).collect::<Vec<_>>(), [Verdict::Good, Verdict::Bad]);
        assert!(checks(&[edit("Indicație odometru", "5")], &op).is_empty());
    }

    #[test]
    fn unclear_boxes_stay_empty() {
        let f = folder("Admis");
        let one = [(0, "co".to_string())];
        assert_eq!(value_for("co", &one, &f), None);
        assert_eq!(value_for("coeficient de opacitate", &one, &f), None);
        assert_eq!(value_for("lambda gpl", &one, &f), None);
        assert_eq!(value_for("co2", &one, &f), None);
        // The labels as SIRAR writes them.
        let real = ["co/cor mers x", "co/cor mers accelerat", "λ", "hc mers accelerat"];
        let boxes: Vec<(usize, String)> = real.iter().map(|l| (0, l.to_string())).collect();
        let values = real.map(|l| value_for(l, &boxes, &complete()));
        assert_eq!(values.map(Option::unwrap), ["0.02", "0.01", "1.014", "3"]);
    }

    #[test]
    fn uploads_each_slot_once_and_says_what_is_missing() {
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        let mut page = [
            at(50020, "Listing frânare"),
            at(50020, "Fotografie obligatorie"),
            button("Încarcă"),
            at(50020, "Listing OBD"),
            button("Încarcă"),
            at(50020, "Odometru"),
            button("Încarcă"),
        ];
        assert_eq!(next(&page, None, &mut op, &[]), Some(Action::Press { index: 2, then: Then::Upload("f.png".into()) }));
        assert_eq!(next(&page, None, &mut op, &[]), None);
        page[2] = button("Vizualizează");
        for what in ["listing obd", "odometru"] {
            let Some(Action::Tell(text)) = next(&page, None, &mut op, &[]) else { panic!("{what}") };
            assert!(text.contains(what), "{text}");
        }
        assert_eq!(next(&page, None, &mut op, &[]), None);
    }

    #[test]
    fn finds_the_slots_as_sirar_shows_them() {
        let text = |t: &str| at(50020, t);
        let mut page = vec![text("Capturi foto vehicul"), text("Captură foto odometru"), text("Fotografie obligatorie")];
        // Already uploaded: other buttons.
        page.extend([button("Vizualizare"), button("Șterge"), text("Captură foto suplimentară 1"), button("Încarcă")]);
        page.extend([text("Lipsă fotografie"), text("Capturi foto listing"), text("Captură foto listing frânare")]);
        page.extend([text("Fotografie obligatorie"), button("Încarcă"), text("Lipsă fotografie")]);
        page.extend([text("Captură foto listing poluare altele"), button("Încarcă")]);
        let mut op = ready();
        let mut busy = page.clone();
        busy.push(at(PROGRESS_BAR, ""));
        assert_eq!(next(&busy, None, &mut op, &[]), None);
        assert_eq!(next(&page, None, &mut op, &[]), Some(Action::Press { index: 11, then: Then::Upload("f.png".into()) }));
        assert_eq!(next(&page, None, &mut op, &[]), None);
    }

    /// The photo page of a petrol car as recorded at the station, with these slots filled.
    fn photo_page(filled: &[&str]) -> Vec<Node> {
        let slots = [
            ("la finalul ITP cu ansamblu vehicul cu ecusonul vizibil", true),
            ("zona stand frânare", true),
            ("compartiment motor", true),
            ("odometru", true),
            ("suplimentară 1", false),
            ("listing frânare", true),
            ("listing poluare", true),
            ("listing OBD", true),
            ("listing poluare altele", false),
            ("listing suplimentar 1", false),
            ("listing suplimentar 2", false),
        ];
        let mut page = vec![button("Pasul următor"), at(50020, "Capturi foto vehicul")];
        for (title, required) in slots {
            page.push(at(50020, &format!("Captură foto {title}")));
            if required {
                page.push(at(50020, "Fotografie obligatorie"));
            }
            if filled.iter().any(|f| title.contains(f)) {
                page.extend(["Vizualizează", "Șterge", "Descarcă fotografie"].map(button));
            } else {
                page.extend([button("Încarcă"), at(50020, "Lipsă fotografie")]);
            }
        }
        page
    }

    #[test]
    fn uploads_every_photo_and_report_one_after_the_other() {
        let root = tempfile::tempdir().unwrap();
        let all = [
            ("ansamblu", "ansamblu_vehicul.jpg"),
            ("zona stand", "stand_frane.jpg"),
            ("motor", "compartiment_motor.jpg"),
            ("odometru", "odometru.jpg"),
            ("listing frânare", "f.png"),
            ("listing poluare", "g.png"),
            ("listing OBD", "2026-12-18_18-10-17_1.png"),
            ("listing suplimentar 1", "2026-12-18_18-10-17_2.png"),
            ("listing suplimentar 2", "2026-12-18_18-10-17_3.png"),
        ];
        // An earlier scan of the same car stays in the folder.
        for file in all.iter().map(|(_, file)| *file).chain(["2026-12-18_09-00-00_1.png"]) {
            std::fs::write(root.path().join(file), "").unwrap();
        }
        let folder = CarFolder { path: root.path().into(), ..folder("Admis") };
        let mut op = Operation { folder: Some(folder), ..Default::default() };
        let mut filled = Vec::new();
        for (title, file) in all {
            let page = photo_page(&filled);
            let Some(Action::Press { index, then: Then::Upload(sent) }) = next(&page, None, &mut op, &[]) else {
                panic!("{title} is not uploaded")
            };
            assert_eq!((page[index].name.as_str(), sent.file_name().unwrap().to_str().unwrap()), ("Încarcă", file));
            assert!(page[..index].iter().rev().find(|n| n.name.starts_with("Captură")).unwrap().name.contains(title));
            // SIRAR is still busy with it.
            assert_eq!(next(&page, None, &mut op, &[]), None);
            filled.push(title);
        }
        assert_eq!(next(&photo_page(&filled), None, &mut op, &[]), None);
        // Deleted by the inspector: stays deleted.
        assert_eq!(next(&photo_page(&filled[1..]), None, &mut op, &[]), None);
        assert_eq!(next(&photo_page(&filled[..5]), None, &mut op, &[]), None);
        assert_eq!(op.uploading(), None);
    }

    #[test]
    fn diagnosis_pages_go_up_only_with_an_obd_slot_and_the_rest_is_told() {
        let root = tempfile::tempdir().unwrap();
        for page in 1..=4 {
            std::fs::write(root.path().join(format!("2026-12-18_18-10-17_{page}.png")), "").unwrap();
        }
        let start = || Operation {
            folder: Some(CarFolder { path: root.path().into(), plate: None, reports: Vec::new() }),
            ..Default::default()
        };
        let slots = |titles: &[&str]| -> Vec<Node> {
            titles.iter().flat_map(|t| [at(50020, &format!("Captură foto {t}")), button("Încarcă")]).collect()
        };
        let extras = ["listing suplimentar 1", "listing suplimentar 2"];
        assert_eq!(next(&slots(&extras), None, &mut start(), &[]), None);

        let mut op = start();
        let mut page = slots(&["listing OBD", extras[0], extras[1]]);
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Press { index: 1, .. })));
        page[1] = button("Vizualizează");
        let Some(Action::Tell(text)) = next(&page, None, &mut op, &[]) else { panic!("not told") };
        assert!(text.contains("4 pagini") && text.contains("încap 3"), "{text}");
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Press { index: 3, .. })));
    }

    #[test]
    fn tries_a_failed_upload_again_and_then_goes_on() {
        let mut op = ready();
        let page = photo_page(&["ansamblu", "zona stand", "motor", "odometru"]);
        let sent = |action: Option<Action>| match action {
            Some(Action::Press { then: Then::Upload(file), .. }) => file.to_string_lossy().into_owned(),
            other => format!("{other:?}"),
        };
        // The file dialog did not open.
        for _ in 0..2 {
            assert_eq!(sent(next(&page, None, &mut op, &[])), "f.png");
            assert_eq!(op.upload_failed(), Some(Slot::BrakeReport));
        }
        // It opened, but SIRAR never showed the picture.
        assert_eq!(sent(next(&page, None, &mut op, &[])), "f.png");
        for _ in 0..UPLOAD_MS / 100 {
            assert_eq!(next(&page, None, &mut op, &[]), None);
            op.now += 100;
        }
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Tell(t)) if t.contains("listing franare")));
        assert_eq!(sent(next(&page, None, &mut op, &[])), "g.png");

        // A progress bar that never goes away does not stop the uploads for good.
        let mut op = ready();
        let mut busy = page.clone();
        busy.push(at(PROGRESS_BAR, ""));
        let first = (0..100).find(|look| {
            op.now = look * 100;
            next(&busy, None, &mut op, &[]).is_some()
        });
        assert_eq!(first, Some(BUSY_MS / 100));
    }

    /// Plays SIRAR: each picture shows up some looks after it was sent, some clicks open no
    /// dialog, the progress bar may never go away, and the inspector may add a photo too.
    #[test]
    fn uploads_everything_on_a_slow_or_difficult_page() {
        let root = tempfile::tempdir().unwrap();
        for file in ["ansamblu_vehicul.jpg", "stand_frane.jpg", "compartiment_motor.jpg", "odometru.jpg"] {
            std::fs::write(root.path().join(file), "").unwrap();
        }
        let titles = [
            ("ansamblu_vehicul.jpg", "ansamblu"),
            ("stand_frane.jpg", "zona stand"),
            ("compartiment_motor.jpg", "motor"),
            ("odometru.jpg", "odometru"),
            ("f.png", "listing frânare"),
            ("g.png", "listing poluare"),
        ];
        for delay in [0, 1, 3, 30, 140] {
            for bar in ["never", "while sending", "always"] {
                for failing in [0, 2] {
                    for by_hand in [None, Some("motor")] {
                        let folder = CarFolder { path: root.path().into(), ..folder("Admis") };
                        let mut op = Operation { folder: Some(folder), ..Default::default() };
                        let (mut filled, mut sent) = (Vec::new(), Vec::new());
                        let mut arriving: Option<(u32, &str)> = None;
                        let (mut clicks, mut idle, mut longest) = (0, 0, 0);
                        for look in 0..2000 {
                            op.now = look * 100;
                            if look == 2 {
                                filled.extend(by_hand);
                            }
                            arriving = match arriving {
                                Some((0, title)) => {
                                    filled.push(title);
                                    None
                                }
                                Some((left, title)) => Some((left - 1, title)),
                                None => None,
                            };
                            if filled.len() == titles.len() {
                                break;
                            }
                            let mut page = photo_page(&filled);
                            if bar == "always" || bar == "while sending" && arriving.is_some() {
                                page.push(at(PROGRESS_BAR, ""));
                            }
                            idle += 1;
                            match next(&page, None, &mut op, &[]) {
                                None => {}
                                Some(Action::Press { then: Then::Upload(file), .. }) => {
                                    let waited = std::mem::take(&mut idle);
                                    if clicks > 0 {
                                        longest = longest.max(waited);
                                    }
                                    clicks += 1;
                                    assert!(arriving.is_none(), "two at the same time");
                                    if clicks <= failing {
                                        op.upload_failed();
                                        continue;
                                    }
                                    let name = file.file_name().unwrap().to_str().unwrap().to_string();
                                    arriving = Some((delay, titles.iter().find(|t| t.0 == name).unwrap().1));
                                    sent.push(name);
                                }
                                other => panic!("{other:?}"),
                            }
                        }
                        let case = format!("{delay} {bar} {failing} {by_hand:?}: {sent:?}");
                        assert_eq!(filled.len(), titles.len(), "{case}");
                        assert_eq!(sent.len() + by_hand.iter().len(), titles.len(), "{case}");
                        // The next picture follows at the very look that shows the one before.
                        assert!(longest <= delay + 1, "{longest} looks, {case}");
                    }
                }
            }
        }
    }

    #[test]
    fn says_which_value_is_missing() {
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        let page = step2(["62.5", "34.1", "0.02", "0.01", "1.014", ""], YES, "");
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Tell(t)) if t.contains("„HC”")));
        assert_eq!(next(&page, None, &mut op, &[]), None);
    }

    #[test]
    fn fills_in_and_judges_a_diesel() {
        let page = |value: &str, emissions: &str| {
            let combo = |name: &str, chosen: &str| Node { value: chosen.into(), ..at(COMBO_BOX, name) };
            vec![
                edit("Coeficient frână de serviciu", "62.5"),
                edit("Coeficient frână de staționare", "34.1"),
                combo(BRAKES, YES),
                edit("Coeficient de opacitate", value),
                combo(EMISSIONS, emissions),
            ]
        };
        let diesel = |value: &str| {
            let mut folder = folder("Admis");
            folder.reports[1].1 = reports::parse(&smoke("B01ABC", "1", value)).unwrap();
            Operation { folder: Some(folder), ..Default::default() }
        };
        let mut op = diesel("0.00");
        assert_eq!(next(&page("", ""), None, &mut op, &[]), write(3, "0.00"));
        // The box may show it shorter.
        assert_eq!(next(&page("0", ""), None, &mut op, &[]), Some(Action::Open { index: 4 }));
        assert_eq!(next(&open_list(page("0", ""), EMISSIONS), None, &mut op, &[]), choose(6, "Emisii"));
        // Above the printed maximum, or changed by the inspector.
        for (report, shown) in [("0.80", "0.80"), ("0.35", "0.3")] {
            let mut op = diesel(report);
            assert!(matches!(next(&page(shown, ""), None, &mut op, &[]), Some(Action::Tell(t)) if t.starts_with("Emisii")));
        }
        assert_eq!(folders::file_for(op.folder.as_ref().unwrap(), Slot::GasReport), Some("g.png".into()));
    }

    #[test]
    fn plate_only_in_its_own_box() {
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        let page = [edit("Număr de înregistrare", ""), edit("Număr de înmatriculare", ""), button("Salvează rezultat ITP")];
        assert_eq!(next(&page, None, &mut op, &[]), write(1, "B01ABC"));
        assert_eq!(next(&page, None, &mut op, &[]), None);
    }

    #[test]
    fn takes_a_picture_and_renames_when_the_card_is_complete() {
        let page = [at(50020, "ITP salvat"), at(50020, "Cod tranzacție:"), at(50020, "AB12CD34EF"), button("Continuă")];
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        // Not while the card is still appearing.
        let mut early = page.to_vec();
        early.push(at(PROGRESS_BAR, ""));
        assert_eq!(next(&early, None, &mut op, &[]), None);
        assert_eq!(next(&early, None, &mut op, &[]), None);
        assert_eq!(next(&page, None, &mut op, &[]), None);
        let rename = |screenshot| Some(Action::Rename { folder: "x".into(), code: "AB12CD34EF".into(), screenshot });
        assert_eq!(next(&page, None, &mut op, &[]), rename(true));
        assert_eq!(next(&page, Some("salvat"), &mut op, &[]), None);
        // By hand, once more.
        assert_eq!(next(&page, Some("AB12CD34EF "), &mut op, &[]), rename(false));
        assert_eq!(next(&page, Some("AB12CD34EF"), &mut op, &[]), None);
        assert!(matches!(next(&page, None, &mut Operation::default(), &[]), Some(Action::Tell(_))));

        // "Continuă" pressed at once.
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        assert_eq!(next(&page, None, &mut op, &[]), None);
        assert_eq!(next(&[at(50020, "Se încarcă")], None, &mut op, &[]), None);
        let certificate = [at(50020, "Certificat ITP")];
        assert_eq!(next(&certificate, None, &mut op, &[]), rename(false));
        assert_eq!(next(&certificate, None, &mut op, &[]), None);
    }
}
