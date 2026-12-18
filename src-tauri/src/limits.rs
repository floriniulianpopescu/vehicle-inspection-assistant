//! The official limits for brakes and emissions: RNTR 1 (OMTCT 2133/2005, consolidated
//! with OMTI 1127/2023), annex 11 tables 1, 3 and 4 and annex 13. "DMa" is the first level
//! at which a car no longer passes.
//!
//! Which limit applies depends on the vehicle. Whatever is not known about it leaves
//! several possible limits; a value is good only if it meets all of them.

use chrono::NaiveDate;
use serde::Serialize;

use crate::screen::{Kind, Node, normalize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Good,
    /// Depends on something not known about the vehicle.
    Unsure,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub text: String,
    pub verdict: Verdict,
}

/// What SIRAR shows about the vehicle, as far as it was recognized.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// M1, N2, O4, L3E, T...
    pub category: Option<String>,
    pub registered: Option<NaiveDate>,
    /// The year of manufacture, which SIRAR shows instead of the registration date.
    pub built: Option<i32>,
    pub euro: Option<u8>,
}

/// Categories, the end of the first period, and the limits in each of the three periods.
type ServiceRow = (&'static [&'static str], Option<NaiveDate>, [&'static [f64]; 3]);

impl Facts {
    pub fn learn(&mut self, nodes: &[Node]) {
        for i in 0..nodes.len() {
            let label = normalize(&nodes[i].name);
            if label.contains("categori") {
                self.category = values(nodes, i).iter().find_map(|v| category(v)).or(self.category.take());
            } else if label.contains("prim") && label.contains("inmatricul") {
                self.registered = values(nodes, i).iter().find_map(|v| date(v)).or(self.registered);
            } else if label.starts_with("an fabricatie") {
                self.built = values(nodes, i).iter().find_map(|v| year(v)).or(self.built);
            } else if label.contains("polu") || label.contains("euro") {
                self.euro = values(nodes, i).iter().find_map(|v| euro(v)).or(self.euro);
            }
        }
    }

    /// The earliest and latest date the car may have been registered. One built in 2011 may
    /// have been registered in 2012.
    fn registered_between(&self) -> Option<(NaiveDate, NaiveDate)> {
        if let Some(date) = self.registered {
            return Some((date, date));
        }
        let built = self.built?;
        Some((NaiveDate::from_ymd_opt(built, 1, 1)?, NaiveDate::from_ymd_opt(built + 1, 12, 31)?))
    }

    /// Annex 11, table 1: minimum service brake coefficient. Empty if the category is
    /// not tested on rollers.
    fn service_minimums(&self) -> Vec<f64> {
        // Per category: the limits before a date, from it until 2012, and from 2012 on.
        let persons = NaiveDate::from_ymd_opt(1991, 10, 1);
        let goods = NaiveDate::from_ymd_opt(1989, 1, 1);
        let table: [ServiceRow; 6] = [
            // 50 with ABS, 48 without.
            (&["M1"], persons, [&[48.], &[48., 50.], &[58.]]),
            (&["M2", "M3"], persons, [&[48.], &[48., 50.], &[50.]]),
            (&["N1"], goods, [&[45.], &[45.], &[50.]]),
            (&["N2", "N3"], goods, [&[43.], &[45.], &[50.]]),
            (&["O1"], goods, [&[40.], &[43.], &[50.]]),
            // Semi-trailers and drawbar trailers differ from 2012 on.
            (&["O2", "O3", "O4"], goods, [&[40.], &[43.], &[45., 50.]]),
        ];
        let mut found = Vec::new();
        for (categories, first, limits) in table {
            if self.category.as_deref().is_some_and(|c| !categories.contains(&c)) {
                continue;
            }
            let last = NaiveDate::from_ymd_opt(2012, 1, 1);
            let period = |date| usize::from(Some(date) >= first) + usize::from(Some(date) >= last);
            let periods = self.registered_between().map_or(0..=2, |(from, to)| period(from)..=period(to));
            found.extend(limits[periods].iter().flat_map(|l| l.iter()));
        }
        let other = |name: &str| self.category.as_deref().is_none_or(|c| c == name);
        if other("L1E") {
            found.push(42.);
        }
        if other("L3E") {
            found.push(50.);
        }
        if other("T") {
            let limit = NaiveDate::from_ymd_opt(2018, 1, 1);
            let dates = self.registered_between();
            if dates.is_none_or(|(from, _)| Some(from) < limit) {
                found.push(20.);
            }
            if dates.is_none_or(|(_, to)| Some(to) >= limit) {
                found.extend([28., 40.]);
            }
        }
        found
    }

    /// Annex 13, 1.1.4 and 1.2.4: maximum corrected CO at idle and at high idle.
    /// Cars without a catalyst are tested at idle only, up to 3.5 or 4.5.
    fn co_maximums(&self, high: bool) -> Vec<f64> {
        let (recent, older) = if high { (0.2, 0.3) } else { (0.3, 0.5) };
        let light = self.category.as_deref().map(|c| ["M1", "N1", "M2", "N2"].contains(&c));
        match (self.euro, light) {
            (Some(3..), Some(true)) => vec![recent],
            (Some(1 | 2), _) | (Some(_), Some(false)) => vec![older],
            (Some(3..), None) => vec![recent, older],
            _ if high => vec![recent, older],
            _ => vec![recent, older, 3.5, 4.5],
        }
    }

    /// Annex 13, 2.4.1. The value on the manufacturer's plate comes before these.
    fn opacity_maximums(&self) -> Vec<f64> {
        match self.euro {
            Some(6..) => vec![0.7],
            Some(4 | 5) => vec![1.5],
            // Without and with a turbocharger.
            Some(_) => vec![2.5, 3.0],
            None => vec![0.7, 1.5, 2.5, 3.0],
        }
    }

    pub fn service(&self, value: f64) -> Check {
        let limits = self.service_minimums();
        if limits.is_empty() {
            let category = self.category.as_deref().unwrap_or_default();
            return Check {
                text: format!("Frână de serviciu {}%: nu am o limită pentru categoria {category}", show(value)),
                verdict: Verdict::Unsure,
            };
        }
        judge("Frână de serviciu", value, "%", false, limits, "după categorie, prima înmatriculare și ABS")
    }

    pub fn parking(&self, value: f64) -> Check {
        judge("Frână de staționare", value, "%", false, vec![16.], "")
    }

    /// Table 4, for the worst axle. Does not apply to category L.
    pub fn imbalance(&self, what: &str, value: f64) -> Option<Check> {
        let applies = !self.category.as_deref().is_some_and(|c| c.starts_with('L'));
        applies.then(|| judge(&format!("Dezechilibru {what}"), value.round(), "%", true, vec![30.], ""))
    }

    pub fn co(&self, value: f64, high: bool) -> Check {
        let name = if high { "CO accelerat" } else { "CO ralanti" };
        judge(name, value, "%", true, self.co_maximums(high), "după norma Euro și categorie")
    }

    pub fn opacity(&self, value: f64) -> Check {
        judge("Opacitate", value, " m⁻¹", true, self.opacity_maximums(), "după norma Euro și turbo")
    }
}

/// Annex 13, 1.2.6: at high idle, petrol only.
pub fn hc(value: f64) -> Check {
    judge("HC accelerat", value, " ppm", true, vec![100.], "")
}

/// Annex 13, 1.2.5: 1 ± 0.03, or what the manufacturer specifies.
pub fn lambda(value: f64) -> Check {
    let good = (0.97..=1.03).contains(&value);
    let otherwise = if good { "" } else { ", sau conform producătorului" };
    Check {
        text: format!("Lambda {} (între 0,97 și 1,03{otherwise})", show(value)),
        verdict: if good { Verdict::Good } else { Verdict::Unsure },
    }
}

fn judge(name: &str, value: f64, unit: &str, maximum: bool, mut limits: Vec<f64>, depends: &str) -> Check {
    limits.sort_by(f64::total_cmp);
    let (low, high) = (limits[0], limits[limits.len() - 1]);
    let meets = |limit: f64| if maximum { value <= limit } else { value >= limit };
    let (strict, lenient) = if maximum { (low, high) } else { (high, low) };
    let verdict = match (meets(strict), meets(lenient)) {
        (true, _) => Verdict::Good,
        (false, true) => Verdict::Unsure,
        (false, false) => Verdict::Bad,
    };
    let kind = if maximum { "maxim" } else { "minim" };
    let limit = match verdict {
        Verdict::Good => format!("{kind} {}{unit}", show(strict)),
        Verdict::Bad => format!("{kind} {}{unit}", show(lenient)),
        Verdict::Unsure => format!("{kind} între {} și {}{unit}, {depends}", show(low), show(high)),
    };
    Check { text: format!("{name} {}{unit} ({limit})", show(value)), verdict }
}

fn show(value: f64) -> String {
    value.to_string().replace('.', ",")
}

/// What may be the value of a label: the rest of its own text, its box, or the next texts.
fn values(nodes: &[Node], label: usize) -> Vec<String> {
    let own = normalize(&nodes[label].name);
    let mut found = vec![own.split_once(':').map(|(_, v)| v.trim().to_string()).unwrap_or(own)];
    found.push(normalize(&nodes[label].value));
    for node in nodes.iter().skip(label + 1).filter(|n| n.kind == Kind::Edit || !n.name.is_empty()).take(2) {
        found.push(normalize(if node.kind == Kind::Edit { &node.value } else { &node.name }));
        // Another label: its value belongs to it.
        if node.name.contains(':') {
            break;
        }
    }
    found
}

fn category(text: &str) -> Option<String> {
    let first = text.split(|c: char| !c.is_ascii_alphanumeric()).next()?.to_uppercase();
    let mut letters = first.chars();
    let (group, digit) = (letters.next()?, letters.next()?);
    if first.len() > 4 || !digit.is_ascii_digit() {
        return None;
    }
    match (group, digit) {
        ('M' | 'N', '1'..='3') | ('O', '1'..='4') => Some(first[..2].to_string()),
        ('L', '1'..='7') => Some(format!("L{digit}E")),
        ('T', _) => Some("T".into()),
        _ => None,
    }
}

fn date(text: &str) -> Option<NaiveDate> {
    let first = text.split_whitespace().next()?;
    ["%d.%m.%Y", "%d/%m/%Y", "%d-%m-%Y", "%Y-%m-%d"].iter().find_map(|f| NaiveDate::parse_from_str(first, f).ok())
}

fn year(text: &str) -> Option<i32> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|y| (1900..2100).contains(y))
}

