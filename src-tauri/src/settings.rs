//! The login buttons. Passwords go to Windows Credential Manager; the rest to settings.json.

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::{Code, Shortcut};

const SERVICE: &str = "VehicleInspectionAssistant";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    /// 0 for a button that has not been saved yet.
    pub id: u64,
    pub name: String,
    /// E.g. "F8" or "ctrl+KeyM". Empty: only the button in the window.
    pub hotkey: String,
    pub username: String,
    pub station_code: String,
    pub user_certificate: String,
    pub station_certificate: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub profiles: Vec<Profile>,
    /// The folder that holds the photos, by year, month, day and plate.
    pub photos_root: Option<std::path::PathBuf>,
    /// Where the copy of the history goes.
    pub backup_folder: Option<std::path::PathBuf>,
}

pub struct Secrets {
    pub password: String,
    pub station_password: String,
}

impl Settings {
    /// Checks and stores a button. An empty password keeps the saved one.
    pub fn save(&mut self, mut profile: Profile, secrets: &Secrets) -> Result<(), String> {
        for text in [
            &mut profile.name,
            &mut profile.hotkey,
            &mut profile.username,
            &mut profile.station_code,
            &mut profile.user_certificate,
            &mut profile.station_certificate,
        ] {
            *text = text.trim().to_string();
        }
        if profile.name.is_empty() || profile.username.is_empty() || profile.station_code.is_empty() {
            return Err("Completați numele butonului, utilizatorul și codul stației.".into());
        }
        if !profile.hotkey.is_empty() {
            let key = shortcut(&profile.hotkey)?;
            let taken = self.profiles.iter().find(|p| p.id != profile.id && shortcut(&p.hotkey) == Ok(key));
            if let Some(other) = taken {
                return Err(format!("Tasta este deja folosită de „{}”.", other.name));
            }
        }
        let existing = self.profiles.iter().position(|p| p.id == profile.id);
        if existing.is_none() {
            if secrets.password.is_empty() || secrets.station_password.is_empty() {
                return Err("Completați ambele parole.".into());
            }
            profile.id = self.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        }
        for (kind, secret) in [("parola", &secrets.password), ("parola-sitp", &secrets.station_password)] {
            if !secret.is_empty() {
                entry(profile.id, kind)?.set_password(secret).map_err(credential_error)?;
            }
        }
        match existing {
            Some(i) => self.profiles[i] = profile,
            None => self.profiles.push(profile),
        }
        Ok(())
    }

    pub fn delete(&mut self, id: u64) -> Result<(), String> {
        for kind in ["parola", "parola-sitp"] {
            match entry(id, kind)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(credential_error(e)),
            }
        }
        self.profiles.retain(|p| p.id != id);
        Ok(())
    }
}

pub fn secrets(id: u64) -> Result<Secrets, String> {
    let get = |kind| entry(id, kind)?.get_password().map_err(credential_error);
    Ok(Secrets { password: get("parola")?, station_password: get("parola-sitp")? })
}

/// The password of the backup, if one was chosen.
pub fn backup_password() -> Result<Option<String>, String> {
    match backup_entry()?.get_password() {
        Ok(password) => Ok(Some(password)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(credential_error(e)),
    }
}

pub fn set_backup_password(password: &str) -> Result<(), String> {
    backup_entry()?.set_password(password).map_err(credential_error)
}

/// The key shared with the phone and the tablet, once there is one.
pub fn link_key() -> Result<Option<String>, String> {
    match link_entry()?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(credential_error(e)),
    }
}

pub fn set_link_key(key: &str) -> Result<(), String> {
    link_entry()?.set_password(key).map_err(credential_error)
}

fn link_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, "telefon/cheie").map_err(credential_error)
}

fn backup_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, "copie/parola").map_err(credential_error)
}

fn entry(id: u64, kind: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, &format!("{id}/{kind}")).map_err(credential_error)
}

fn credential_error(error: keyring::Error) -> String {
    match error {
        keyring::Error::NoEntry => "Parola nu este salvată. Introduceți-o din nou în Configurare.".into(),
        e => format!("Windows Credential Manager: {e}"),
    }
}

/// Plain letters, digits and Enter would be lost for typing, so they need Ctrl or Alt.
pub fn shortcut(text: &str) -> Result<Shortcut, String> {
    let key: Shortcut = text.parse().map_err(|_| "Tasta nu poate fi folosită.".to_string())?;
    use Code::*;
    let free = matches!(
        key.key,
        F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | Insert | Home | End | PageUp | PageDown | Pause
    );
    use tauri_plugin_global_shortcut::Modifiers;
    if !free && !key.mods.intersects(Modifiers::CONTROL | Modifiers::ALT) {
        return Err("Alegeți F1–F11, Insert, Home, End, PgUp, PgDn sau o combinație cu Ctrl ori Alt.".into());
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_keys_that_are_not_needed_for_typing() {
        for good in ["F8", "PageUp", "Insert", "ctrl+KeyM", "ctrl+alt+Digit1"] {
            assert!(shortcut(good).is_ok(), "{good}");
        }
        for bad in ["KeyM", "Enter", "shift+KeyM", "F12", "", "nonsense"] {
            assert!(shortcut(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn checks_buttons_and_keeps_passwords_out_of_the_file() {
        let secrets = Secrets { password: "secret-1".into(), station_password: "secret-2".into() };
        let profile = |name: &str, hotkey: &str| Profile {
            name: name.into(),
            hotkey: hotkey.into(),
            username: "user".into(),
            station_code: "cod".into(),
            ..Default::default()
        };
        let mut settings = Settings::default();
        settings.save(profile("A", "F8"), &secrets).unwrap();
        assert!(settings.save(profile("B", "F8"), &secrets).unwrap_err().contains("„A”"));
        assert!(settings.save(profile("", "F9"), &secrets).is_err());
        settings.save(profile("B", "F9"), &secrets).unwrap();
        assert_eq!(settings.profiles.iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2]);
        assert!(!serde_json::to_string(&settings).unwrap().contains("secret"));
        let none = Secrets { password: String::new(), station_password: String::new() };
        assert!(settings.save(profile("C", ""), &none).is_err());
        settings.save(Profile { id: 1, ..profile("A2", "F8") }, &none).unwrap();
        assert_eq!(settings.profiles[0].name, "A2");
    }
}
