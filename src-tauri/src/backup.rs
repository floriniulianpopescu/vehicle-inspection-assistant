//! A copy of the history in a folder the inspector chose, encrypted with their own password.
//! Unlike cars.db it can be opened on any PC (`tools/show-cars.ts`), because the key comes
//! only from the password: scrypt, then AES-256-GCM, in a small JSON file.

use std::fs;
use std::path::{Path, PathBuf};

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};

use crate::store::PastCar;

const FILE: &str = "masini-ITP.backup";
pub const MIN_PASSWORD: usize = 8;
/// 2^17: about 128 MB of memory and some tenths of a second for every guess.
const LOG_N: u8 = 17;
/// A damaged file must not ask for all the memory.
const MAX_LOG_N: u8 = 20;

#[derive(Serialize, Deserialize)]
struct Sealed {
    format: String,
    log_n: u8,
    salt: String,
    nonce: String,
    data: String,
}

const FORMAT: &str = "asistent-itp-1";

fn cipher(password: &str, salt: &[u8], log_n: u8) -> Result<Aes256Gcm, String> {
    let params = scrypt::Params::new(log_n, 8, 1).map_err(|e| e.to_string())?;
    let mut key = [0u8; 32];
    scrypt::scrypt(password.as_bytes(), salt, &params, &mut key).map_err(|e| e.to_string())?;
    Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())
}

fn seal(password: &str, cars: &[PastCar], log_n: u8) -> Result<Vec<u8>, String> {
    let (mut salt, mut nonce) = ([0u8; 16], [0u8; 12]);
    getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let plain = serde_json::to_vec(cars).map_err(|e| e.to_string())?;
    let data = cipher(password, &salt, log_n)?
        .encrypt(&Nonce::from(nonce), plain.as_slice())
        .map_err(|_| "Nu pot cripta copia.")?;
    let sealed = Sealed {
        format: FORMAT.into(),
        log_n,
        salt: BASE64.encode(salt),
        nonce: BASE64.encode(nonce),
        data: BASE64.encode(data),
    };
    serde_json::to_vec_pretty(&sealed).map_err(|e| e.to_string())
}

/// None if the password is not the right one, or the file is damaged.
fn open(password: &str, file: &[u8]) -> Option<Vec<PastCar>> {
    let sealed: Sealed = serde_json::from_slice(file).ok()?;
    if sealed.format != FORMAT || sealed.log_n > MAX_LOG_N {
        return None;
    }
    let bytes = |text: &str| BASE64.decode(text).ok();
    let nonce: [u8; 12] = bytes(&sealed.nonce)?.try_into().ok()?;
    let plain = cipher(password, &bytes(&sealed.salt)?, sealed.log_n)
        .ok()?
        .decrypt(&Nonce::from(nonce), bytes(&sealed.data)?.as_slice())
        .ok()?;
    serde_json::from_slice(&plain).ok()
}

/// What the folder already holds.
pub enum Found {
    Nothing,
    Cars(Vec<PastCar>),
    /// Made with another password. Moved aside under this name, never overwritten.
    Locked(String),
}

/// Before every save, because it may be the copy of a lost Windows, or another USB stick.
pub fn look(folder: &Path, password: &str, now: &str) -> Result<Found, String> {
    if !folder.is_dir() {
        return Err("dosarul ales nu este disponibil. Dacă este pe un stick, introduceți-l.".into());
    }
    let path = folder.join(FILE);
    let file = match fs::read(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Found::Nothing),
        Err(e) => return Err(e.to_string()),
    };
    if let Some(cars) = open(password, &file) {
        return Ok(Found::Cars(cars));
    }
    let aside = free_name(folder, now);
    fs::rename(&path, &aside).map_err(|e| e.to_string())?;
    Ok(Found::Locked(aside.file_name().unwrap_or_default().to_string_lossy().into_owned()))
}

fn free_name(folder: &Path, now: &str) -> PathBuf {
    let name = |n: u32| folder.join(format!("masini-ITP-vechi-{now}-{n}.backup"));
    (1..).map(name).find(|p| !p.exists()).unwrap_or_else(|| name(0))
}

pub fn save(folder: &Path, password: &str, cars: &[PastCar]) -> Result<(), String> {
    save_with(folder, password, cars, LOG_N)
}

fn save_with(folder: &Path, password: &str, cars: &[PastCar], log_n: u8) -> Result<(), String> {
    let file = seal(password, cars, log_n)?;
    // Next to the old one and then swapped, so a pulled-out stick cannot leave half a copy.
    let temporary = folder.join(format!("{FILE}.tmp"));
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut out = fs::File::create(&temporary)?;
        out.write_all(&file)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temporary, folder.join(FILE))
    };
    write().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: u8 = 4;

    fn car(id: i64, vin: &str) -> PastCar {
        let code = Some("AB12CD34EF".to_string());
        PastCar { id, civ: Some("K123456".into()), vin: vin.into(), identified_at: Some(id), itp_at: None, code, photographed_at: None }
    }

    #[test]
    fn opens_only_with_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let cars = [car(1, "WVWZZZ1JZ3W000001"), car(2, "WVWZZZ1JZ3W000002")];
        assert!(matches!(look(dir.path(), "parola-buna", "x"), Ok(Found::Nothing)));
        save_with(dir.path(), "parola-buna", &cars, FAST).unwrap();
        let file = fs::read(dir.path().join(FILE)).unwrap();
        assert!(!String::from_utf8(file.clone()).unwrap().contains("WVW"));
        assert!(matches!(look(dir.path(), "parola-buna", "x"), Ok(Found::Cars(found)) if found == cars));
        assert_ne!(seal("p", &cars, FAST).unwrap(), seal("p", &cars, FAST).unwrap());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

        // Another password: the old copy stays, under another name, as it was.
        for n in 1..=2 {
            fs::write(dir.path().join(FILE), &file).unwrap();
            let Ok(Found::Locked(aside)) = look(dir.path(), "alta-parola", "20261218") else { panic!() };
            assert_eq!(aside, format!("masini-ITP-vechi-20261218-{n}.backup"));
            assert_eq!(fs::read(dir.path().join(aside)).unwrap(), file);
        }
        assert!(look(&dir.path().join("scos"), "parola-buna", "x").is_err());
    }

    #[test]
    fn damaged_files_are_refused() {
        let file = seal("parola-buna", &[car(1, "A")], FAST).unwrap();
        let mut sealed: Sealed = serde_json::from_slice(&file).unwrap();
        sealed.data = BASE64.encode([0u8; 40]);
        assert!(open("parola-buna", &serde_json::to_vec(&sealed).unwrap()).is_none());
        sealed.log_n = 60;
        assert!(open("parola-buna", &serde_json::to_vec(&sealed).unwrap()).is_none());
        assert!(open("parola-buna", b"altceva").is_none());
    }
}
