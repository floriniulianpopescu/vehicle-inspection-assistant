//! Decides the next step of a SIRAR login from what is on screen. Plain data in and
//! out; `sirar.rs` carries the steps out.
//!
//! The order is: the 4-field form, the inspector's certificate, the station's certificate.
//! Every step happens at most once per key press, so a wrong password is never retried.

use crate::screen::{Kind, Node, labelled_boxes, normalize};

const BUTTON: i32 = 50000;
/// Control types that are a whole row of a list: list item, radio button, tree item, data item.
const ROWS: [i32; 4] = [50007, 50013, 50024, 50029];

/// The buttons pressed during a login, without diacritics.
pub const SUBMIT: &str = "autentificare";
pub const CONFIRM: &str = "selecteaza";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    pub username: usize,
    pub password: usize,
    pub station_code: usize,
    pub station_password: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certificate {
    User,
    Station,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Fill(Form),
    Submit { form: Form, button: usize },
    /// Press the "Selectează" of the certificate's own row.
    Confirm { which: Certificate, button: usize },
    /// Nothing to do yet. The text is shown if it stays that way.
    Wait(String),
    /// The inspector has to take over.
    Stop(String),
}

/// What has been done since the key was pressed.
#[derive(Debug, Default)]
pub struct Progress {
    pub filled: bool,
    pub submitted: bool,
    pub user_confirmed: bool,
}

impl Progress {
    pub fn started(&self) -> bool {
        self.filled || self.user_confirmed
    }
}

/// `user` and `station` are the certificate names to look for; empty means the
/// inspector picks that one.
pub fn next(nodes: &[Node], progress: &Progress, user: &str, station: &str) -> Step {
    // The certificate list may be drawn over the login form, so it comes first.
    if let Some(title) = nodes.iter().position(|n| normalize(&n.name).contains("selectare certificat")) {
        return certificate(nodes, title, progress, user, station);
    }
    if let Some(form) = form(nodes) {
        if !progress.filled {
            return Step::Fill(form);
        }
        if progress.submitted {
            return Step::Wait("SIRAR nu a trecut mai departe. Verificați mesajul din SIRAR.".into());
        }
        return match only_button(nodes, SUBMIT) {
            Some(button) if nodes[button].enabled => Step::Submit { form, button },
            Some(_) => Step::Wait("Butonul „Autentificare” este inactiv.".into()),
            None => Step::Stop("Date completate. Nu găsesc butonul „Autentificare”; apăsați-l dvs.".into()),
        };
    }
    Step::Wait(if progress.user_confirmed {
        "Nu a apărut lista pentru certificatul stației.".into()
    } else if progress.submitted {
        "Nu a apărut lista de certificate.".into()
    } else {
        "Deschideți mai întâi autentificarea în SIRAR.".into()
    })
}

fn certificate(nodes: &[Node], title: usize, progress: &Progress, user: &str, station: &str) -> Step {
    let text = normalize(&nodes[title].name);
    let (which, wanted) = if text.contains("sitp") || text.contains("statie") {
        (Certificate::Station, station)
    } else if text.contains("utilizator") {
        (Certificate::User, user)
    } else {
        return Step::Stop("Nu recunosc lista de certificate. Alegeți dvs.".into());
    };
    if which == Certificate::User && progress.user_confirmed {
        return Step::Wait("SIRAR nu a trecut mai departe după alegerea certificatului.".into());
    }
    let wanted = normalize(wanted);
    if wanted.is_empty() {
        return Step::Stop("Alegeți certificatul din listă.".into());
    }
    match row_buttons(nodes, title + 1, &wanted)[..] {
        [] => Step::Wait(format!("Nu găsesc certificatul „{wanted}” în listă.")),
        [button] if nodes[button].enabled => Step::Confirm { which, button },
        [_] => Step::Wait("Butonul „Selectează” este inactiv.".into()),
        _ => Step::Stop(format!("Mai multe certificate conțin „{wanted}”. Alegeți dvs.")),
    }
}

