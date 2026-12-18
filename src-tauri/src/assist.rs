//! What the assistant does on each SIRAR screen, after the login. Plain data in and out;
//! `lib.rs` carries the actions out, and only in the active window.
//!
//! It never goes to the next step and never saves. Everything is tried once per
//! operation, and boxes the inspector has filled in are left alone.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::board::Car;
use crate::folders::{self, CarFolder, Slot};
use crate::login::only_button;
use crate::reports::{Kind, Report};
use crate::screen::{Node, clean, labelled_boxes, normalize};

const COMBO_BOX: i32 = 50003;
pub const OPEN_REPORT: &str = "tipareste raport itp";
pub const UPLOAD: &str = "incarca";
pub const PRINT: [&str; 6] = ["print", "tipareste", "imprima", "printeaza", "imprimare", "tiparire"];
const CONFORM: &str = "rezultatele sunt conforme";

#[derive(Debug, PartialEq)]
pub enum Action {
    Write { index: usize, text: String },
    Press { index: usize, then: Then },
    Open { index: usize },
    Choose { index: usize },
    Screenshot(PathBuf),
    Rename { folder: PathBuf, code: String },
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
    pub civ: Option<String>,
    pub vin: Option<String>,
    /// A short (pre-1981) chassis number seen once; it may still be half typed.
    pub unsure_vin: Option<String>,
    pub identification_saved: bool,
    pub itp_saved: bool,
    pub km: Option<u32>,
    pub folder: Option<CarFolder>,
    copied_km: Option<String>,
    last_vin_box: String,
    tried: HashSet<String>,
}

impl Operation {
    /// True the first time only.
    pub fn once(&mut self, what: &str) -> bool {
        self.tried.insert(what.to_string())
    }
    fn did(&self, what: &str) -> bool {
        self.tried.contains(what)
    }
}

pub fn next(nodes: &[Node], selected: Option<&str>, op: &mut Operation, cars: &[Car]) -> Option<Action> {
    let names: Vec<String> = nodes.iter().map(|n| normalize(&n.name)).collect();
    let boxes = labelled_boxes(nodes);
    let has = |text: &str| names.iter().any(|n| n.contains(text));

    search(nodes, &boxes, op, cars)
        .or_else(|| printing(nodes, &names, op))
        .or_else(|| after_itp(&names, selected, op))
        .or_else(|| odometer(nodes, &boxes, op))
        .or_else(|| measurements(nodes, &names, &boxes, op))
        .or_else(|| uploads(nodes, &names, op))
        .or_else(|| if has("salveaza rezultat itp") { plate(nodes, &boxes, op) } else { None })
}

/// CIV typed: adds the VIN. Last 4 of the VIN typed: adds both.
fn search(nodes: &[Node], boxes: &[(usize, String)], op: &mut Operation, cars: &[Car]) -> Option<Action> {
    let civ_box = boxes.iter().find(|(_, l)| l.contains("serie civ"))?.0;
    let vin_box = boxes.iter().find(|(_, l)| l.contains("numar identificare"))?.0;
    only_button(nodes, "cauta")?;
    let (civ, vin) = (clean(&nodes[civ_box].value), clean(&nodes[vin_box].value));
    let settled = std::mem::replace(&mut op.last_vin_box, vin.clone()) == vin;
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
        return op.once(&format!("civ {vin}")).then_some(Action::Write { index: civ_box, text: whole });
    }
    None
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
        return None;
    };
    let mut buttons = PRINT.iter().filter_map(|name| only_button(nodes, name));
    let index = buttons.next().filter(|_| buttons.next().is_none())?;
    op.once(what).then_some(Action::Press { index, then: Then::Print })
}

fn after_itp(names: &[String], selected: Option<&str>, op: &mut Operation) -> Option<Action> {
    if !names.iter().any(|n| n.contains("itp salvat")) {
        return None;
    }
    let code = transaction_code(names)?;
    op.itp_saved = true;
    let Some(folder) = op.folder.as_ref().map(|f| f.path.clone()) else {
        return op
            .once("no folder")
            .then(|| Action::Tell("Nu știu dosarul mașinii. Salvați captura și redenumiți pozele dvs.".into()));
    };
    if op.once("screenshot") {
        return Some(Action::Screenshot(folder.join("itp_salvat.png")));
    }
    // The inspector double-clicks the code to start the renaming.
    (selected.is_some_and(|s| normalize(s) == code) && op.once("rename"))
        .then(|| Action::Rename { folder, code: code.to_uppercase() })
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
    let first = boxes.iter().find(|(_, l)| l.starts_with("indicatie odometru"))?.0;
    let second = boxes.iter().find(|(_, l)| l.starts_with("confirmare indicatie odometru"))?.0;
    let typed = nodes[first].value.trim();
    // Still in the box: the inspector is not done typing.
    if nodes[first].focused || typed.is_empty() {
        return None;
    }
    let km: u32 = typed.replace(['.', ' '], "").parse().ok()?;
    if op.km != Some(km) {
        op.km = Some(km);
        op.folder = None;
    }
    let confirmation = nodes[second].value.trim();
    let ours = confirmation.is_empty() || op.copied_km.as_deref() == Some(confirmation);
    if ours && confirmation != typed && op.copied_km.as_deref() != Some(typed) {
        op.copied_km = Some(typed.to_string());
        return Some(Action::Write { index: second, text: typed.to_string() });
    }
    None
}

