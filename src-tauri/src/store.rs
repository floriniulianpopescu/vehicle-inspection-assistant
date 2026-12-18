//! The car database. Each row is encrypted for the current Windows user, because it
//! holds the CIV and VIN of cars waiting for their ITP.

use std::fs;
use std::path::Path;

use rusqlite::Connection;

use crate::board::Car;

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let open = || -> rusqlite::Result<Self> {
            let db = Connection::open(dir.join("cars.db"))?;
            db.execute_batch(
                "PRAGMA secure_delete = ON; CREATE TABLE IF NOT EXISTS cars (id INTEGER PRIMARY KEY, data BLOB NOT NULL);",
            )?;
            Ok(Store { db })
        };
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        open().map_err(|e| e.to_string())
    }

    /// Rows that cannot be decrypted (another Windows user's) are left out.
    pub fn load(&self) -> Result<Vec<Car>, String> {
        let read = || -> rusqlite::Result<Vec<Vec<u8>>> {
            self.db.prepare("SELECT data FROM cars ORDER BY id")?.query_map([], |row| row.get(0))?.collect()
        };
        let rows = read().map_err(|e| e.to_string())?;
        Ok(rows.iter().filter_map(|data| serde_json::from_slice(&unseal(data)?).ok()).collect())
    }

    pub fn save(&mut self, cars: &[Car]) -> Result<(), String> {
        let mut rows = Vec::new();
        for car in cars {
            let data = serde_json::to_vec(car).map_err(|e| e.to_string())?;
            rows.push((car.id as i64, seal(&data).ok_or("Nu pot cripta datele.")?));
        }
        let mut write = || -> rusqlite::Result<()> {
            let change = self.db.transaction()?;
            change.execute("DELETE FROM cars", [])?;
            for (id, data) in &rows {
                change.execute("INSERT INTO cars (id, data) VALUES (?1, ?2)", (id, data))?;
            }
            change.commit()
        };
        write().map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
fn seal(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}
#[cfg(not(windows))]
fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

#[cfg(windows)]
fn seal(data: &[u8]) -> Option<Vec<u8>> {
    crypt(data, true)
}
#[cfg(windows)]
fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    crypt(data, false)
}

#[cfg(windows)]
fn crypt(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if protect {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cars_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let car = |id: u64, civ: &str| Car {
            id,
            civ: Some(civ.into()),
            vin: None,
            ready_at: 120_000,
            alerted: false,
            done_at: None,
        };
        let cars = [car(1, "K123456"), car(2, "L999999")];
        Store::open(dir.path()).unwrap().save(&cars).unwrap();
        let mut again = Store::open(dir.path()).unwrap();
        assert_eq!(again.load().unwrap(), cars);
        again.save(&cars[..1]).unwrap();
        assert_eq!(again.load().unwrap().len(), 1);
        // Saved by an earlier version, which also had a name.
        let old = r#"{"id":1,"label":"B 01 ABC","civ":"K123456","vin":null,"ready_at":120000,"alerted":false,"done_at":null}"#;
        assert_eq!(serde_json::from_str::<Car>(old).unwrap(), cars[0]);
    }
}
