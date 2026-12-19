//! Diagnosis reports from the tablet. Their pages are pictures named by the time of the scan.
//! They wait here until the folder of the car with their VIN is known.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::screen::is_vin;

const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const MAX_PAGES: usize = 30;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    /// The time of the scan, e.g. 2026-12-18_18-10-17.
    pub id: String,
    /// None until the inspector types it, if the report has none that is valid.
    pub vin: Option<String>,
    pub pages: usize,
    pub received_at: i64,
    /// In the car's folder since then. Remembered, so that the same report sent again is known.
    pub filed_at: Option<i64>,
}

#[derive(Clone)]
pub struct Inbox {
    dir: PathBuf,
}

impl Inbox {
    pub fn new(dir: PathBuf) -> Self {
        Inbox { dir }
    }

    /// Keeps a report. One that is already here is left as it is.
    pub fn add(&self, id: &str, vin: Option<&str>, pages: &[Vec<u8>], now: i64) -> Result<Scan, String> {
        if !is_time(id) {
            return Err("Ora scanării nu este validă.".into());
        }
        if pages.is_empty() || pages.len() > MAX_PAGES || !pages.iter().all(|p| p.starts_with(PNG)) {
            return Err("Paginile raportului nu sunt valide.".into());
        }
        if let Some(scan) = self.read(id) {
            return Ok(scan);
        }
        let vin = vin.map(|v| v.trim().to_uppercase()).filter(|v| is_vin(v));
        let scan = Scan { id: id.into(), vin, pages: pages.len(), received_at: now, filed_at: None };
        let write = || -> std::io::Result<()> {
            let folder = self.dir.join(id);
            fs::create_dir_all(&folder)?;
            for (index, page) in pages.iter().enumerate() {
                fs::write(folder.join(page_name(id, index + 1)), page)?;
            }
            // Last: without it the report does not count as received.
            self.write(&scan)
        };
        write().map_err(|e| format!("Nu pot păstra raportul: {e}"))?;
        Ok(scan)
    }

    /// The reports not yet in a car's folder, oldest first. Forgets those older than 30 days.
    pub fn waiting(&self, now: i64) -> Vec<Scan> {
        let Ok(entries) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut scans: Vec<Scan> =
            entries.flatten().filter_map(|e| self.read(&e.file_name().to_string_lossy())).collect();
        scans.retain(|scan| {
            let keep = now - scan.received_at < KEEP_MS;
            if !keep {
                let _ = fs::remove_dir_all(self.dir.join(&scan.id));
            }
            keep && scan.filed_at.is_none()
        });
        scans.sort_by(|a, b| a.id.cmp(&b.id));
        scans
    }

    pub fn set_vin(&self, id: &str, vin: &str) -> Result<(), String> {
        let vin = vin.trim().to_uppercase();
        if !is_vin(&vin) {
            return Err("VIN-ul trebuie să aibă 17 caractere, fără I, O și Q.".into());
        }
        let mut scan = self.read(id).ok_or("Raportul nu mai există.")?;
        scan.vin = Some(vin);
        self.write(&scan).map_err(|e| e.to_string())
    }

    pub fn pages(&self, scan: &Scan) -> Vec<PathBuf> {
        (1..=scan.pages).map(|n| self.dir.join(&scan.id).join(page_name(&scan.id, n))).collect()
    }

    /// Moves the pages to the car's folder, which may be on another drive. Those in `stamped`
    /// replace the received ones.
    pub fn file(&self, scan: &Scan, stamped: &[Option<Vec<u8>>], folder: &Path, now: i64) -> Result<(), String> {
        let pages = || (1..=scan.pages).map(|n| page_name(&scan.id, n));
        let copy = || -> std::io::Result<()> {
            for (index, name) in pages().enumerate() {
                // Under a hidden name until it is complete: the folder is being watched.
                let part = folder.join(format!(".{name}.part"));
                match stamped.get(index) {
                    Some(Some(page)) => fs::write(&part, page)?,
                    _ => fs::copy(self.dir.join(&scan.id).join(&name), &part).map(|_| ())?,
                }
                fs::rename(part, folder.join(name))?;
            }
            self.write(&Scan { filed_at: Some(now), ..scan.clone() })
        };
        copy().map_err(|e| format!("Nu pot muta raportul de diagnoză în dosarul mașinii: {e}"))?;
        for name in pages() {
            let _ = fs::remove_file(self.dir.join(&scan.id).join(name));
        }
        Ok(())
    }

    fn read(&self, id: &str) -> Option<Scan> {
        let bytes = is_time(id).then(|| fs::read(self.dir.join(id).join("scan.json")).ok())??;
        serde_json::from_slice(&bytes).ok()
    }