fn measurements(nodes: &[Node], names: &[String], boxes: &[(usize, String)], op: &mut Operation) -> Option<Action> {
    let find = |word: &str| boxes.iter().find(|(_, l)| l.contains("fran") && l.contains(word)).map(|b| b.0);
    let (service, parking) = (find("serviciu")?, find("stationare")?);
    let Some(folder) = op.folder.clone() else {
        return (op.km.is_some() && op.once("no reports")).then(|| {
            Action::Tell("Nu am găsit (încă) un singur dosar cu acest kilometraj. Verificați dosarul de poze.".into())
        });
    };
    for (index, label) in boxes {
        if let Some(text) = value_for(label, boxes, &folder)
            && nodes[*index].value.trim().is_empty()
            && op.once(&format!("value {index} {label}"))
        {
            return Some(Action::Write { index: *index, text });
        }
    }

    // "Rezultatele sunt conforme" for the brakes, only if the report itself says so.
    let Some((_, report)) = folder.report(|r| r.kind == Kind::Brakes) else {
        return op.once("no brakes").then(|| Action::Tell("Nu găsesc raportul de frâne în dosar.".into()));
    };
    let typed = [service, parking].map(|i| nodes[i].value.trim().replace(',', "."));
    if typed.iter().any(String::is_empty) {
        return None;
    }
    if !brakes_pass(report, &typed) {
        return op.once("brakes not passed").then(|| {
            Action::Tell("Raportul de frâne nu confirmă rezultatul. Alegeți conformitatea dvs.".into())
        });
    }
    let from = service.max(parking);
    let brakes_end = boxes.iter().map(|b| b.0).find(|i| *i > from).unwrap_or(nodes.len());
    let combo = (from..brakes_end).find(|i| nodes[*i].control_type == COMBO_BOX)?;
    let chosen = normalize(&nodes[combo].value);
    let empty = chosen.is_empty() || ["selecta", "alege"].iter().any(|w| chosen.contains(w));
    if !empty || op.did("conform") {
        return None;
    }
    let options = |range: std::ops::Range<usize>| -> Vec<usize> { range.filter(|i| *i != combo && names[*i] == CONFORM).collect() };
    let next_combo = (combo + 1..nodes.len()).find(|i| nodes[*i].control_type == COMBO_BOX).unwrap_or(nodes.len());
    // The options are inside the box, or in a list that opens at the end of the page.
    let inside = options(combo + 1..next_combo);
    let found = if inside.is_empty() && op.did("open conform") { options(0..nodes.len()) } else { inside };
    match found[..] {
        [] => op.once("open conform").then_some(Action::Open { index: combo }),
        // A list item and the text inside it count once.
        [index, ..] if found.iter().all(|i| *i == index || nodes[*i].depth > nodes[index].depth) => {
            op.once("conform").then_some(Action::Choose { index })
        }
        _ => op.once("conform").then(|| Action::Tell("Alegeți conformitatea frânelor dvs.".into())),
    }
}

fn brakes_pass(report: &Report, typed: &[String; 2]) -> bool {
    let ok = |value: &Option<(String, Option<f64>)>, typed: &String| {
        value.as_ref().is_some_and(|(value, minimum)| {
            value == typed
                && minimum.is_some_and(|min| value.parse::<f64>().is_ok_and(|v| v >= min))
        })
    };
    report.passed == Some(true) && ok(&report.service, &typed[0]) && ok(&report.parking, &typed[1])
}

