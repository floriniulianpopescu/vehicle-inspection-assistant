//! Finds a car's photo folder and the right file for each upload, and renames the files.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{Datelike, NaiveDate};

use crate::diagnosis;
use crate::reports::{self, Kind, Report, Word, is_plate};
use crate::screen::normalize;

const MONTHS: [&str; 12] = [
    "ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie", "octombrie",
    "noiembrie", "decembrie",
];

#[derive(Debug, Clone, PartialEq)]
pub struct CarFolder {
    pub path: PathBuf,
    pub plate: Option<String>,
    /// Oldest first.
    pub reports: Vec<(PathBuf, Report)>,
}

impl CarFolder {
    /// The newest report that fits: a repeated test replaces the earlier one.
    pub fn report(&self, fits: impl Fn(&Report) -> bool) -> Option<&(PathBuf, Report)> {
        self.reports.iter().rev().find(|(_, r)| fits(r))
    }
}

/// The folder of a day somewhere under the root: <root>/[year]/[month]/<day>.
pub fn day_folder(root: &Path, date: NaiveDate) -> Option<PathBuf> {
    let is_year = |p: &PathBuf| {
        let name = normalize(&name(p));
        // "noiembrie 2026" is a month.
        numbers(p) == [date.year() as u32] && !MONTHS.iter().any(|m| name.contains(m))
    };
    let mut bases: Vec<PathBuf> = children(root).into_iter().filter(is_year).collect();
    bases.push(root.to_path_buf());
    bases.iter().find_map(|base| {
        let inside = children(base);
        inside
            .iter()
            .filter(|p| is_month(p, date))
            .find_map(|month| children(month).into_iter().find(|p| is_day(p, date)))
            .or_else(|| inside.into_iter().find(|p| is_day(p, date)))
    })
}

fn is_month(path: &Path, date: NaiveDate) -> bool {
    let name = normalize(&name(path));
    let numbers = numbers(path);
    let same_year = numbers.iter().all(|n| *n < 1000 || *n == date.year() as u32);
    same_year && (name.contains(MONTHS[date.month0() as usize]) || numbers.first() == Some(&date.month()) && !has_letters(&name))
}

fn is_day(path: &Path, date: NaiveDate) -> bool {
    let (d, m, y) = (date.day(), date.month(), date.year() as u32);
    let name = normalize(&name(path));
    if has_letters(&name) && !name.contains(MONTHS[date.month0() as usize]) {
        return false;
    }
    let numbers = numbers(path);
    [&[d][..], &[d, m], &[d, y], &[d, m, y], &[y, m, d]].contains(&&numbers[..])
}

fn has_letters(name: &str) -> bool {
    name.chars().any(char::is_alphabetic)
}

