//! Reads the equipment reports (brake tester, gas analyzer, opacimeter, vehicle diagnosis) from the
//! words a text recognizer found on the picture. Anything unclear stays empty.

use crate::screen::{is_vin, normalize};

#[derive(Debug, Clone)]
pub struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Brakes,
    Gas,
    /// Diesel: the opacimeter.
    Smoke,
    Diagnosis,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub kind: Kind,
    pub plate: Option<String>,
    pub km: Option<u32>,
    pub vin: Option<String>,
    /// "Rezultat": Admis or Respins.
    pub passed: Option<bool>,
    /// Service and parking brake: coefficient and the printed minimum.
    pub service: Option<(String, Option<f64>)>,
    pub parking: Option<(String, Option<f64>)>,
    /// The worst difference between the wheels of an axle, in %, for each brake.
    pub service_imbalance: Option<f64>,
    pub parking_imbalance: Option<f64>,
    pub fuel: String,
    /// At idle and at high idle.
    pub co: Option<[String; 2]>,
    pub lambda: Option<[String; 2]>,
    pub hc: Option<[String; 2]>,
    /// "K mediu" and the printed maximum.
    pub opacity: Option<(String, Option<f64>)>,
}

pub fn parse(words: &[Word]) -> Option<Report> {
    let all: String = words.iter().map(|w| squash(&w.text)).collect();
    let kind = if all.contains("standfrana") {
        Kind::Brakes
    } else if all.contains("analizorgaze") {
        Kind::Gas
    } else if all.contains("opacimetru") {
        Kind::Smoke
    } else if all.contains("raportdediagnostic") {
        Kind::Diagnosis
    } else {
        return None;
    };
    let first = |label: &str| rows(words, label).into_iter().next().map(|(_, row)| row).unwrap_or_default();
    let mut report = Report {
        kind,
        plate: None,
        km: None,
        vin: None,
        passed: None,
        service: None,
        parking: None,
        service_imbalance: None,
        parking_imbalance: None,
        fuel: String::new(),
        co: None,
        lambda: None,
        hc: None,
        opacity: None,
    };
    if kind == Kind::Diagnosis {
        report.vin = find_after(&all, "vin").map(|s| s.chars().take(17).collect::<String>().to_uppercase()).filter(|v| is_vin(v));
        report.km = find_after(&all, "odometru")
            .map(|s| s.chars().take_while(char::is_ascii_digit).collect::<String>())
            .and_then(|s| s.parse().ok());
        return Some(report);
    }
    report.plate = first("nrinmatriculare").first().map(|s| squash(s).to_uppercase()).filter(|p| is_plate(p));
    report.km = first("nrkilometri").first().and_then(|s| s.trim().parse().ok());
    report.passed = match first("rezultat").first().map(|s| squash(s)).as_deref() {
        Some("admis") => Some(true),
        Some("respins") => Some(false),
        _ => None,
    };
    if kind == Kind::Brakes {
        // The service brake is printed above the parking brake.
        if let [(service_end, service), (parking_end, parking)] = &rows(words, "coeficientdefranare")[..] {
            report.service = coefficient(service);
            report.parking = coefficient(parking);
            report.service_imbalance = imbalance(words, f64::MIN, *service_end);
            report.parking_imbalance = imbalance(words, *service_end, *parking_end);
        }
    } else if kind == Kind::Smoke {
        // With decimals, so the exponent of "m⁻¹" is never taken for the value.
        let decimal = |text: &String| number(text).filter(|n| n.contains('.'));
        report.opacity = first("kmediu").iter().find_map(decimal).map(|value| (value, printed_maximum(words)));
    } else {
        report.fuel = first("tipcombustibil").first().map(|s| squash(s)).unwrap_or_default();
        report.co = pair(&first("cocor"));
        report.lambda = pair(&first("lambda"));
        report.hc = pair(&first("hc"));
    }
    Some(report)
}

/// Romanian plates, with or without the county letters doubled: B123ABC, IF12XYZ.
pub fn is_plate(text: &str) -> bool {
    (5..=8).contains(&text.len())
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.chars().all(|c| c.is_ascii_alphanumeric())
        && text.chars().any(|c| c.is_ascii_digit())
}

fn squash(text: &str) -> String {
    normalize(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

fn find_after<'a>(all: &'a str, label: &str) -> Option<&'a str> {
    all.find(label).map(|i| &all[i + label.len()..])
}

fn number(text: &str) -> Option<String> {
    let text = text.trim().replace(',', ".");
    let plain = text.starts_with(|c: char| c.is_ascii_digit())
        && text.ends_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || c == '.');
    (plain && text.parse::<f64>().is_ok()).then_some(text)
}

fn coefficient(row: &[String]) -> Option<(String, Option<f64>)> {
    let value = row.iter().find_map(|t| number(t))?;
    let rest: String = row.iter().map(|t| squash(t)).collect();
    let minimum = find_after(&rest, "min")
        .and_then(|s| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok());
    Some((value, minimum))
}

