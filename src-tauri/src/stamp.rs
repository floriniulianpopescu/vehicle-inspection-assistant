//! Puts the inspector's stamp on the equipment reports. The stamps, with their position and
//! size, are the ones saved in the suite's stamp app (vehicle-inspection-stamp).

use std::collections::HashSet;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::RgbaImage;
use serde::Deserialize;

use crate::folders::{self, CarFolder};
use crate::reports::Kind;
use crate::screen::normalize;

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    stamps: Vec<Stamp>,
}

/// As written by the stamp app.
#[derive(Deserialize)]
struct Stamp {
    id: String,
    name: String,
    /// The top left corner on the report, in its pixels.
    x: i64,
    y: i64,
    /// In percent.
    #[serde(default = "full_size")]
    scale: f64,
}

fn full_size() -> f64 {
    100.0
}

#[derive(Clone)]
struct Ready {
    name: String,
    x: i64,
    y: i64,
    image: RgbaImage,
}

pub struct Stamper {
    /// The stamp app's data folder.
    dir: PathBuf,
    /// Takes the original away, to the Recycle Bin.
    discard: fn(&Path) -> Result<(), String>,
    /// Reports that have a stamp, so they are not opened again at every look.
    done: HashSet<(PathBuf, SystemTime)>,
}

impl Stamper {
    pub fn new() -> Self {
        let dir = dirs::data_dir().unwrap_or_default().join("VehicleInspectionStamp");
        Self { dir, discard: recycle, done: HashSet::new() }
    }

    /// Which of these login buttons have no stamp with the same name.
    pub fn missing<'a>(&self, names: impl Iterator<Item = &'a str>) -> HashSet<String> {
        let stamps = self.config().map(|c| c.stamps).unwrap_or_default();
        names.filter(|name| stamps.iter().filter(|s| same_name(&s.name, name)).count() != 1).map(str::to_string).collect()
    }

    /// The pages of a diagnosis report with the stamp, as PNG, before they go to the car's folder.
    /// None for a page that stays as it is; the second value says why, if that is a problem.
    pub fn pages(&self, files: &[PathBuf], folder: &CarFolder, inspector: Option<&str>) -> (Vec<Option<Vec<u8>>>, Option<String>) {
        let stamps = match self.load() {
            Ok(stamps) => stamps,
            Err(problem) => return (vec![None; files.len()], Some(problem)),
        };
        let mut problem = None;
        let page = |file: &PathBuf| -> Result<Option<Vec<u8>>, String> {
            let Some(picture) = stamped(file, &stamps, inspector, Place::Page(report_size(folder)))? else { return Ok(None) };
            let mut png = std::io::Cursor::new(Vec::new());
            picture.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            Ok(Some(png.into_inner()))
        };
        let pages = files.iter().map(|f| page(f).unwrap_or_else(|text| { problem = Some(text); None })).collect();
        (pages, problem)
    }

    /// Stamps the car's reports that have no stamp yet, for the inspector who logged in.
    /// Returns how many, and what went wrong with the others.
    pub fn stamp(&mut self, folder: &CarFolder, inspector: Option<&str>) -> (usize, Option<String>) {
        let modified = |file: &Path| fs::metadata(file).and_then(|m| m.modified()).ok();
        let equipment = folder
            .reports
            .iter()
            .filter(|(file, _)| file_name(file).to_lowercase().starts_with("raport"))
            .map(|(file, report)| (file.clone(), report.kind == Kind::Diagnosis));
        let todo: Vec<(PathBuf, SystemTime, bool)> = equipment
            .chain(folders::diagnosis_pages(folder).into_iter().map(|file| (file, true)))
            .filter_map(|(file, diagnosis)| Some((file.clone(), modified(&file)?, diagnosis)))
            .filter(|(file, time, _)| !self.done.contains(&(file.clone(), *time)))
            .collect();
        if todo.is_empty() {
            return (0, None);
        }
        let stamps = match self.load() {
            Ok(stamps) => stamps,
            Err(problem) => return (0, Some(problem)),
        };
        let (mut count, mut problem) = (0, None);
        for (file, time, diagnosis) in todo {
            let place = if diagnosis { Place::Page(report_size(folder)) } else { Place::Saved };
            match self.stamp_one(&file, time, &stamps, inspector, place) {
                Ok(stamped) => {
                    count += usize::from(stamped);
                    self.done.insert((file, time));
                }
                Err(text) => problem = Some(text),
            }
        }
        (count, problem)
    }

    fn config(&self) -> Result<Config, String> {
        let text = fs::read(self.dir.join("config.json"))
            .map_err(|_| "Nu găsesc ștampilele: aplicația de ștampile nu este configurată pe acest PC.")?;
        serde_json::from_slice(&text).map_err(|e| format!("Nu pot citi lista de ștampile: {e}"))
    }

    fn load(&self) -> Result<Vec<Ready>, String> {
        let ready = |stamp: Stamp| {
            let file = self.dir.join("stamps").join(format!("{}.png", stamp.id));
            let mut image =
                image::open(file).map_err(|e| format!("Nu pot deschide ștampila „{}”: {e}", stamp.name))?.to_rgba8();
            let size = |length: u32| (f64::from(length) * stamp.scale / 100.0).round().max(1.0) as u32;
            let (w, h) = (size(image.width()), size(image.height()));
            if (w, h) != image.dimensions() {
                image = image::imageops::resize(&image, w, h, image::imageops::FilterType::Lanczos3);
            }
            Ok(Ready { name: stamp.name, x: stamp.x, y: stamp.y, image })
        };
        self.config()?.stamps.into_iter().map(ready).collect()
    }

    /// False if the report already has a stamp, whoever's it is.
    fn stamp_one(
        &self,
        file: &Path,
        time: SystemTime,
        stamps: &[Ready],
        inspector: Option<&str>,
        place: Place,
    ) -> Result<bool, String> {
        let name = file_name(file);
        let Some(picture) = stamped(file, stamps, inspector, place)? else { return Ok(false) };
        let copy = free_name(file);
        let written = save(picture, &copy)
            // The same time as the original: the order of the reports tells which test is the last.
            .and_then(|()| Ok(fs::File::options().write(true).open(&copy)?.set_modified(time)?))
            .map_err(|e| format!("Nu pot salva {name} cu ștampilă: {e}"))
            .and_then(|()| (self.discard)(file).map_err(|e| format!("{name} nu este ștampilat, nu pot înlocui originalul: {e}")));
        if let Err(problem) = written {
            // Only while the original is still there.
            if file.exists() {
                let _ = fs::remove_file(&copy);
            }
            return Err(problem);
        }
        // If this fails, the copy is found as a report under its own name.
        fs::rename(&copy, file).map_err(|e| format!("Nu pot redenumi {}: {e}", file_name(&copy)))?;
        Ok(true)
    }
}