fn numbers(path: &Path) -> Vec<u32> {
    name(path).split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn children(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut folders: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    folders.sort();
    folders
}

fn images(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && matches!(extension(p).as_str(), "jpg" | "jpeg" | "png"))
        .collect();
    files.sort();
    files
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Remembers what was read, so each picture is read only once.
#[derive(Default)]
pub struct Library {
    read: HashMap<PathBuf, (SystemTime, Option<Report>)>,
}

impl Library {
    /// Reads the reports of every car in a day folder.
    pub fn scan(&mut self, day: &Path, recognize: &dyn Fn(&Path) -> Option<Vec<Word>>) -> Vec<CarFolder> {
        children(day).into_iter().map(|path| self.car(path, recognize)).collect()
    }

    fn car(&mut self, path: PathBuf, recognize: &dyn Fn(&Path) -> Option<Vec<Word>>) -> CarFolder {
        let mut found = Vec::new();
        for file in images(&path) {
            let file_name = normalize(&name(&file));
            // The photos taken with the tablet are .jpg and hold no report.
            let may_be_report = extension(&file) == "png"
                || !file_name.contains("stand")
                    && ["raport", "frane", "noxe", "gaze"].iter().any(|w| file_name.contains(w));
            let Some(changed) = fs::metadata(&file).and_then(|m| m.modified()).ok().filter(|_| may_be_report) else {
                continue;
            };
            let known = self.read.get(&file).filter(|(time, _)| *time == changed).map(|(_, report)| report.clone());
            let report = match known {
                Some(report) => report,
                None => {
                    // Not readable now (still being copied?): try again at the next scan.
                    let Some(words) = recognize(&file) else { continue };
                    let report = reports::parse(&words);
                    self.read.insert(file.clone(), (changed, report.clone()));
                    report
                }
            };
            if let Some(report) = report {
                found.push((changed, file, report));
            }
        }
        found.sort_by_key(|(time, ..)| *time);
        let reports: Vec<_> = found.into_iter().map(|(_, file, report)| (file, report)).collect();
        CarFolder { plate: plate(&path, &reports), path, reports }
    }
}

/// The folder's own name if it is a plate, otherwise the one all reports agree on.
fn plate(folder: &Path, reports: &[(PathBuf, Report)]) -> Option<String> {
    let own: String = name(folder).chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase();
    let mut printed: Vec<&String> = reports.iter().filter_map(|(_, r)| r.plate.as_ref()).collect();
    printed.dedup();
    if is_plate(&own) {
        // One misread character is allowed; more means another car's report.
        return printed.iter().all(|p| differences(p, &own) <= 1).then_some(own);
    }
    match printed[..] {
        [one] => Some(one.clone()),
        _ => None,
    }
}

fn differences(a: &str, b: &str) -> usize {
    if a.len() != b.len() { usize::MAX } else { a.chars().zip(b.chars()).filter(|(a, b)| a != b).count() }
}

/// The only folder whose reports show this mileage, and no other car's data.
pub fn find<'a>(folders: &'a [CarFolder], km: u32, vin: Option<&str>) -> Result<&'a CarFolder, usize> {
    let fits = |folder: &&CarFolder| {
        let mileage = |equipment: bool| -> Vec<u32> {
            let wanted = |r: &Report| (r.kind != Kind::Diagnosis) == equipment;
            folder.reports.iter().filter(|(_, r)| wanted(r)).filter_map(|(_, r)| r.km).collect()
        };
        let mut seen = mileage(true);
        if seen.is_empty() {
            seen = mileage(false);
        }
        // A few misread characters are fine; a different VIN is a different car.
        let other_car = vin.is_some_and(|vin| {
            folder.reports.iter().filter_map(|(_, r)| r.vin.as_ref()).any(|found| differences(found, vin) > 3)
        });
        folder.plate.is_some() && !seen.is_empty() && seen.iter().all(|k| *k == km) && !other_car
    };
    let found: Vec<&CarFolder> = folders.iter().filter(fits).collect();
    match found[..] {
        [one] => Ok(one),
        _ => Err(found.len()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Vehicle,
    BrakeArea,
    Engine,
    Odometer,
    BrakeReport,
    GasReport,
    /// Emissions on GPL, GNC or GNL.
    AltFuelReport,
    /// Page 1 of the diagnosis report.
    Diagnosis,
    /// "Listing suplimentar" 1, 2...: the next pages of it.
    Extra(usize),
}

/// Which picture an upload slot asks for, from the text around its button.
pub fn slot(text: &str) -> Option<Slot> {
    // As the owner gave them. The words below catch small differences.
    const TITLES: [(&str, Slot); 4] = [
        ("captura foto la finalul itp cu ansamblu vehicul cu ecusonul vizibil", Slot::Vehicle),
        ("captura foto zona stand franare", Slot::BrakeArea),
        ("captura foto compartiment motor", Slot::Engine),
        ("captura foto odometru", Slot::Odometer),
    ];
    if let Some((_, slot)) = TITLES.iter().find(|(title, _)| text.contains(title)) {
        return Some(*slot);
    }
    if let Some((_, number)) = text.split_once("listing suplimentar") {
        let number = number.trim_start_matches(|c: char| !c.is_ascii_digit()).chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
        return (number > 0).then_some(Slot::Extra(number));
    }
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    Some(if has(&["obd", "diagnoz", "diagnostic"]) {
        Slot::Diagnosis
    } else if has(&["listing", "raport"]) {
        match (has(&["polu", "emisi", "noxe"]), has(&["fran"])) {
            (true, false) if has(&["gpl", "gnc", "gnl"]) => Slot::AltFuelReport,
            // "Listing poluare" with one more word is another, optional slot.
            (true, false) if text.split_once("poluare").is_some_and(|(_, rest)| !extra(rest).is_empty()) => return None,
            (true, false) => Slot::GasReport,
            (false, true) => Slot::BrakeReport,
            _ => return None,
        }
    } else if has(&["odometru"]) {
        Slot::Odometer
    } else if has(&["motor"]) {
        Slot::Engine
    } else if has(&["fran"]) {
        Slot::BrakeArea
    } else if has(&["ansamblu", "ecuson", "vehicul"]) {
        Slot::Vehicle
    } else {
        return None;
    })
}

fn extra(rest: &str) -> String {
    rest.replace("fotografie obligatorie", "").chars().filter(|c| c.is_alphanumeric()).collect()
}

/// SIRAR writes GPL, GNC, GNL; the gas analyzer "gpl" and "cng".
pub fn alternative(fuel: &str) -> bool {
    ["gpl", "gnc", "gnl", "lpg", "cng", "lng"].iter().any(|f| fuel.contains(f))
}

pub fn diagnosis_pages(folder: &CarFolder) -> Vec<PathBuf> {
    diagnosis::newest(&images(&folder.path))
}

pub fn file_for(folder: &CarFolder, slot: Slot) -> Option<PathBuf> {
    let report = |fits: &dyn Fn(&Report) -> bool| folder.report(fits).map(|(file, _)| file.clone());
    // The tablet's own file name, or else the only one like it. "stand frane" and "stand-frane"
    // are as good as "stand_frane".
    let letters = |text: &str| normalize(text).replace([' ', '_', '-'], "");
    let photo = |own: &str, part: &str| {
        let photos = images(&folder.path);
        let stem = |p: &PathBuf| letters(&p.file_stem().unwrap_or_default().to_string_lossy());
        let exact = photos.iter().find(|p| stem(p) == letters(own)).cloned();
        let mut alike = photos.into_iter().filter(|p| stem(p).contains(part));
        exact.or_else(|| alike.next().filter(|_| alike.next().is_none()))
    };
    match slot {
        Slot::Vehicle => photo("ansamblu_vehicul", "ansamblu"),
        Slot::BrakeArea => photo("stand_frane", "standfran"),
        Slot::Engine => photo("compartiment_motor", "motor"),
        Slot::Odometer => photo("odometru", "odometru"),
        Slot::BrakeReport => report(&|r| r.kind == Kind::Brakes),
        Slot::GasReport => {
            report(&|r| r.kind == Kind::Gas && !alternative(&r.fuel)).or_else(|| report(&|r| r.kind == Kind::Smoke))
        }
        Slot::AltFuelReport => report(&|r| r.kind == Kind::Gas && alternative(&r.fuel)),
        Slot::Diagnosis => diagnosis_pages(folder).into_iter().next(),
        Slot::Extra(number) => diagnosis_pages(folder).into_iter().nth(number),
    }
}

/// Renames every file in the folder to "CODE (1).jpg", "CODE (2).png"... Returns how many.
/// Folders inside it, and the files Windows hides in it, stay as they are.
pub fn rename_all(folder: &Path, code: &str) -> Result<usize, String> {
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Codul tranzacției nu este valid.".into());
    }
    let entries = fs::read_dir(folder).map_err(|e| format!("Nu pot deschide dosarul cu poze: {e}"))?;
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.retain(|p| {
        let name = name(p).to_lowercase();
        !name.starts_with(['.', '~']) && name != "thumbs.db" && name != "desktop.ini"
    });
    files.sort();
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_uppercase();
    // A number is never used twice, whatever the extension.
    let mut used: HashSet<String> = files.iter().map(|p| stem(p)).collect();
    let prefix = format!("{} (", code.to_uppercase());
    let (mut count, mut number, mut failed) = (0, 0, Vec::new());
    for file in files.iter().filter(|p| !stem(p).starts_with(&prefix)) {
        let new = loop {
            number += 1;
            let new = format!("{code} ({number})");
            if used.insert(new.to_uppercase()) {
                break new;
            }
        };
        let extension = extension(file);
        let dot = if extension.is_empty() { "" } else { "." };
        match rename(file, &folder.join(format!("{new}{dot}{extension}"))) {
            Ok(()) => count += 1,
            Err(_) => failed.push(name(file)),
        }
    }
    if failed.is_empty() {
        return Ok(count);
    }
    Err(format!(
        "{count} fișiere redenumite cu {code}, dar nu și: {}. Închideți-le și faceți dublu clic pe cod.",
        failed.join(", ")
    ))
}