/// The "max 0.70" in the head of the opacimeter's table, in one word or two.
fn printed_maximum(words: &[Word]) -> Option<f64> {
    let label = words.iter().find(|w| normalize(&w.text).starts_with("max"))?;
    let own = label.text.trim_start_matches(|c: char| !c.is_ascii_digit());
    number(own).or_else(|| number(&right_of(words, label)?.text))?.parse().ok()
}

/// Both columns or nothing: with one missing there is no telling which one it is.
fn pair(row: &[String]) -> Option<[String; 2]> {
    let mut numbers = row.iter().filter_map(|t| number(t));
    Some([numbers.next()?, numbers.next()?])
}

/// For every place the label appears, from top to bottom, its height on the page and the
/// words to the right of it.
fn rows(words: &[Word], label: &str) -> Vec<(f64, Vec<String>)> {
    let mut found = Vec::new();
    for start in words {
        let (mut word, mut text) = (start, squash(&start.text));
        while !text.is_empty() && text.len() < label.len() && label.starts_with(&text) {
            let Some(next) = right_of(words, word) else { break };
            text += &squash(&next.text);
            word = next;
        }
        let Some(glued) = text.strip_prefix(label) else { continue };
        let mut row = Vec::new();
        if !glued.is_empty() {
            row.push(glued.to_string());
        }
        while let Some(next) = right_of(words, word) {
            row.push(next.text.clone());
            word = next;
        }
        found.push((start.y, row));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// The worst axle between two heights of the page. Calculated from the forces, because a
/// lone digit in the last column is easily missed.
fn imbalance(words: &[Word], from: f64, to: f64) -> Option<f64> {
    let value = |w: &Word| number(&w.text).and_then(|n| n.parse::<f64>().ok());
    let mut worst: Option<f64> = None;
    for start in words.iter().filter(|w| w.y > from && w.y < to && value(w).is_some()) {
        if words.iter().any(|w| value(w).is_some() && right_of(words, w).is_some_and(|r| std::ptr::eq(r, start))) {
            continue;
        }
        let mut row = vec![value(start)?];
        let mut word = start;
        while let Some(next) = right_of(words, word)
            && let Some(number) = value(next)
        {
            row.push(number);
            word = next;
        }
        // [axle] weight, left, right, [imbalance]
        if row.len() >= 4 && row[0] < 10. {
            row.remove(0);
        }
        if let [_, left, right, ..] = row[..] {
            let (low, high) = (left.min(right), left.max(right));
            let difference = if high > 0. { (high - low) / high * 100. } else { 100. };
            worst = Some(worst.unwrap_or(0.).max(difference));
        }
    }
    worst
}

/// The next word on the same line. Going word by word follows a tilted page.
fn right_of<'a>(words: &'a [Word], from: &Word) -> Option<&'a Word> {
    let middle = |w: &Word| w.y + w.h / 2.0;
    words
        .iter()
        .filter(|w| w.x > from.x + from.w * 0.7 && (middle(w) - middle(from)).abs() < 0.5 * from.h.max(w.h))
        .min_by(|a, b| a.x.total_cmp(&b.x))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Positions are from real reports; the plate, km and VIN are made up.
    pub fn words(list: &[(f64, f64, f64, f64, &str)]) -> Vec<Word> {
        list.iter().map(|&(x, y, r, b, t)| Word { text: t.into(), x, y, w: r - x, h: b - y }).collect()
    }
    pub fn brakes(plate: &str, km: &str, result: &str) -> Vec<Word> {
        words(&[
            (397., 13., 560., 67., "Stand"),
            (570., 15., 660., 67., "frana"),
            (690., 16., 823., 67., "SFR1"),
            (53., 208., 70., 230., "1"),
            (110., 206., 146., 233., "751"),
            (210., 209., 252., 236., "273"),
            (312., 211., 355., 238., "236"),
            (418., 214., 450., 240., "14"),
            (108., 230., 148., 259., "770"),
            (211., 234., 252., 260., "226"),
            (313., 234., 352., 263., "198"),
            (107., 485., 147., 508., "770"),
            (209., 484., 251., 511., "264"),
            (309., 485., 355., 515., "245"),
            (53., 274., 150., 304., "Coeficient"),
            (155., 275., 175., 304., "de"),
            (180., 275., 235., 304., "franare"),
            (240., 276., 272., 304., "(%):"),
            (298., 282., 344., 304., "62.5"),
            (388., 279., 430., 310., "(Min."),
            (435., 280., 486., 310., "50%)"),
            (53., 520., 272., 550., "Coeficientdefranare(%):"),
            (297., 531., 340., 553., "34.1"),
            (368., 530., 462., 556., "(Min.16%)"),
            (754., 458., 790., 484., "Nr."),
            (795., 459., 905., 484., "inmatriculare"),
            (920., 463., 1007., 484., plate),
            (791., 502., 905., 529., "Nr.kilometri"),
            (919., 506., 976., 528., km),
            (53., 604., 143., 632., "Rezultat"),
            (160., 604., 240., 632., result),
        ])
    }
    pub fn gas(plate: &str, km: &str) -> Vec<Word> {
        words(&[
            (351., 10., 850., 71., "Analizor gaze - AG001"),
            (59., 132., 100., 165., "Tip"),
            (105., 132., 227., 165., "combustibil"),
            (381., 135., 484., 172., "benzina"),
            (55., 262., 90., 297., "CO"),
            (95., 262., 168., 297., "C.O.R."),
            (228., 262., 291., 299., "%vol"),
            (381., 266., 442., 300., "0.02"),
            (573., 270., 633., 303., "0.01"),
            (776., 275., 864., 309., "Inspector"),
            (912., 279., 1011., 307., "Inspector1"),
            (54., 328., 154., 361., "LAMBDA"),
            (381., 332., 449., 365., "1.089"),
            (572., 335., 649., 367., "1.014"),
            (55., 393., 92., 428., "Hc"),
            (229., 398., 322., 429., "ppmvol"),
            (573., 403., 594., 432., "0"),
            (55., 591., 93., 624., "CO"),
            (380., 590., 431., 626., "0.03"),
            (569., 594., 625., 627., "0.04"),
            (743., 470., 898., 497., "Nr.inmatriculare"),
            (908., 475., 998., 496., plate),
            (762., 533., 877., 563., "Nr.kilometri"),
            (911., 537., 970., 562., km),
            (55., 741., 150., 772., "Rezultat"),
            (380., 745., 447., 774., "Admis"),
        ])
    }

    pub fn smoke(plate: &str, km: &str, value: &str) -> Vec<Word> {
        words(&[
            (420., 18., 828., 62., "Opacimetru - OP001"),
            (64., 118., 136., 146., "Proba"),
            (206., 121., 224., 146., "K"),
            (180., 157., 211., 175., "max"),
            (214., 157., 246., 175., "0.70"),
            (93., 250., 104., 273., "1"),
            (190., 252., 237., 276., "0.31"),
            (326., 254., 367., 278., "779"),
            (63., 317., 76., 338., "K"),
            (80., 317., 132., 338., "mediu"),
            (137., 317., 184., 338., "(m-1)"),
            (325., 319., 379., 343., value),
            (742., 520., 888., 543., "Nr. inmatriculare"),
            (911., 521., 996., 543., plate),
            (741., 583., 849., 606., "Nr. kilometri"),
            (911., 584., 970., 606., km),
            (63., 469., 151., 494., "Rezultat"),
            (170., 470., 246., 495., "Admis"),
        ])
    }

    #[test]
    fn opacimeter_report() {
        let r = parse(&smoke("B123ABC", "56104", "0.35")).unwrap();
        assert_eq!((r.kind, r.plate.as_deref(), r.km, r.passed), (Kind::Smoke, Some("B123ABC"), Some(56104), Some(true)));
        assert_eq!(r.opacity, Some(("0.35".into(), Some(0.7))));
        assert_eq!(parse(&smoke("B123ABC", "56104", "O.35")).unwrap().opacity, None);
    }

    #[test]
    fn brake_report() {
        let r = parse(&brakes("B123ABC", "56104", "Admis")).unwrap();
        assert_eq!((r.kind, r.plate.as_deref(), r.km, r.passed), (Kind::Brakes, Some("B123ABC"), Some(56104), Some(true)));
        assert_eq!(r.service, Some(("62.5".into(), Some(50.0))));
        assert_eq!(r.parking, Some(("34.1".into(), Some(16.0))));
        assert_eq!(r.service_imbalance.map(f64::round), Some(14.));
        assert_eq!(r.parking_imbalance.map(f64::round), Some(7.));
        assert_eq!(parse(&brakes("B123ABC", "56104", "Respins")).unwrap().passed, Some(false));
        // An unreadable result is not a pass.
        assert_eq!(parse(&brakes("B123ABC", "56104", "Adm1s")).unwrap().passed, None);
    }

    #[test]
    fn gas_report_takes_the_corrected_co_and_skips_half_rows() {
        let r = parse(&gas("B123ABC", "56104")).unwrap();
        assert_eq!((r.kind, r.fuel.as_str(), r.km), (Kind::Gas, "benzina", Some(56104)));
        assert_eq!(r.co, Some(["0.02".into(), "0.01".into()]));
        assert_eq!(r.lambda, Some(["1.089".into(), "1.014".into()]));
        assert_eq!(r.hc, None);
    }

    #[test]
    fn diagnosis_report() {
        let r = parse(&words(&[
            (217., 96., 475., 130., "Raport de diagnostic al vehicolului"),
            (17., 436., 197., 460., "VIN:WVWZZZ1JZ3W000001"),
            (15., 456., 152., 479., "Odometru:56104km"),
        ]))
        .unwrap();
        assert_eq!((r.kind, r.vin.as_deref(), r.km), (Kind::Diagnosis, Some("WVWZZZ1JZ3W000001"), Some(56104)));
        assert_eq!(parse(&words(&[(0., 0., 9., 9., "B123ABC")])), None);
    }
}