/// The value a box on the measurements page asks for, if its label says so clearly.
fn value_for(label: &str, boxes: &[(usize, String)], folder: &CarFolder) -> Option<String> {
    let has = |word: &str| label.contains(word);
    if has("fran") {
        let (_, report) = folder.report(|r| r.kind == Kind::Brakes)?;
        let value = if has("serviciu") {
            &report.service
        } else if has("stationare") {
            &report.parking
        } else {
            return None;
        };
        return value.as_ref().map(|(v, _)| v.clone());
    }
    let symbol = |label: &str| {
        let words: Vec<&str> = label.split(|c: char| !c.is_alphanumeric()).collect();
        ["lambda", "hc", "co"].into_iter().find(|s| words.contains(s))
    };
    let which = symbol(label)?;
    let alternative = folders::alternative(label);
    let (_, report) = folder.report(|r| r.kind == Kind::Gas && folders::alternative(&r.fuel) == alternative)?;
    let values = match which {
        "co" => &report.co,
        "hc" => &report.hc,
        _ => &report.lambda,
    };
    let [idle, high] = values.as_ref()?;
    if ["accelerat", "ridicat"].iter().any(|w| has(w)) {
        return Some(high.clone());
    }
    if ["gol", "ralanti"].iter().any(|w| has(w)) {
        return Some(idle.clone());
    }
    // CO is asked for at both speeds, so without one in the label it is not clear.
    // Lambda and HC count at high idle, the ones printed in bold on the report.
    let alone = boxes.iter().filter(|(_, l)| symbol(l) == Some(which) && folders::alternative(l) == alternative).count() == 1;
    (which != "co" && alone).then(|| high.clone())
}

fn uploads(nodes: &[Node], names: &[String], op: &mut Operation) -> Option<Action> {
    let folder = op.folder.clone()?;
    let buttons: Vec<usize> = (0..nodes.len()).filter(|i| nodes[*i].control_type == 50000 && names[*i] == UPLOAD).collect();
    let mut from = 0;
    for button in buttons {
        // The title of a slot is among the last few texts before its button.
        let texts: Vec<&str> = names[from..button].iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
        let title = texts[texts.len().saturating_sub(4)..].join(" ");
        from = button + 1;
        let Some(slot) = folders::slot(&title) else { continue };
        if slot == Slot::Diagnosis || !nodes[button].enabled || !op.once(&format!("upload {slot:?}")) {
            continue;
        }
        return Some(match folders::file_for(&folder, slot) {
            Some(file) => Action::Press { index: button, then: Then::Upload(file) },
            None => Action::Tell(format!("Nu găsesc în dosar poza pentru: {title}.")),
        });
    }
    None
}