    fn write(&self, scan: &Scan) -> std::io::Result<()> {
        let folder = self.dir.join(&scan.id);
        fs::write(folder.join("scan.tmp"), serde_json::to_vec(scan)?)?;
        fs::rename(folder.join("scan.tmp"), folder.join("scan.json"))
    }
}

fn page_name(id: &str, number: usize) -> String {
    format!("{id}_{number}.png")
}

/// Exactly like 2026-12-18_18-10-17. Also keeps anything else out of the file names.
fn is_time(id: &str) -> bool {
    const SHAPE: &[u8] = b"0000-00-00_00-00-00";
    id.len() == SHAPE.len()
        && id.bytes().zip(SHAPE).all(|(c, shape)| if *shape == b'0' { c.is_ascii_digit() } else { c == *shape })
}

/// The pages of the newest report among these files, in order.
pub fn newest(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut pages: Vec<(String, usize, &PathBuf)> = files
        .iter()
        .filter_map(|file| {
            let stem = file.file_stem()?.to_str()?;
            let (id, number) = stem.rsplit_once('_')?;
            Some((is_time(id).then(|| id.to_string())?, number.parse().ok()?, file))
        })
        .collect();
    pages.sort();
    let last = pages.last().map(|p| p.0.clone());
    pages.into_iter().filter(|p| Some(&p.0) == last.as_ref()).map(|p| p.2.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIN: &str = "WVWZZZ1JZ3W000001";
    const ID: &str = "2026-12-18_18-10-17";

    fn page(text: &str) -> Vec<u8> {
        [PNG, text.as_bytes()].concat()
    }

    #[test]
    fn waits_for_the_folder_and_is_filed_once() {
        let (dir, car) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let inbox = Inbox::new(dir.path().join("diagnosis"));
        assert_eq!(inbox.waiting(0), []);
        let pages: Vec<_> = (1..=11).map(|n| page(&n.to_string())).collect();
        let scan = inbox.add(ID, Some("wvwzzz1jz3w000001"), &pages, 5).unwrap();
        assert_eq!((scan.vin.as_deref(), inbox.waiting(6)), (Some(VIN), vec![scan.clone()]));

        assert_eq!(fs::read(&inbox.pages(&scan)[10]).unwrap(), page("11"));
        inbox.file(&scan, &[Some(page("1 cu ștampilă")), None], car.path(), 7).unwrap();
        let files: Vec<PathBuf> = fs::read_dir(car.path()).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(files.len(), 11);
        // In the order of the pages, not of the letters.
        let sorted = newest(&files);
        assert_eq!(fs::read(&sorted[0]).unwrap(), page("1 cu ștampilă"));
        assert_eq!(fs::read(&sorted[1]).unwrap(), page("2"));
        assert_eq!(fs::read(&sorted[10]).unwrap(), page("11"));
        // Sent again, because the tablet did not hear the answer.
        assert!(inbox.add(ID, Some(VIN), &pages, 8).unwrap().filed_at.is_some());
        assert_eq!(inbox.waiting(9), []);
    }

    #[test]
    fn a_wrong_vin_is_typed_and_old_reports_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = Inbox::new(dir.path().into());
        assert_eq!(inbox.add(ID, Some("985690001162"), &[page("")], 5).unwrap().vin, None);
        assert!(inbox.set_vin(ID, "WVWZZZ1JZ3W00000O").is_err());
        inbox.set_vin(ID, VIN).unwrap();
        assert_eq!(inbox.waiting(6)[0].vin.as_deref(), Some(VIN));
        assert_eq!(inbox.waiting(5 + KEEP_MS), []);
        assert!(!dir.path().join(ID).exists());
    }

    #[test]
    fn takes_only_pictures_with_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = Inbox::new(dir.path().into());
        for id in ["../../2026-12-18_1", "2026-12-18 18-10-17", ""] {
            assert!(inbox.add(id, None, &[page("")], 0).is_err(), "{id}");
        }
        assert!(inbox.add(ID, None, &[b"MZ".to_vec()], 0).is_err());
        assert!(inbox.add(ID, None, &[], 0).is_err());
    }

    #[test]
    fn the_newest_report_is_the_one_used() {
        let files = ["2026-12-18_18-10-17_2.png", "2026-12-18_18-10-17_1.png", "2026-12-18_09-00-00_1.png", "odometru.jpg", "raport_1_1.png"];
        let found = newest(&files.map(PathBuf::from));
        assert_eq!(found, ["2026-12-18_18-10-17_1.png", "2026-12-18_18-10-17_2.png"].map(PathBuf::from));
    }
}
