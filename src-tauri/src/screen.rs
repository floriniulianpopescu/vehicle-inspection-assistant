//! Works out which SIRAR screen is in front from its accessibility tree.
//! Plain data in, plain data out, so it can be tested without Windows.
//!
//! The login and search labels were seen in structure reports from SIRAR (Q-022). The
//! others come from screenshots in docs/workflow-map/flows/F01-happy-path.md.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Kind {
    Text,
    Edit,
    Other,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub depth: usize,
    pub kind: Kind,
    /// UI Automation control type id, for the structure report.
    pub control_type: i32,
    pub name: String,
    pub automation_id: String,
    pub password: bool,
    pub enabled: bool,
    pub focused: bool,
    /// Only filled for text and choice boxes that are not passwords, and never on login screens.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// Login or certificate choice. Field values must not be read here.
    Login,
    /// "Operațiuni SITP", where an operation is chosen.
    Menu,
    Search,
    /// The "Timp rămas" dialog, with the seconds left.
    Timer { seconds_left: i64 },
    IdentificationSaved,
    ItpSaved,
    Unknown,
}

impl Screen {
    pub fn id(&self) -> &'static str {
        match self {
            Screen::Login => "login",
            Screen::Menu => "menu",
            Screen::Search => "search",
            Screen::Timer { .. } => "timer",
            Screen::IdentificationSaved => "identification-saved",
            Screen::ItpSaved => "itp-saved",
            Screen::Unknown => "unknown",
        }
    }
}

/// Lower case, no Romanian diacritics (both comma and cedilla forms), single spaces.
pub fn normalize(text: &str) -> String {
    let mapped: String = text
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ă' | 'â' => 'a',
            'î' => 'i',
            'ș' | 'ş' => 's',
            'ț' | 'ţ' => 't',
            c => c,
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The last 6 characters, by which the inspectors know the car.
pub fn vin_end(vin: &str) -> &str {
    vin.char_indices().rev().nth(5).map_or(vin, |(start, _)| &vin[start..])
}

pub fn recognize(nodes: &[Node]) -> Screen {
    let names: Vec<String> = nodes.iter().map(|n| normalize(&n.name)).collect();
    let has = |label: &str| names.iter().any(|n| n.contains(label));

    // First, because it decides whether field values may be read at all.
    if nodes.iter().any(|n| n.password)
        || has("parola sitp")
        || has("autentificare inspector")
        || has("selectare certificat")
    {
        return Screen::Login;
    }
    if let Some(seconds_left) = time_left(&names) {
        return Screen::Timer { seconds_left };
    }
    if has("itp salvat") {
        return Screen::ItpSaved;
    }
    if has("identificare salvata") {
        return Screen::IdentificationSaved;
    }
    // The card after an ITP may offer its report too; that is not an Identificare.
    if has("tipareste raport itp") && has("cod tranzactie") {
        return Screen::ItpSaved;
    }
    let button = |label: &str| nodes.iter().zip(&names).any(|(n, name)| n.control_type == 50000 && name == label);
    if has("operatiuni sitp") && button("identificare") && button("itp") {
        return Screen::Menu;
    }
    if has("serie civ") && has("numar identificare") && has("cauta") {
        return Screen::Search;
    }
    Screen::Unknown
}

/// The two operations of a car. The ITP is possible only 20 minutes after the Identificare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Process {
    Identification,
    Itp,
}

/// Which operation a page belongs to. Every page of an operation has its name as title.
pub fn process(screen: &Screen, nodes: &[Node]) -> Option<Process> {
    let title = |text: &str| nodes.iter().any(|n| n.kind == Kind::Text && normalize(&n.name) == text);
    let (identification, itp) = match screen {
        Screen::Login | Screen::Menu => (false, false),
        Screen::Search | Screen::Unknown => (title("identificare"), title("itp")),
        Screen::Timer { .. } | Screen::ItpSaved => (false, true),
        Screen::IdentificationSaved => (true, false),
    };
    match (identification, itp) {
        (true, false) => Some(Process::Identification),
        (false, true) => Some(Process::Itp),
        _ => None,
    }
}

