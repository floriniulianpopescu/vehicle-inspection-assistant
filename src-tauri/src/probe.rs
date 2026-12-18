//! Structure report of a SIRAR screen, for finding out how its fields are exposed
//! (Q-022). Everything that is not a known interface word is masked: letters become
//! "x" and digits "9", so names, plates and chassis numbers do not end up in it.

use std::fmt::Write;

use crate::screen::{Node, Screen, normalize};

/// Words from SIRAR's own interface, without diacritics.
const KNOWN: &str = "a adauga admis al alta an anuleaza auto autentificare autopropulsata \
    badge bun buletin camp capturi cauta categorie categoria ce certificat certificate cititi civ co cod \
    coeficient compartiment confirmare conformitate conforme constructive continua cu data date datele euro fabricatie de deficiente \
    destinatie din document durata echipament efectueaza emisii epuizarea este eticheta file fisier fiscal folie \
    folii foto frana franare frane gaz generale gnc gnl gpl hc identificare imprima in inmatriculare inmatriculari incarca incepe \
    identificarea indicatie informatii inregistrate inspector inapoi itp km lambda listing maxim mentiuni minim \
    minute motor masina necesar noxe nu numai numar numarul nume obd obligatoriu odometru opacitate operatiune \
    operatiuni pachete parola pas pasul pe pentru persoana poate poluare prima primei norma norme clasa prenume print raport ramas \
    realizarii respins rezultat rezultate rezultatele salvat salvata salveaza sau selecteaza selectare serie serviciu si \
    sirar sitp stationare statie sumar sunt tehnic tehnice test timp tipareste tiparire tranzactie un unui urmator \
    λ accelerat mers incet gol ralanti relanti normal gaze precedent precedenta anterior anterioara ultima ultimei \
    suplimentara suplimentar captura lipsa fotografie obligatorie zona finala ansamblu ecuson vizibil acest camp culoare \
    inregistrare vizualizeaza previzualizare inlocuieste benzina motorina diesel starea stare martor mil citire coduri \
    marca model masa europeana nationala \
    renunta emitent subiect pagina elemente filtre sterge inchide descarca introdusa valida invalida rapoarte \
    efectuati alta incarcare asteptati vizualizare salvare eroare \
    utilizator valabil valabilitate vehicul vehiculului vehiculul view vor window";

pub fn mask(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let letters: String = normalize(word).chars().filter(|c| c.is_alphabetic()).collect();
            let has_digit = word.chars().any(char::is_numeric);
            if !has_digit && KNOWN.split_whitespace().any(|k| k == letters) { word.to_string() } else { shape(word) }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn shape(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_numeric() { '9' } else if c.is_alphabetic() { 'x' } else { c })
        .collect()
}

/// Ids are written by SIRAR's developers, but one could be built from data:
/// mask any part with two or more digits.
fn mask_id(id: &str) -> String {
    id.split_inclusive(|c: char| !c.is_alphanumeric())
        .map(|part| if part.chars().filter(|c| c.is_numeric()).count() > 1 { shape(part) } else { part.to_string() })
        .collect()
}

pub fn report(screen: &Screen, nodes: &[Node], read_ms: u128) -> String {
    let mut out = format!("screen: {}\nnodes: {}\nread_ms: {read_ms}\n\n", screen.id(), nodes.len());
    for n in nodes {
        let _ = write!(out, "{}{}", "  ".repeat(n.depth), control_type(n.control_type));
        if !n.name.is_empty() {
            let _ = write!(out, " \"{}\"", mask(&n.name));
        }
        if !n.automation_id.is_empty() {
            let _ = write!(out, " #{}", mask_id(&n.automation_id));
        }
        if n.password {
            out.push_str(" [password]");
        } else if !n.value.is_empty() {
            let _ = write!(out, " [value: {} characters]", n.value.chars().count());
        }
        if !n.enabled {
            out.push_str(" [disabled]");
        }
        out.push('\n');
    }
    out
}

/// Same screen layout, same fingerprint, whatever the data on it.
pub fn fingerprint(screen: &Screen, nodes: &[Node]) -> String {
    let mut parts: Vec<String> = nodes
        .iter()
        .map(|n| format!("{}{}", n.control_type, normalize(&mask(&n.name)).replace(['x', '9'], "")))
        .collect();
    parts.sort();
    parts.dedup();
    format!("{}{}", screen.id(), parts.concat())
}

fn control_type(id: i32) -> String {
    let name = match id {
        50000 => "Button",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50010 => "MenuBar",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50016 => "Spinner",
        50020 => "Text",
        50025 => "Custom",
        50026 => "Group",
        50029 => "DataItem",
        50030 => "Document",
        50032 => "Window",
        50033 => "Pane",
        50036 => "Table",
        _ => return format!("Type{id}"),
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Kind, tests::node};

    #[test]
    fn keeps_labels_and_masks_data() {
        assert_eq!(mask("Număr identificare:"), "Număr identificare:");
        assert_eq!(mask("Popescu Ion B-123-ABC"), "xxxxxxx xxx x-999-xxx");
        assert_eq!(mask("WVWZZZ1JZ3W000001"), "xxxxxx9xx9x999999");
    }

    #[test]
    fn report_never_contains_values() {
        let mut edit = node(Kind::Edit, "Serie CIV", "K998877");
        edit.automation_id = "input-K998877".into();
        let text = report(&Screen::Search, &[edit], 12);
        assert!(text.contains("Serie CIV") && text.contains("7 characters"));
        assert!(!text.contains("K998877") && !text.contains("998877"));
    }
}