/// The "Selectează" buttons of the rows with this text. A cell that is exactly the text
/// wins over cells that only contain it.
fn row_buttons(nodes: &[Node], from: usize, wanted: &str) -> Vec<usize> {
    let find = |matches: &dyn Fn(&str) -> bool| {
        let mut found: Vec<usize> = (from..nodes.len())
            .filter(|i| nodes[*i].kind != Kind::Edit && matches(&normalize(&nodes[*i].name)))
            .filter_map(|i| row_button(nodes, from, i))
            .collect();
        found.sort();
        found.dedup();
        found
    };
    let exact = find(&|name| name == wanted);
    if exact.is_empty() { find(&|name| name.contains(wanted)) } else { exact }
}

/// The only "Selectează" in the row around a node. The cells have the same control type
/// as the row, so this looks for the nearest one that holds a button.
fn row_button(nodes: &[Node], from: usize, inside: usize) -> Option<usize> {
    let mut depth = nodes[inside].depth + 1;
    for i in (from..=inside).rev() {
        if nodes[i].depth >= depth {
            continue;
        }
        depth = nodes[i].depth;
        if !ROWS.contains(&nodes[i].control_type) {
            continue;
        }
        let end = (i + 1..nodes.len()).find(|j| nodes[*j].depth <= depth).unwrap_or(nodes.len());
        let mut buttons =
            (i..end).filter(|j| nodes[*j].control_type == BUTTON && normalize(&nodes[*j].name) == CONFIRM);
        if let Some(button) = buttons.next() {
            return buttons.next().is_none().then_some(button);
        }
    }
    None
}

pub fn only_button(nodes: &[Node], name: &str) -> Option<usize> {
    let mut found =
        nodes.iter().enumerate().filter(|(_, n)| n.control_type == BUTTON && normalize(&n.name) == name);
    let first = found.next()?.0;
    found.next().is_none().then_some(first)
}