/// "Timp rămas: 09:53", either in one text or with the time in one of the next few.
fn time_left(names: &[String]) -> Option<i64> {
    const LABEL: &str = "timp ramas";
    let start = names.iter().position(|n| n.contains(LABEL))?;
    let end = names.len().min(start + 4);
    let joined = names[start..end].join(" ");
    let after = &joined[joined.find(LABEL)? + LABEL.len()..];
    after.split_whitespace().find_map(|word| {
        let (minutes, seconds) = word.trim_matches(|c: char| !c.is_ascii_digit()).split_once(':')?;
        if minutes.is_empty() || minutes.len() > 2 || seconds.len() != 2 {
            return None;
        }
        let (minutes, seconds): (i64, i64) = (minutes.parse().ok()?, seconds.parse().ok()?);
        (seconds < 60).then_some(minutes * 60 + seconds)
    })
}

/// Every text box with its label: its own name, or else the text just before it.
pub fn labelled_boxes(nodes: &[Node]) -> Vec<(usize, String)> {
    let mut boxes = Vec::new();
    let mut before = String::new();
    for (i, node) in nodes.iter().enumerate() {
        let name = normalize(&node.name);
        if node.kind == Kind::Edit {
            let before = std::mem::take(&mut before);
            boxes.push((i, if name.is_empty() { before } else { name }));
        } else if !name.is_empty() {
            before = name;
        }
    }
    boxes
}

/// What is typed in the "Serie CIV" box.
pub fn civ(nodes: &[Node]) -> Option<String> {
    let (index, _) = labelled_boxes(nodes).into_iter().find(|(_, label)| label.contains("serie civ"))?;
    Some(clean(&nodes[index].value)).filter(|civ| civ.len() >= 5)
}

/// The chassis number on screen: the "Număr identificare" box if it has one,
/// otherwise a VIN shown as text, but only if there is exactly one.
pub fn chassis_number(nodes: &[Node]) -> Option<String> {
    for (i, label) in labelled_boxes(nodes) {
        let value = clean(&nodes[i].value);
        if label.contains("numar identificare") && value.len() >= 5 {
            return Some(value);
        }
    }
    let mut vins: Vec<String> = nodes
        .iter()
        .flat_map(|n| n.name.split_whitespace())
        .map(clean)
        .filter(|word| is_vin(word))
        .collect();
    vins.sort();
    vins.dedup();
    if vins.len() == 1 { vins.pop() } else { None }
}

/// CIV and chassis numbers as they are compared: capitals and digits only.
pub fn clean(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase()
}

/// How SIRAR wants the Serie CIV typed: a letter, a line, then the digits.
pub fn civ_text(civ: &str) -> String {
    match civ.split_at_checked(1) {
        Some((letter, digits))
            if letter.chars().all(|c| c.is_ascii_alphabetic())
                && !digits.is_empty()
                && digits.chars().all(|c| c.is_ascii_digit()) =>
        {
            format!("{letter}-{digits}")
        }
        _ => civ.to_string(),
    }
}

