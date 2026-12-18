//! Decides the next step of a SIRAR login from what is on screen. Plain data in and
//! out; `sirar.rs` carries the steps out.
//!
//! The order is: the 4-field form, the inspector's certificate, the station's certificate.
//! Every step happens at most once per key press, so a wrong password is never retried.

use crate::screen::{Kind, Node, labelled_boxes, normalize};

const BUTTON: i32 = 50000;
/// Control types that are a whole row of a list: list item, radio button, tree item, data item.
const ROWS: [i32; 4] = [50007, 50013, 50024, 50029];

/// The only buttons the assistant may ever press in SIRAR, without diacritics.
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
    Pick { which: Certificate, row: usize, button_was_enabled: bool },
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
    /// The certificate clicked, and whether the click is known to have worked.
    pub picked: Option<(Certificate, Picked)>,
    pub user_confirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// SIRAR reports the row as selected.
    Confirmed,
    /// Not reported, but "Selectează" was disabled before the click.
    IfButtonEnabled,
    Unknown,
}

impl Progress {
    pub fn started(&self) -> bool {
        self.filled || self.picked.is_some()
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
    let list = &nodes[title + 1..];
    if let Some((picked, how)) = progress.picked
        && picked == which
    {
        let Some(button) = only_button(list, CONFIRM).map(|i| i + title + 1) else {
            return Step::Stop("Nu găsesc un singur buton „Selectează”. Apăsați-l dvs.".into());
        };
        return match (how, nodes[button].enabled) {
            (Picked::Unknown, _) => {
                Step::Stop("Verificați certificatul ales, apoi apăsați „Selectează”.".into())
            }
            (_, true) => Step::Confirm { which, button },
            (_, false) => Step::Wait("Butonul „Selectează” este inactiv.".into()),
        };
    }
    let rows = matching_rows(nodes, title + 1, &wanted);
    match rows[..] {
        [] => Step::Wait(format!("Nu găsesc certificatul „{wanted}” în listă.")),
        [row] => Step::Pick {
            which,
            row,
            button_was_enabled: only_button(list, CONFIRM).is_none_or(|i| list[i].enabled),
        },
        _ => Step::Stop(format!("Mai multe certificate conțin „{wanted}”. Alegeți dvs.")),
    }
}

/// Rows holding the text; a row counts once even if several of its cells match.
fn matching_rows(nodes: &[Node], from: usize, wanted: &str) -> Vec<usize> {
    let mut rows = Vec::new();
    for (i, node) in nodes.iter().enumerate().skip(from) {
        if node.kind == Kind::Edit || !normalize(&node.name).contains(wanted) {
            continue;
        }
        // Walk up through the parents, to the nearest whole row.
        let (mut depth, mut row) = (node.depth, None);
        for j in (from..=i).rev() {
            if j == i || nodes[j].depth < depth {
                depth = nodes[j].depth;
                if ROWS.contains(&nodes[j].control_type) {
                    row = Some(j);
                    break;
                }
                // No row element: a box around a match that was already counted.
                if j != i && rows.contains(&j) {
                    row = Some(j);
                    break;
                }
            }
        }
        rows.push(row.unwrap_or(i));
    }
    rows.sort();
    rows.dedup();
    rows
}

fn only_button(nodes: &[Node], name: &str) -> Option<usize> {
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

    fn list(title: &str, enabled: bool) -> Vec<Node> {
        let mut nodes = vec![
            at(0, 50020, title),
            at(0, 50008, ""),
            at(1, 50007, ""),
            at(2, 50020, "POPESCU ION"),
            at(2, 50020, "Emis pentru POPESCU ION"),
            at(1, 50007, ""),
            at(2, 50020, "STATIE TEST SRL"),
            at(0, BUTTON, "Renunță"),
            at(0, BUTTON, "Selectează"),
        ];
        nodes[8].enabled = enabled;
        nodes
    }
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
    fn picks_each_certificate_by_name() {
        let user = list("Selectare certificat utilizator", false);
        let mut p = Progress { filled: true, submitted: true, ..Default::default() };
        assert_eq!(go(&user, &p), Step::Pick { which: Certificate::User, row: 2, button_was_enabled: false });
        p.picked = Some((Certificate::User, Picked::IfButtonEnabled));
        assert!(matches!(go(&user, &p), Step::Wait(_)));
        let user = list("Selectare certificat utilizator", true);
        assert_eq!(go(&user, &p), Step::Confirm { which: Certificate::User, button: 8 });
        p.user_confirmed = true;
        assert!(matches!(go(&user, &p), Step::Wait(_)));
        let station = list("Selectare certificat SITP", true);
        assert_eq!(go(&station, &p), Step::Pick { which: Certificate::Station, row: 5, button_was_enabled: true });
    }

    #[test]
    fn leaves_the_choice_to_the_inspector_when_unsure() {
        let user = list("Selectare certificat utilizator", true);
        let p = Progress { picked: Some((Certificate::User, Picked::Unknown)), ..Default::default() };
        assert!(matches!(go(&user, &p), Step::Stop(_)));
        // Two rows match, or no name was configured.
        assert!(matches!(next(&user, &Progress::default(), "t", ""), Step::Stop(_)));
        assert!(matches!(next(&user, &Progress::default(), "", ""), Step::Stop(_)));
        assert!(matches!(next(&user, &Progress::default(), "Ionescu", ""), Step::Wait(_)));
    }

    #[test]
    fn does_nothing_on_other_screens() {
        let page = [at(0, BUTTON, "Salvează rezultat ITP"), at(0, BUTTON, "Autentificare")];
        assert!(matches!(go(&page, &Progress::default()), Step::Wait(_)));
    }
}