/// The 4 boxes, by label, or by position if SIRAR does not expose the labels.
/// A password is never put in a box that is not a password box.
fn form(nodes: &[Node]) -> Option<Form> {
    let boxes = labelled_boxes(nodes);
    let find = |password: bool, matches: &dyn Fn(&str) -> bool| {
        let mut found = boxes.iter().filter(|(i, label)| nodes[*i].password == password && matches(label));
        let first = found.next()?.0;
        found.next().is_none().then_some(first)
    };
    let labelled = || {
        Some(Form {
            username: find(false, &|l| l.contains("utilizator"))?,
            password: find(true, &|l| l.contains("parola") && !l.contains("sitp"))?,
            station_code: find(false, &|l| l.contains("cod sitp"))?,
            station_password: find(true, &|l| l.contains("parola sitp"))?,
        })
    };
    labelled().or_else(|| match boxes[..] {
        [(a, _), (b, _), (c, _), (d, _)]
            if [a, b, c, d].map(|i| nodes[i].password) == [false, true, false, true]
                && boxes.iter().all(|(_, label)| label.is_empty()) =>
        {
            Some(Form { username: a, password: b, station_code: c, station_password: d })
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::node;

    fn at(depth: usize, control_type: i32, name: &str) -> Node {
        Node { depth, control_type, ..node(Kind::Other, name, "") }
    }
    fn field(name: &str, password: bool) -> Node {
        Node { password, ..node(Kind::Edit, name, "") }
    }
    fn login_page() -> Vec<Node> {
        vec![
            at(0, 50020, "Autentificare"),
            field("Nume utilizator", false),
            field("Parolă", true),
            field("Cod SITP", false),
            field("Parolă SITP", true),
            at(0, BUTTON, "Autentificare"),
        ]
    }
    const FORM: Form = Form { username: 1, password: 2, station_code: 3, station_password: 4 };

    /// As SIRAR shows it (structure report of 2026-12-18), with made-up names.
    fn list(title: &str, names: &[&str]) -> Vec<Node> {
        const TABLE: i32 = 50036;
        const CELL: i32 = 50029;
        // The login form stays underneath.
        let mut nodes = login_page();
        nodes.extend([at(0, 50032, title), at(1, 50020, title), at(1, TABLE, "")]);
        nodes.extend([at(2, CELL, ""), at(3, CELL, "Emitent"), at(4, BUTTON, "Emitent"), at(3, CELL, "")]);
        for name in names {
            nodes.extend([at(2, CELL, ""), at(3, CELL, "SIRAR CA"), at(3, CELL, name)]);
            nodes.extend([at(3, CELL, "Selectează"), at(4, BUTTON, "Selectează")]);
        }
        nodes.push(at(1, BUTTON, "Renunță"));
        nodes
    }
    /// The button in the nth row of `list`.
    fn button(row: usize) -> usize {
        6 + 3 + 4 + row * 5 + 4
    }
    const NAMES: [&str; 4] = ["IONESCU DAN", "POPESCU ION", "POPESCU IONELA", "STAȚIE TEST SRL"];
    fn go(nodes: &[Node], progress: &Progress) -> Step {
        next(nodes, progress, "Popescu Ion", "Stație Test")
    }

    #[test]
    fn fills_then_submits_once() {
        let mut p = Progress::default();
        assert_eq!(go(&login_page(), &p), Step::Fill(FORM));
        p.filled = true;
        assert_eq!(go(&login_page(), &p), Step::Submit { form: FORM, button: 5 });
        p.submitted = true;
        assert!(matches!(go(&login_page(), &p), Step::Wait(_)));
    }

    #[test]
    fn unlabelled_boxes_only_in_the_exact_pattern() {
        let boxes = |p: [bool; 4]| p.map(|password| field("", password)).to_vec();
        assert!(matches!(go(&boxes([false, true, false, true]), &Progress::default()), Step::Fill(_)));
        assert!(matches!(go(&boxes([false, false, true, true]), &Progress::default()), Step::Wait(_)));
    }

    #[test]
    fn password_never_goes_in_a_plain_box() {
        let mut page = login_page();
        page[2].password = false;
        assert!(matches!(go(&page, &Progress::default()), Step::Wait(_)));
    }

    #[test]
    fn presses_the_button_next_to_each_certificate() {
        let mut user = list("Selectare certificat utilizator", &NAMES);
        let mut p = Progress { filled: true, submitted: true, ..Default::default() };
        // "POPESCU IONELA" contains the name too, but is not exactly it.
        assert_eq!(go(&user, &p), Step::Confirm { which: Certificate::User, button: button(1) });
        user[button(1)].enabled = false;
        assert!(matches!(go(&user, &p), Step::Wait(_)));
        p.user_confirmed = true;
        assert!(matches!(go(&user, &p), Step::Wait(_)));
        let station = list("Selectare certificat SITP", &NAMES);
        assert_eq!(go(&station, &p), Step::Confirm { which: Certificate::Station, button: button(3) });
        // A list with a single certificate.
        let one = list("Selectare certificat SITP", &NAMES[3..]);
        assert_eq!(go(&one, &p), Step::Confirm { which: Certificate::Station, button: button(0) });
    }

    #[test]
    fn leaves_the_choice_to_the_inspector_when_unsure() {
        let user = list("Selectare certificat utilizator", &NAMES);
        let p = Progress::default();
        // Two rows match, or no name was configured.
        assert!(matches!(next(&user, &p, "Popescu", ""), Step::Stop(_)));
        assert!(matches!(next(&user, &p, "", ""), Step::Stop(_)));
        // Not in the list, or only outside its rows.
        assert!(matches!(next(&user, &p, "Georgescu", ""), Step::Wait(_)));
        assert!(matches!(next(&user, &p, "Emitent", ""), Step::Wait(_)));
        assert!(matches!(next(&list("Selectare certificat utilizator", &NAMES[..1]), &p, "Renunță", ""), Step::Wait(_)));
    }

    #[test]
    fn does_nothing_on_other_screens() {
        let page = [at(0, BUTTON, "Salvează rezultat ITP"), at(0, BUTTON, "Autentificare")];
        assert!(matches!(go(&page, &Progress::default()), Step::Wait(_)));
    }
}