fn euro(text: &str) -> Option<u8> {
    let after = text[text.find("euro")? + 4..].trim_start();
    let level: String = after.chars().take_while(|c| c.is_ascii_digit() || matches!(c, 'i' | 'v')).collect();
    match level.as_str() {
        "i" => Some(1),
        "ii" => Some(2),
        "iii" => Some(3),
        "iv" => Some(4),
        "v" => Some(5),
        "vi" => Some(6),
        digits => digits.parse().ok().filter(|n| (1..=7).contains(n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::node;

    fn facts(category: &str, registered: &str, euro: Option<u8>) -> Facts {
        Facts { category: Some(category.into()), registered: date(registered), built: None, euro }
    }

    #[test]
    fn service_brake_table() {
        for (category, registered, limits) in [
            ("M1", "30.09.1991", vec![48.]),
            ("M1", "01.10.1991", vec![48., 50.]),
            ("M1", "31.12.2011", vec![48., 50.]),
            ("M1", "01.01.2012", vec![58.]),
            ("M3", "01.01.2012", vec![50.]),
            ("N1", "31.12.2011", vec![45.]),
            ("N1", "01.01.2012", vec![50.]),
            ("N2", "31.12.1988", vec![43.]),
            ("N3", "01.01.1989", vec![45.]),
            ("O4", "01.01.2012", vec![45., 50.]),
            ("O1", "31.12.1988", vec![40.]),
            ("T", "01.01.2018", vec![28., 40.]),
            ("L3E", "01.01.2020", vec![50.]),
            ("L5E", "01.01.2020", vec![]),
        ] {
            assert_eq!(facts(category, registered, None).service_minimums(), limits, "{category} {registered}");
        }
    }

    #[test]
    fn the_printed_minimum_is_not_enough_for_newer_cars() {
        // The brake tester prints "Min. 50%" for every car.
        assert_eq!(facts("M1", "05.05.2015", None).service(55.).verdict, Verdict::Bad);
        assert_eq!(facts("M1", "05.05.2015", None).service(58.).verdict, Verdict::Good);
        assert_eq!(facts("M1", "05.05.2005", None).service(50.).verdict, Verdict::Good);
        assert_eq!(facts("M1", "05.05.2005", None).service(49.).verdict, Verdict::Unsure);
        // Nothing known: good only if it meets every limit.
        assert_eq!(Facts::default().service(62.5).verdict, Verdict::Good);
        assert_eq!(Facts::default().service(55.).verdict, Verdict::Unsure);
        assert_eq!(Facts::default().service(15.).verdict, Verdict::Bad);
        assert_eq!(facts("L5E", "01.01.2020", None).service(90.).verdict, Verdict::Unsure);
    }

    #[test]
    fn emissions() {
        let euro = |n| facts("M1", "01.01.2010", Some(n));
        assert_eq!(euro(5).co(0.3, false).verdict, Verdict::Good);
        assert_eq!(euro(5).co(0.21, true).verdict, Verdict::Bad);
        assert_eq!(euro(2).co(0.5, false).verdict, Verdict::Good);
        assert_eq!(euro(2).co(0.3, true).verdict, Verdict::Good);
        assert_eq!(Facts::default().co(0.4, false).verdict, Verdict::Unsure);
        assert_eq!(Facts::default().co(0.4, true).verdict, Verdict::Bad);
        assert_eq!([lambda(0.97), lambda(1.03), lambda(1.031)].map(|c| c.verdict), [Verdict::Good, Verdict::Good, Verdict::Unsure]);
        assert_eq!([hc(100.), hc(101.)].map(|c| c.verdict), [Verdict::Good, Verdict::Bad]);
        assert_eq!(euro(6).opacity(0.8).verdict, Verdict::Bad);
        assert_eq!(euro(4).opacity(1.5).verdict, Verdict::Good);
        assert_eq!(Facts::default().opacity(0.8).verdict, Verdict::Unsure);
        assert_eq!(Facts::default().imbalance("x", 30.4).unwrap().verdict, Verdict::Good);
        assert_eq!(Facts::default().imbalance("x", 31.).unwrap().verdict, Verdict::Bad);
    }

    #[test]
    fn the_year_of_manufacture_is_enough_away_from_the_limits() {
        let built = |year| Facts { category: Some("M1".into()), built: Some(year), ..Default::default() };
        assert_eq!(built(2019).service_minimums(), [58.]);
        assert_eq!(built(2012).service_minimums(), [58.]);
        assert_eq!(built(2011).service_minimums(), [48., 50., 58.]);
        assert_eq!(built(2010).service_minimums(), [48., 50.]);
        assert_eq!(built(1985).service_minimums(), [48.]);
        let mut f = Facts::default();
        // As in step 1 of an ITP.
        f.learn(&[
            node(Kind::Text, "Categorie europeană", ""),
            node(Kind::Edit, "Categorie europeană", "M1"),
            node(Kind::Text, "Categorie națională", ""),
            node(Kind::Edit, "Categorie națională", "AUTOTURISM"),
            node(Kind::Text, "An fabricație", ""),
            node(Kind::Edit, "An fabricație", "2019"),
        ]);
        assert_eq!(f, built(2019));
    }

    #[test]
    fn learns_about_the_vehicle() {
        let text = |t: &str| node(Kind::Other, t, "");
        let mut f = Facts::default();
        f.learn(&[
            text("Durata realizării unui ITP pentru această categorie este de 20 minute."),
            text("Categorie: M1G"),
            text("Data primei înmatriculări"),
            node(Kind::Edit, "", "05.03.2015"),
            text("Normă de poluare"),
            text("EURO 6"),
        ]);
        assert_eq!(f, facts("M1", "05.03.2015", Some(6)));
        // A page that shows none of it changes nothing.
        f.learn(&[text("Categorie"), text("Alegeți")]);
        assert_eq!(f, facts("M1", "05.03.2015", Some(6)));
        assert_eq!([euro("euro vi"), euro("euro5"), euro("nepoluant")], [Some(6), Some(5), None]);
    }
}