fn plate(nodes: &[Node], boxes: &[(usize, String)], op: &mut Operation) -> Option<Action> {
    let index = boxes.iter().find(|(_, l)| l.contains("inmatriculare") && l.contains("num"))?.0;
    let text = op.folder.as_ref()?.plate.clone()?;
    (nodes[index].value.trim().is_empty() && op.once("plate")).then_some(Action::Write { index, text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::{self, tests::{brakes, gas}};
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
        Car { id, label: String::new(), civ: Some(civ.into()), vin: Some(vin.into()), ready_at: 0, alerted: false, done_at: None }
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
        assert_eq!(next(&page("", "0002"), None, &mut op, &cars), write(0, "L999999"));
        assert_eq!(next(&page("L999999", "0002"), None, &mut op, &cars), write(1, "WVWZZZ1JZ3W000002"));

        // Two cars end the same, or the VIN already typed is different.
        let same = [car(1, "K123456", VIN), car(2, "L999999", "TMBZZZ1JZ3W000001")];
        let mut op = Operation::default();
        next(&page("", "0001"), None, &mut op, &same);
        assert_eq!(next(&page("", "0001"), None, &mut op, &same), None);
        assert_eq!(next(&page("K123456", "ABCDEFG"), None, &mut Operation::default(), &cars), None);
    }

    #[test]
    fn prints_each_document_once() {
        let mut op = Operation::default();
        let saved = [at(50020, "Identificare salvată"), button("Tipărește raport ITP"), button("Efectuează ITP")];
        assert_eq!(next(&saved, None, &mut op, &[]), Some(Action::Press { index: 1, then: Then::Nothing }));
        assert_eq!(next(&saved, None, &mut op, &[]), None);
        let report = [at(50020, "Raport ITP"), button("Print"), button("Efectuează ITP")];
        assert_eq!(next(&report, None, &mut op, &[]), Some(Action::Press { index: 1, then: Then::Print }));
        assert_eq!(next(&report, None, &mut op, &[]), None);
        // Opened by the inspector, e.g. from the history: not ours to print.
        let certificate = [at(50020, "Certificat ITP"), button("Print")];
        assert_eq!(next(&report, None, &mut Operation::default(), &[]), None);
        assert_eq!(next(&certificate, None, &mut op, &[]), None);
        op.itp_saved = true;
        assert_eq!(next(&certificate, None, &mut op, &[]), Some(Action::Press { index: 1, then: Then::Print }));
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
    }

    fn step2(values: [&str; 5], conform: &str) -> Vec<Node> {
        let mut combo = at(COMBO_BOX, "Conformitate");
        combo.value = conform.into();
        vec![
            edit("Coeficient frână de serviciu", values[0]),
            edit("Coeficient frână de staționare", values[1]),
            combo,
            edit("CO la mers în gol (%)", values[2]),
            edit("CO la mers în gol accelerat (%)", values[3]),
            edit("Lambda", values[4]),
            edit("HC", "5"),
            at(COMBO_BOX, "Conformitate"),
        ]
    }

    #[test]
    fn fills_in_measurements_then_the_brake_result() {
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        let mut values = [""; 5];
        for (i, (index, text)) in [(0, "62.5"), (1, "34.1"), (3, "0.02"), (4, "0.01"), (5, "1.014")].into_iter().enumerate() {
            assert_eq!(next(&step2(values, ""), None, &mut op, &[]), write(index, text));
            values[i] = text;
        }
        assert_eq!(next(&step2(values, ""), None, &mut op, &[]), Some(Action::Open { index: 2 }));
        let mut open = step2(values, "");
        open.extend([at(50007, "Rezultatele sunt conforme"), at(50007, "Rezultatele nu sunt conforme")]);
        assert_eq!(next(&open, None, &mut op, &[]), Some(Action::Choose { index: 8 }));
        assert_eq!(next(&open, None, &mut op, &[]), None);
    }

    #[test]
    fn never_chooses_conform_without_a_pass() {
        let full = ["62.5", "34.1", "0", "0", "1"];
        for (result, values) in [("Respins", full), ("Adm1s", full), ("Admis", ["99", "34.1", "0", "0", "1"])] {
            let mut op = Operation { folder: Some(folder(result)), ..Default::default() };
            assert!(matches!(next(&step2(values, ""), None, &mut op, &[]), Some(Action::Tell(_))), "{result}");
            assert_eq!(next(&step2(values, ""), None, &mut op, &[]), None);
        }
        // Already chosen by the inspector.
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        assert_eq!(next(&step2(full, "Rezultatele nu sunt conforme"), None, &mut op, &[]), None);
    }

    #[test]
    fn unclear_boxes_stay_empty() {
        let f = folder("Admis");
        let one = [(0, "co".to_string())];
        assert_eq!(value_for("co", &one, &f), None);
        assert_eq!(value_for("coeficient de opacitate", &one, &f), None);
        assert_eq!(value_for("lambda gpl", &one, &f), None);
        assert_eq!(value_for("co2", &one, &f), None);
    }

    #[test]
    fn uploads_each_slot_once_and_says_what_is_missing() {
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        let page = [
            at(50020, "Listing frânare"),
            at(50020, "Fotografie obligatorie"),
            button("Încarcă"),
            at(50020, "Listing OBD"),
            button("Încarcă"),
            at(50020, "Odometru"),
            button("Încarcă"),
        ];
        assert_eq!(next(&page, None, &mut op, &[]), Some(Action::Press { index: 2, then: Then::Upload("f.png".into()) }));
        assert!(matches!(next(&page, None, &mut op, &[]), Some(Action::Tell(_))));
        assert_eq!(next(&page, None, &mut op, &[]), None);
    }

    #[test]
    fn plate_only_in_its_own_box() {
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        let page = [edit("Număr de înregistrare", ""), edit("Număr de înmatriculare", ""), button("Salvează rezultat ITP")];
        assert_eq!(next(&page, None, &mut op, &[]), write(1, "B01ABC"));
        assert_eq!(next(&page, None, &mut op, &[]), None);
    }

    #[test]
    fn screenshot_then_rename_on_double_click() {
        let page = [at(50020, "ITP salvat"), at(50020, "Cod tranzacție:"), at(50020, "AB12CD34EF"), button("Continuă")];
        let mut op = Operation { folder: Some(folder("Admis")), ..Default::default() };
        assert_eq!(next(&page, None, &mut op, &[]), Some(Action::Screenshot("x/itp_salvat.png".into())));
        assert_eq!(next(&page, Some("salvat"), &mut op, &[]), None);
        let rename = Action::Rename { folder: "x".into(), code: "AB12CD34EF".into() };
        assert_eq!(next(&page, Some("AB12CD34EF "), &mut op, &[]), Some(rename));
        assert_eq!(next(&page, Some("AB12CD34EF"), &mut op, &[]), None);
        assert!(matches!(next(&page, None, &mut Operation::default(), &[]), Some(Action::Tell(_))));
    }
}