/// A picture may be in use for a moment, for example while its text is being read.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..4 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    fs::rename(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::tests::{brakes, gas};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()
    }
    fn tree(paths: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for path in paths {
            fs::create_dir_all(root.path().join(path)).unwrap();
        }
        root
    }

    #[test]
    fn finds_the_day_in_common_layouts() {
        for path in ["2026/12/18", "2026/Decembrie/18", "2026/12 Decembrie/18.12.2026", "12/18", "18", "2026-12-18", "decembrie 2026/18 decembrie"] {
            // 12/12 and 11/18 are there to be confused with.
            let root = tree(&[path, "2025/12/18", "2026/11/18", "noiembrie 2026/18"]);
            assert_eq!(day_folder(root.path(), date()), Some(root.path().join(path)), "{path}");
        }
        assert_eq!(day_folder(tree(&["2026/12/17", "2025/12/18", "18 noiembrie"]).path(), date()), None);
    }

    fn scan(root: &Path) -> Vec<CarFolder> {
        // The file holds "brakes|gas plate km", standing in for the picture.
        Library::default().scan(root, &|file| {
            let text = fs::read_to_string(file).ok()?;
            let p: Vec<&str> = text.split(' ').collect();
            Some(if p[0] == "gas" { gas(p[1], p[2]) } else { brakes(p[1], p[2], "Admis") })
        })
    }
    fn put(root: &Path, file: &str, text: &str) {
        fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        fs::write(root.join(file), text).unwrap();
    }

    #[test]
    fn matches_the_car_by_mileage_only_when_certain() {
        let root = tree(&[]);
        put(root.path(), "B01ABC/raport_1_1.png", "brakes B01ABC 56104");
        put(root.path(), "B01ABC/raport_1_2.png", "gas B01A8C 56104");
        put(root.path(), "B02ABC/raport_1_1.png", "brakes B02ABC 99000");
        let folders = scan(root.path());
        assert_eq!(find(&folders, 56104, None).unwrap().plate.as_deref(), Some("B01ABC"));
        assert_eq!(find(&folders, 11111, None), Err(0));

        put(root.path(), "B03ABC/raport_1_1.png", "brakes B03ABC 56104");
        assert_eq!(find(&scan(root.path()), 56104, None), Err(2));
        // Another car's report in the folder: not trusted.
        put(root.path(), "B02ABC/raport_1_2.png", "gas IF99XYZ 99000");
        assert_eq!(find(&scan(root.path()), 99000, None), Err(0));
    }

    #[test]
    fn fuels_as_the_analyzer_prints_them() {
        assert_eq!(["benzina", "gpl", "cng", "GNC".to_lowercase().as_str()].map(alternative), [false, true, true, true]);
    }

    #[test]
    fn slots_and_their_files() {
        let root = tree(&[]);
        for photo in ["ansamblu_vehicul.jpg", "stand_frane.jpg", "compartiment_motor.jpg", "odometru.jpg", "odometru 2.jpg"] {
            put(root.path(), &format!("B01ABC/{photo}"), "");
        }
        put(root.path(), "B01ABC/raport_1_1.png", "brakes B01ABC 1");
        put(root.path(), "B01ABC/raport_1_2.png", "gas B01ABC 1");
        let folder = scan(root.path()).remove(0);
        for (text, file) in [
            ("captura foto la finalul itp cu ansamblu vehicul cu ecusonul vizibil", "ansamblu_vehicul.jpg"),
            ("captura foto zona stand franare", "stand_frane.jpg"),
            ("captura foto compartiment motor", "compartiment_motor.jpg"),
            ("captura foto odometru", "odometru.jpg"),
            ("captura foto listing franare", "raport_1_1.png"),
            ("captura foto listing poluare", "raport_1_2.png"),
        ] {
            assert_eq!(name(&file_for(&folder, slot(text).unwrap()).unwrap()), file, "{text}");
        }
        assert_eq!(file_for(&folder, slot("listing poluare gpl/gnc/gnl").unwrap()), None);
        assert_eq!(file_for(&folder, slot("listing obd").unwrap()), None);
        for page in ["1", "2", "3"] {
            put(root.path(), &format!("B01ABC/2026-12-18_18-10-17_{page}.png"), "");
        }
        for (text, file) in [
            ("captura foto listing obd", "2026-12-18_18-10-17_1.png"),
            ("captura foto listing suplimentar 1", "2026-12-18_18-10-17_2.png"),
            ("listing suplimentar 2 fotografie optionala", "2026-12-18_18-10-17_3.png"),
        ] {
            assert_eq!(name(&file_for(&folder, slot(text).unwrap()).unwrap()), file, "{text}");
        }
        assert_eq!(file_for(&folder, slot("listing suplimentar 3").unwrap()), None);
        // A photo of the vehicle, not a listing.
        assert_eq!(slot("captura foto suplimentara 1"), None);
        assert_eq!(slot("altceva"), None);
        assert_eq!(slot("captura foto listing poluare altele"), None);
        assert_eq!(slot("captura foto listing poluare fotografie obligatorie"), Some(Slot::GasReport));
    }

    #[test]
    fn finds_the_photos_however_the_words_are_joined() {
        for (slot, names) in [
            (Slot::BrakeArea, ["stand_frane.jpg", "stand frane.jpg", "Stand-Frane.JPG", "stand_franare_1.jpeg"]),
            (Slot::Engine, ["compartiment_motor.jpg", "Compartiment Motor.jpg", "motor.jpg", "compartiment-motor.png"]),
        ] {
            for file in names {
                let root = tree(&[]);
                put(root.path(), file, "");
                let folder = CarFolder { path: root.path().into(), plate: None, reports: Vec::new() };
                assert_eq!(file_for(&folder, slot).map(|p| name(&p)), Some(file.to_string()));
            }
        }
    }

    #[test]
    fn renames_every_file_once_and_loses_nothing() {
        let root = tree(&["altele"]);
        let files = ["ansamblu_vehicul.jpg", "b.JPG", "itp_salvat.png", "note.txt", "fara_extensie", "CODE12345 (2).jpg"];
        for file in files.iter().chain(&["Thumbs.db", "altele/x.jpg"]) {
            put(root.path(), file, file);
        }
        assert_eq!(rename_all(root.path(), "CODE12345"), Ok(5));
        assert_eq!(rename_all(root.path(), "CODE12345"), Ok(0));
        let mut kept = Vec::new();
        for entry in fs::read_dir(root.path()).unwrap().flatten().filter(|e| e.path().is_file()) {
            if entry.file_name() != "Thumbs.db" {
                assert!(name(&entry.path()).starts_with("CODE12345 ("));
                kept.push(fs::read_to_string(entry.path()).unwrap());
            }
        }
        kept.sort();
        let mut files = files.map(String::from);
        files.sort();
        assert_eq!(kept, files);
        assert_eq!(fs::read_to_string(root.path().join("CODE12345 (2).jpg")).unwrap(), "CODE12345 (2).jpg");
        assert!(root.path().join("Thumbs.db").exists() && root.path().join("altele/x.jpg").exists());
        assert!(rename_all(root.path(), "../x").is_err());
    }
}
