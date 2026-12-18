//! The car database. Each row is encrypted for the current Windows user, because it
//! holds the CIV and VIN of the cars waiting for their ITP, and of all the earlier ones.

use std::fs;
use std::path::Path;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::board::Car;

/// One Identificare and its ITP. Kept until the inspector deletes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PastCar {
    pub id: i64,
    pub civ: Option<String>,
    pub vin: String,
    pub identified_at: Option<i64>,
    pub itp_at: Option<i64>,
    /// "Cod tranzacție" of the ITP.
    pub code: Option<String>,
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let open = || -> rusqlite::Result<Self> {
            let db = Connection::open(dir.join("cars.db"))?;
            db.execute_batch(
                "PRAGMA secure_delete = ON; CREATE TABLE IF NOT EXISTS cars (id INTEGER PRIMARY KEY, data BLOB NOT NULL); \
                 CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY AUTOINCREMENT, data BLOB NOT NULL);",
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

    /// Newest first.
    pub fn history(&self) -> Result<Vec<PastCar>, String> {
        let read = || -> rusqlite::Result<Vec<(i64, Vec<u8>)>> {
            self.db
                .prepare("SELECT id, data FROM history ORDER BY id DESC")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        };
        let rows = read().map_err(|e| e.to_string())?;
        let open = |(id, data): (i64, Vec<u8>)| {
            Some(PastCar { id, ..serde_json::from_slice(&unseal(&data)?).ok()? })
        };
        Ok(rows.into_iter().filter_map(open).collect())
    }

    /// An Identificare was saved. Done again before the ITP, it is still the same car.
    pub fn identified(&mut self, civ: Option<&str>, vin: &str, at: i64) -> Result<(), String> {
        let mut car = self.unfinished(civ, vin)?;
        car.identified_at = Some(at);
        self.keep(&car)
    }

    pub fn itp_saved(&mut self, civ: Option<&str>, vin: &str, at: i64, code: &str) -> Result<(), String> {
        // The same card seen again, for example after the assistant was restarted.
        if self.history()?.iter().any(|c| c.vin == vin && c.code.as_deref() == Some(code)) {
            return Ok(());
        }
        let mut car = self.unfinished(civ, vin)?;
        car.itp_at = Some(at);
        car.code = Some(code.to_string());
        self.keep(&car)
    }

    pub fn forget(&mut self, id: i64) -> Result<(), String> {
        self.db.execute("DELETE FROM history WHERE id = ?1", [id]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// The car's entry that has no ITP yet, or a new one (id 0).
    fn unfinished(&self, civ: Option<&str>, vin: &str) -> Result<PastCar, String> {
        let known = self.history()?.into_iter().find(|c| c.vin == vin && c.itp_at.is_none());
        let mut car = known.unwrap_or_else(|| PastCar {
            id: 0,
            civ: None,
            vin: vin.to_string(),
            identified_at: None,
            itp_at: None,
            code: None,
        });
        if let Some(civ) = civ {
            car.civ = Some(civ.to_string());
        }
        Ok(car)
    }

    fn keep(&mut self, car: &PastCar) -> Result<(), String> {
        let data = serde_json::to_vec(car).map_err(|e| e.to_string())?;
        let data = seal(&data).ok_or("Nu pot cripta datele.")?;
        let id = (car.id != 0).then_some(car.id);
        self.db
            .execute("INSERT OR REPLACE INTO history (id, data) VALUES (?1, ?2)", (id, data))
            .map(|_| ())
            .map_err(|e| e.to_string())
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
    fn history_keeps_each_car_once_per_itp() {
        const A: &str = "WVWZZZ1JZ3W000001";
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        store.identified(Some("K123456"), A, 10).unwrap();
        store.identified(Some("L999999"), "WVWZZZ1JZ3W000002", 20).unwrap();
        // Identified again before its ITP. At the ITP the CIV may not have been read.
        store.identified(Some("K123456"), A, 30).unwrap();
        store.itp_saved(None, A, 40, "AB12CD34EF").unwrap();
        // Waiting cars come and go on their own.
        store.save(&[]).unwrap();

        let mut store = Store::open(dir.path()).unwrap();
        store.itp_saved(None, A, 50, "AB12CD34EF").unwrap();
        let all = store.history().unwrap();
        assert_eq!(all.len(), 2);
        let first = PastCar {
            id: 1,
            civ: Some("K123456".into()),
            vin: A.into(),
            identified_at: Some(30),
            itp_at: Some(40),
            code: Some("AB12CD34EF".into()),
        };
        assert_eq!(all[1], first);
        // Back the next year.
        store.identified(Some("K123456"), A, 90).unwrap();
        let all = store.history().unwrap();
        assert_eq!((all.len(), all[0].vin.as_str(), all[0].itp_at, &all[2]), (3, A, None, &first));
        // An ITP whose Identificare was not seen.
        store.itp_saved(Some("M111111"), "WVWZZZ1JZ3W000003", 95, "AB12CD34EG").unwrap();
        store.forget(1).unwrap();
        assert_eq!(store.history().unwrap().iter().map(|c| c.id).collect::<Vec<_>>(), [4, 3, 2]);
    }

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