/// Where the stamp goes.
#[derive(Clone, Copy)]
enum Place {
    /// On an equipment report: exactly where it was saved.
    Saved,
    /// On a page of the diagnosis report, which has another shape: in the same proportion to the
    /// width, and as far from the right and bottom edges. Needs the size of an equipment report.
    Page(Option<(u32, u32)>),
}

fn report_size(folder: &CarFolder) -> Option<(u32, u32)> {
    let (file, _) = folder.reports.iter().rev().find(|(_, report)| report.kind != Kind::Diagnosis)?;
    image::image_dimensions(file).ok()
}

/// The picture with the inspector's stamp. None if it already has one, whoever's it is.
fn stamped(file: &Path, stamps: &[Ready], inspector: Option<&str>, place: Place) -> Result<Option<RgbaImage>, String> {
    let name = file_name(file);
    let mut picture = open(file).map_err(|e| format!("Nu pot deschide {name}: {e}"))?;
    // Also where the stamp app would have put it.
    if stamps.iter().any(|s| is_on(s, &picture)) {
        return Ok(None);
    }
    let spots = |stamp: &Ready| match place {
        Place::Saved => Some(vec![stamp.clone()]),
        Place::Page(report) => Some(page_spots(stamp, report?, picture.dimensions())),
    };
    const NO_SIZE: &str = "Diagnoza nu este ștampilată încă: lipsește un raport de frâne sau noxe din dosar.";
    for stamp in stamps {
        if spots(stamp).ok_or(NO_SIZE)?.iter().any(|s| is_on(s, &picture)) {
            return Ok(None);
        }
    }
    let inspector = inspector.ok_or(
        "Rapoartele nu sunt ștampilate: autentificarea nu s-a făcut cu butonul din asistent. Ștampilați dvs.",
    )?;
    let mut own = stamps.iter().filter(|s| same_name(&s.name, inspector));
    let stamp = own
        .next()
        .filter(|_| own.next().is_none())
        .ok_or_else(|| format!("Rapoartele nu sunt ștampilate: nu există o singură ștampilă cu numele „{inspector}”."))?;
    let spots = spots(stamp).ok_or(NO_SIZE)?;
    let no_room = || format!("{name} nu este ștampilat: ștampila „{inspector}” nu încape pe raport în poziția salvată.");
    // The first spot without text, or else the usual one: the stamp is transparent.
    let spot = spots.iter().find(|s| is_blank(s, &picture)).or(spots.first()).ok_or_else(no_room)?;
    image::imageops::overlay(&mut picture, &spot.image, spot.x, spot.y);
    // Must be recognizable afterwards, or the report could be stamped again.
    if is_on(spot, &picture) { Ok(Some(picture)) } else { Err(no_room()) }
}