pub fn is_vin(text: &str) -> bool {
    text.len() == 17
        && text.chars().all(|c| c.is_ascii_alphanumeric() && !matches!(c, 'I' | 'O' | 'Q'))
        && text.chars().filter(char::is_ascii_digit).count() >= 3
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn node(kind: Kind, name: &str, value: &str) -> Node {
        Node {
            depth: 0,
            kind,
            control_type: 0,
            name: name.into(),
            automation_id: String::new(),
            password: false,
            enabled: true,
            focused: false,
            value: value.into(),
        }
    }
    fn texts(names: &[&str]) -> Vec<Node> {
        names.iter().map(|n| node(Kind::Text, n, "")).collect()
    }

    #[test]
    fn diacritics_in_both_forms() {
        assert_eq!(normalize("  Tipăreşte  RAPORT\u{a0}ITP, Tranzacție "), "tipareste raport itp, tranzactie");
    }

    #[test]
    fn timer_in_one_text_or_split() {
        let one = texts(&["Durata realizării este de 20 minute.", "Timp rămas: 09:53", "Renunță"]);
        assert_eq!(recognize(&one), Screen::Timer { seconds_left: 593 });
        let split = texts(&["Timp rămas:", "", "7:28", "Continuă"]);
        assert_eq!(recognize(&split), Screen::Timer { seconds_left: 448 });
        assert_eq!(recognize(&texts(&["Timp rămas:", "00:00"])), Screen::Timer { seconds_left: 0 });
    }

    #[test]
    fn timer_needs_a_real_time() {
        assert_eq!(recognize(&texts(&["Timp rămas:", "--:--"])), Screen::Unknown);
        assert_eq!(recognize(&texts(&["Salvat la 18:11"])), Screen::Unknown);
    }

    #[test]
    fn login_wins_over_everything() {
        assert_eq!(recognize(&texts(&["Timp rămas: 09:53", "Autentificare inspector"])), Screen::Login);
        let mut password = node(Kind::Edit, "", "");
        password.password = true;
        assert_eq!(recognize(&[password]), Screen::Login);
    }

    #[test]
    fn saved_screens() {
        assert_eq!(recognize(&texts(&["ITP salvat", "Cod tranzacție"])), Screen::ItpSaved);
        assert_eq!(recognize(&texts(&["Identificare salvată", "Tipărește raport ITP"])), Screen::IdentificationSaved);
        // The card after an ITP, if its title is not readable: never an Identificare.
        assert_eq!(recognize(&texts(&["Cod tranzacție", "Tipărește raport ITP"])), Screen::ItpSaved);
        assert_eq!(recognize(&texts(&["Tipărește raport ITP"])), Screen::Unknown);
        // The save buttons must not look like a finished save.
        assert_eq!(
            recognize(&texts(&["Salvează rezultat ITP", "Salvează rezultat identificare"])),
            Screen::Unknown
        );
    }

    #[test]
    fn chassis_from_the_box_by_name_or_label() {
        let named = [node(Kind::Edit, "Serie CIV", "X123456"), node(Kind::Edit, "Număr identificare", "wvwzzz1jz3w000001")];
        assert_eq!(chassis_number(&named).unwrap(), "WVWZZZ1JZ3W000001");
        let labelled = [node(Kind::Text, "Număr identificare", ""), node(Kind::Edit, "", "UU1 00012")];
        assert_eq!(chassis_number(&labelled).unwrap(), "UU100012");
    }

    #[test]
    fn menu_and_the_operation_of_a_page() {
        let button = |name: &str| Node { control_type: 50000, ..node(Kind::Other, name, "") };
        let menu = [texts(&["Operațiuni SITP"]), vec![button("Identificare"), button("ITP")]].concat();
        assert_eq!(recognize(&menu), Screen::Menu);
        // The login is drawn over the menu.
        assert_eq!(recognize(&[menu.clone(), texts(&["Autentificare inspector"])].concat()), Screen::Login);
        let search = |title: &str| texts(&[title, "Serie CIV", "Număr identificare", "Caută"]);
        assert_eq!(recognize(&search("ITP")), Screen::Search);
        assert_eq!(process(&Screen::Search, &search("ITP")), Some(Process::Itp));
        assert_eq!(process(&Screen::Search, &search("Identificare")), Some(Process::Identification));
        assert_eq!(process(&Screen::Search, &search("x")), None);
        assert_eq!(process(&Screen::Menu, &menu), None);
        // Every ITP step has a "Tipărește raport ITP" button.
        let step = [texts(&["ITP", "Pasul 1/5"]), vec![button("Tipărește raport ITP"), button("Pasul următor")]].concat();
        assert_eq!(recognize(&step), Screen::Unknown);
        assert_eq!(process(&Screen::Unknown, &step), Some(Process::Itp));
    }

    #[test]
    fn civ_is_typed_with_a_line() {
        assert_eq!([civ_text("K123456"), civ_text("KA12345"), civ_text("123456"), civ_text("")], ["K-123456", "KA12345", "123456", ""]);
        assert_eq!(clean(&civ_text("K123456")), "K123456");
    }

    #[test]
    fn chassis_from_text_only_when_unambiguous() {
        assert_eq!(chassis_number(&texts(&["VIN: WVWZZZ1JZ3W000001"])).unwrap(), "WVWZZZ1JZ3W000001");
        assert_eq!(chassis_number(&texts(&["WVWZZZ1JZ3W000001", "WVWZZZ1JZ3W000002"])), None);
        assert_eq!(chassis_number(&texts(&["Autopropulsatelor"])), None);
    }
}