/// The places for a stamp on a page, the usual one first and then further up. Always the same for
/// the same page, so that a stamp is found again.
fn page_spots(stamp: &Ready, report: (u32, u32), page: (u32, u32)) -> Vec<Ready> {
    let ratio = f64::from(page.0) / f64::from(report.0.max(1));
    let scaled = |n: i64| (n as f64 * ratio).round() as i64;
    let (w, h) = (scaled(stamp.image.width().into()).max(1), scaled(stamp.image.height().into()).max(1));
    let image = if (w, h) == (stamp.image.width().into(), stamp.image.height().into()) {
        stamp.image.clone()
    } else {
        image::imageops::resize(&stamp.image, w as u32, h as u32, image::imageops::FilterType::Lanczos3)
    };
    let lowest = i64::from(page.1) - scaled(i64::from(report.1) - stamp.y);
    let step = (h / 2).max(1);
    (0..)
        .map(|n| lowest - n * step)
        .take_while(|y| *y >= 0)
        .map(|y| Ready { name: stamp.name.clone(), x: scaled(stamp.x), y, image: image.clone() })
        .collect()
}

/// Nothing is printed where the stamp would go.
fn is_blank(stamp: &Ready, picture: &RgbaImage) -> bool {
    stamp.image.enumerate_pixels().all(|(x, y, _)| {
        let at = (u32::try_from(stamp.x + i64::from(x)), u32::try_from(stamp.y + i64::from(y)));
        matches!(at, (Ok(x), Ok(y)) if picture.get_pixel_checked(x, y).is_some_and(|p| p.0[..3].iter().all(|c| *c > 230)))
    })
}

fn recycle(file: &Path) -> Result<(), String> {
    let file = file.to_path_buf();
    // On its own thread: it sets up COM in a way that clashes with the text recognition.
    std::thread::spawn(move || trash::delete(file).map_err(|e| e.to_string()))
        .join()
        .unwrap_or_else(|_| Err("eroare la Coșul de reciclare".into()))
}

fn same_name(a: &str, b: &str) -> bool {
    normalize(a).trim() == normalize(b).trim()
}

/// Whether nearly all the ink of the stamp is already in its place on the picture.
fn is_on(stamp: &Ready, picture: &RgbaImage) -> bool {
    let (mut ink, mut found) = (0u32, 0u32);
    for (x, y, pixel) in stamp.image.enumerate_pixels() {
        let alpha = i32::from(pixel[3]);
        // How it looks on white paper.
        let seen = [0, 1, 2].map(|c| 255 - (255 - i32::from(pixel[c])) * alpha / 255);
        if seen.iter().all(|c| *c > 190) {
            continue;
        }
        ink += 1;
        let at = (u32::try_from(stamp.x + i64::from(x)), u32::try_from(stamp.y + i64::from(y)));
        if let (Ok(x), Ok(y)) = at
            && let Some(there) = picture.get_pixel_checked(x, y)
            && (0..3).all(|c| (i32::from(there[c]) - seen[c]).abs() <= 60)
        {
            found += 1;
        }
    }
    ink >= 50 && f64::from(found) >= f64::from(ink) * 0.85
}

fn open(file: &Path) -> image::ImageResult<RgbaImage> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(file)?.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut picture = image::DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    Ok(picture.to_rgba8())
}

fn save(picture: RgbaImage, file: &Path) -> image::ImageResult<()> {
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        return picture.save_with_format(file, image::ImageFormat::Png);
    }
    let out = BufWriter::new(fs::File::create(file)?);
    let picture = image::DynamicImage::ImageRgba8(picture).to_rgb8();
    image::codecs::jpeg::JpegEncoder::new_with_quality(out, 95).encode_image(&picture)
}

fn file_name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// "raport (1).png" next to "raport.png", as the stamp app does.
fn free_name(file: &Path) -> PathBuf {
    let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, extension) = (part(file.file_stem()), part(file.extension()));
    (1..).map(|n| file.with_file_name(format!("{stem} ({n}).{extension}"))).find(|p| !p.exists()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::{self, tests::{brakes, gas, words}};
    use image::Rgba;

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);

    /// Two stamps with thin blue lines, and a folder with a brake, a gas and a diagnosis report.
    fn setup() -> (tempfile::TempDir, Stamper, CarFolder) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("app");
        fs::create_dir_all(dir.join("stamps")).unwrap();
        for (id, step) in [("a1", 7), ("b2", 5)] {
            let lines = |x: u32, y: u32| if (x + y) % step < 2 { Rgba([40, 40, 130, 230]) } else { Rgba([0, 0, 0, 0]) };
            RgbaImage::from_fn(60, 40, lines).save(dir.join("stamps").join(format!("{id}.png"))).unwrap();
        }
        let config = r#"{"stamps":[
            {"id":"a1","name":"Ionuț","x":100,"y":80,"width":60,"height":40,"scale":150.0},
            {"id":"b2","name":"Maria","x":110,"y":90}],"explorerMenu":true}"#;
        fs::write(dir.join("config.json"), config).unwrap();
        let car = root.path().join("B01ABC");
        fs::create_dir_all(&car).unwrap();
        let diagnosis = words(&[(0., 0., 9., 9., "Raport de diagnostic al vehicolului")]);
        let list = [
            ("raport_1_1.png", brakes("B01ABC", "1", "Admis")),
            ("Raport_1_2.jpg", gas("B01ABC", "1")),
            ("raport_1_3.png", diagnosis),
            ("altceva.png", gas("B01ABC", "1")),
        ];
        let reports = list.map(|(name, text)| {
            save(RgbaImage::from_pixel(400, 300, WHITE), &car.join(name)).unwrap();
            (car.join(name), reports::parse(&text).unwrap())
        });
        let folder = CarFolder { path: car, plate: None, reports: reports.into() };
        (root, stamper(&dir), folder)
    }
    fn stamper(dir: &Path) -> Stamper {
        Stamper { dir: dir.into(), discard: |f| fs::remove_file(f).map_err(|e| e.to_string()), done: HashSet::new() }
    }
    fn bytes(folder: &CarFolder) -> Vec<Vec<u8>> {
        folder.reports.iter().map(|(f, _)| fs::read(f).unwrap()).collect()
    }

    #[test]
    fn stamps_the_test_reports_once_with_the_inspectors_own_stamp() {
        let (_root, mut stamper_1, folder) = setup();
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::File::options().write(true).open(&folder.reports[0].0).unwrap().set_modified(time).unwrap();
        let before = bytes(&folder);
        // The name differs only in case and diacritics.
        assert_eq!(stamper_1.stamp(&folder, Some("IONUT ")), (3, None));
        let after = bytes(&folder);
        assert!((0..3).all(|n| before[n] != after[n]));
        assert_eq!(before[3], after[3], "other pictures stay as they are");
        assert_eq!(fs::metadata(&folder.reports[0].0).unwrap().modified().unwrap(), time);
        assert_eq!(fs::read_dir(&folder.path).unwrap().count(), 4);

        let stamps = stamper_1.load().unwrap();
        assert_eq!(stamps[0].image.dimensions(), (90, 60));
        for (file, _) in &folder.reports[..3] {
            let picture = open(file).unwrap();
            assert!(is_on(&stamps[0], &picture) && !is_on(&stamps[1], &picture));
        }
        // Not again: not now, not after a restart, not for another inspector, not without one.
        assert_eq!(stamper_1.stamp(&folder, Some("Ionuț")), (0, None));
        for inspector in [Some("Ionuț"), Some("Maria"), None] {
            assert_eq!(stamper(&stamper_1.dir).stamp(&folder, inspector), (0, None));
        }
        assert_eq!(bytes(&folder), after);
    }

    #[test]
    fn stamps_the_diagnosis_pages_in_the_corner_and_beside_the_text() {
        let (root, mut stamper, folder) = setup();
        // Twice as wide as the reports, and upright. The second has text in the usual place.
        let plain = RgbaImage::from_pixel(800, 1200, WHITE);
        let mut text = plain.clone();
        (200..800).for_each(|x| text.put_pixel(x, 800, Rgba([0, 0, 0, 255])));
        let inbox = root.path().join("inbox");
        fs::create_dir_all(&inbox).unwrap();
        let files = [inbox.join("2026-12-18_18-10-17_1.png"), inbox.join("2026-12-18_18-10-17_2.png")];
        plain.save(&files[0]).unwrap();
        text.save(&files[1]).unwrap();

        let (pages, problem) = stamper.pages(&files, &folder, Some("Ionuț"));
        assert_eq!(problem, None);
        let ink = |png: &[u8], before: &RgbaImage| {
            let now = image::load_from_memory(png).unwrap().to_rgba8();
            let changed = now.enumerate_pixels().filter(|(x, y, p)| before.get_pixel(*x, *y) != *p).map(|(x, y, _)| (x, y));
            changed.fold((u32::MAX, u32::MAX, 0, 0), |a, (x, y)| (a.0.min(x), a.1.min(y), a.2.max(x), a.3.max(y)))
        };
        let near = |found: (u32, u32, u32, u32), wanted: [u32; 4]| {
            let found = [found.0, found.1, found.2, found.3];
            assert!(found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 4), "{found:?} {wanted:?}");
        };
        // On the report 90 x 60 at 100, 80 of 400 x 300: here 180 x 120, 440 above the bottom.
        near(ink(pages[0].as_ref().unwrap(), &plain), [200, 760, 379, 879]);
        near(ink(pages[1].as_ref().unwrap(), &text), [200, 640, 379, 759]);

        // In the folder they are left alone; one that came without a stamp gets it there.
        fs::write(folder.path.join("2026-12-18_18-10-17_1.png"), pages[0].as_ref().unwrap()).unwrap();
        fs::write(folder.path.join("2026-12-18_18-10-17_2.png"), pages[1].as_ref().unwrap()).unwrap();
        plain.save(folder.path.join("2026-12-18_18-10-17_3.png")).unwrap();
        assert_eq!(stamper.stamp(&folder, Some("Ionuț")), (4, None));
        assert_eq!(super::Stamper { done: HashSet::new(), ..stamper }.stamp(&folder, Some("Maria")), (0, None));

        let (_root, stamper, mut folder) = setup();
        assert!(matches!(stamper.pages(&files, &folder, None), (pages, Some(_)) if pages == [None, None]));
        folder.reports.clear();
        assert!(matches!(stamper.pages(&files, &folder, Some("Ionuț")), (pages, Some(_)) if pages == [None, None]));
    }

    #[test]
    fn changes_nothing_when_the_stamp_is_not_certain() {
        let (_root, mut stamper, folder) = setup();
        let before = bytes(&folder);
        for inspector in [None, Some("Altcineva"), Some("")] {
            assert!(matches!(stamper.stamp(&folder, inspector), (0, Some(_))));
        }
        stamper.discard = |_| Err("blocat".into());
        assert!(matches!(stamper.stamp(&folder, Some("Maria")), (0, Some(text)) if text.contains("blocat")));
        // Saved for a larger page.
        let config = r#"{"stamps":[{"id":"a1","name":"Maria","x":380,"y":80}]}"#;
        fs::write(stamper.dir.join("config.json"), config).unwrap();
        assert!(matches!(stamper.stamp(&folder, Some("Maria")), (0, Some(text)) if text.contains("nu încape")));
        fs::remove_file(stamper.dir.join("config.json")).unwrap();
        assert!(matches!(stamper.stamp(&folder, Some("Maria")), (0, Some(_))));
        assert_eq!(bytes(&folder), before);
        assert_eq!(fs::read_dir(&folder.path).unwrap().count(), 4);
    }

    #[test]
    fn says_which_buttons_have_no_stamp() {
        let (_root, stamper, _) = setup();
        assert_eq!(stamper.missing(["Ionut", "Maria", "Dan"].into_iter()), HashSet::from(["Dan".to_string()]));
    }
}
