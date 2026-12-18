//! The cars in progress and when each may be searched in ITP.
//! Times are milliseconds since 1970.

use serde::{Deserialize, Serialize};

use crate::screen::{self, Node, Screen};

/// SIRAR opens the ITP 20 minutes after the Identificare save (Q-026).
pub const WAIT_MS: i64 = 20 * 60 * 1000;
const KEEP_DONE_MS: i64 = 5 * 60 * 1000;
const KEEP_READY_MS: i64 = 12 * 60 * 60 * 1000;
/// SIRAR's own clock is the truth, but ignore the jitter of reading it.
const TIMER_JITTER_MS: i64 = 3_000;
/// How close two countdowns must be to count as the same car when no VIN is known.
const SAME_TIMER_MS: i64 = 20_000;
/// A car added by hand and one seen in SIRAR this close together are the same car:
/// two identifications cannot be saved within a minute.
const SAME_SAVE_MS: i64 = 60_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Car {
    pub id: u64,
    /// What the inspector typed, e.g. the plate. Empty until then.
    pub label: String,
    /// End of the chassis number. The full number is never stored.
    pub chassis_end: Option<String>,
    pub ready_at: i64,
    pub alerted: bool,
    pub done_at: Option<i64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub cars: Vec<Car>,
    next_id: u64,
    #[serde(skip)]
    operation: Operation,
}

/// What is known about the SIRAR operation on screen. Starts over at each login,
/// which SIRAR asks for before every operation.
#[derive(Debug, Default)]
struct Operation {
    chassis_end: Option<String>,
    /// A short (pre-1981) chassis number seen once; it may still be half typed.
    unsure: Option<String>,
    saved: bool,
}

impl Board {
    /// Takes in what is on the SIRAR screen. Returns true if the cars changed.
    pub fn observe(&mut self, screen: &Screen, nodes: &[Node], now: i64) -> bool {
        if *screen == Screen::Login {
            self.operation = Operation::default();
            return false;
        }
        self.note_chassis(nodes);
        match screen {
            Screen::IdentificationSaved if !self.operation.saved => {
                self.operation.saved = true;
                self.start(now + WAIT_MS);
                true
            }
            Screen::Timer { seconds_left } => self.correct(now, now + seconds_left * 1000),
            Screen::ItpSaved => self.finish(now),
            _ => false,
        }
    }

    fn note_chassis(&mut self, nodes: &[Node]) {
        let Some(number) = screen::chassis_number(nodes) else { return };
        if screen::is_vin(&number) || self.operation.unsure.as_deref() == Some(&number) {
            self.operation.chassis_end = Some(number[number.len().saturating_sub(6)..].to_string());
        }
        self.operation.unsure = Some(number);
    }

    fn current(&mut self) -> Option<&mut Car> {
        let end = self.operation.chassis_end.as_deref()?;
        self.cars.iter_mut().find(|c| c.done_at.is_none() && c.chassis_end.as_deref() == Some(end))
    }

    fn start(&mut self, ready_at: i64) {
        if let Some(car) = self.current() {
            car.ready_at = ready_at;
            car.alerted = false;
            return;
        }
        let chassis_end = self.operation.chassis_end.clone();
        let by_hand = self.cars.iter_mut().find(|c| {
            c.done_at.is_none() && c.chassis_end.is_none() && (c.ready_at - ready_at).abs() < SAME_SAVE_MS
        });
        if let Some(car) = by_hand {
            car.chassis_end = chassis_end;
            car.ready_at = ready_at;
        } else {
            self.push(String::new(), chassis_end, ready_at);
        }
    }

    fn correct(&mut self, now: i64, ready_at: i64) -> bool {
        let known = self.operation.chassis_end.is_some();
        let car = if known {
            self.current()
        } else {
            self.cars
                .iter_mut()
                .filter(|c| c.done_at.is_none())
                .min_by_key(|c| (c.ready_at - ready_at).abs())
                .filter(|c| (c.ready_at - ready_at).abs() <= SAME_TIMER_MS)
        };
        match car {
            Some(car) if (car.ready_at - ready_at).abs() <= TIMER_JITTER_MS => false,
            Some(car) => {
                car.ready_at = ready_at;
                car.alerted = ready_at <= now;
                true
            }
            // At 00:00 there is nothing left to wait for, so no new car.
            None if ready_at <= now => false,
            None => {
                self.start(ready_at);
                true
            }
        }
    }

    fn finish(&mut self, now: i64) -> bool {
        match self.current() {
            Some(car) => {
                car.done_at = Some(now);
                true
            }
            None => false,
        }
    }

    fn push(&mut self, label: String, chassis_end: Option<String>, ready_at: i64) {
        self.next_id += 1;
        self.cars.push(Car { id: self.next_id, label, chassis_end, ready_at, alerted: false, done_at: None });
    }

    /// Added by hand, right after the inspector saved an Identificare.
    pub fn add(&mut self, label: &str, now: i64) {
        let (label, ready_at) = (tidy(label), now + WAIT_MS);
        let seen = self.cars.iter_mut().find(|c| {
            c.done_at.is_none() && c.label.is_empty() && (c.ready_at - ready_at).abs() < SAME_SAVE_MS
        });
        match seen {
            Some(car) if !label.is_empty() => car.label = label,
            _ => self.push(label, None, ready_at),
        }
    }

    pub fn rename(&mut self, id: u64, label: &str) {
        if let Some(car) = self.cars.iter_mut().find(|c| c.id == id) {
            car.label = tidy(label);
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.cars.retain(|c| c.id != id);
    }

    /// Drops old cars. Returns (anything changed, a car has just become available).
    pub fn tick(&mut self, now: i64) -> (bool, bool) {
        let before = self.cars.len();
        self.cars.retain(|c| match c.done_at {
            Some(done) => now - done < KEEP_DONE_MS,
            None => now - c.ready_at < KEEP_READY_MS,
        });
        let mut ready = false;
        for car in &mut self.cars {
            if car.done_at.is_none() && !car.alerted && car.ready_at <= now {
                car.alerted = true;
                ready = true;
            }
        }
        (ready || self.cars.len() != before, ready)
    }
}

fn tidy(label: &str) -> String {
    label.trim().chars().take(30).collect::<String>().to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Kind, tests::node};

    const A: &str = "WVWZZZ1JZ3W000001";
    const B: &str = "WVWZZZ1JZ3W000002";
    const MIN: i64 = 60_000;

    fn vin(value: &str) -> Vec<Node> {
        vec![node(Kind::Edit, "Număr identificare", value)]
    }
    fn identify(board: &mut Board, number: &str, now: i64) {
        board.observe(&Screen::Login, &[], now);
        board.observe(&Screen::Search, &vin(number), now);
        assert!(board.observe(&Screen::IdentificationSaved, &[], now));
    }
    fn timer(minutes: i64, seconds: i64) -> Screen {
        Screen::Timer { seconds_left: minutes * 60 + seconds }
    }

    /// Cars A and C of session 2026-12-17_180656, with made-up chassis numbers.
    #[test]
    fn two_cars_in_parallel() {
        let mut board = Board::default();
        identify(&mut board, A, 0);
        identify(&mut board, B, 16 * MIN);
        assert_eq!(board.cars.len(), 2);
        assert_eq!(board.cars[0].ready_at, 20 * MIN);

        // Back to car A, too early: SIRAR's clock corrects ours.
        board.observe(&Screen::Login, &[], 17 * MIN);
        board.observe(&Screen::Search, &vin(A), 17 * MIN);
        assert!(!board.observe(&timer(3, 0), &vin(A), 17 * MIN));
        assert!(board.observe(&timer(2, 50), &vin(A), 17 * MIN));
        assert_eq!(board.cars[0].ready_at, 17 * MIN + 170_000);
        assert_eq!(board.cars[1].ready_at, 36 * MIN);

        assert_eq!(board.tick(20 * MIN), (true, true));
        assert_eq!(board.tick(20 * MIN + 1000), (false, false));
        assert!(board.observe(&Screen::ItpSaved, &[], 25 * MIN));
        assert!(!board.observe(&Screen::ItpSaved, &[], 25 * MIN + 1000));
        assert!(board.cars[0].done_at.is_some() && board.cars[1].done_at.is_none());
        board.tick(31 * MIN);
        assert_eq!(board.cars.len(), 1);
    }

    #[test]
    fn staying_on_or_returning_to_the_saved_screen_keeps_the_first_time() {
        let mut board = Board::default();
        identify(&mut board, A, 0);
        assert!(!board.observe(&Screen::IdentificationSaved, &[], MIN));
        board.observe(&Screen::Unknown, &[], 2 * MIN);
        assert!(!board.observe(&Screen::IdentificationSaved, &[], 3 * MIN));
        assert_eq!(board.cars.len(), 1);
        assert_eq!(board.cars[0].ready_at, 20 * MIN);
    }

    #[test]
    fn a_login_forgets_the_previous_car() {
        let mut board = Board::default();
        identify(&mut board, A, 0);
        board.observe(&Screen::Login, &[], MIN);
        // Chassis number missed this time: must not touch car A.
        assert!(board.observe(&Screen::IdentificationSaved, &[], 2 * MIN));
        assert_eq!(board.cars.len(), 2);
        assert_eq!(board.cars[0].ready_at, 20 * MIN);
        assert!(!board.observe(&Screen::ItpSaved, &[], 3 * MIN));
    }

    #[test]
    fn added_by_hand_and_seen_in_sirar_is_one_car() {
        let mut board = Board::default();
        identify(&mut board, A, 0);
        board.add("b 01 abc", 5_000);
        assert_eq!(board.cars.len(), 1);
        assert_eq!((board.cars[0].label.as_str(), board.cars[0].ready_at), ("B 01 ABC", 20 * MIN));

        board.add("B 02 ABC", 3 * MIN);
        identify(&mut board, B, 3 * MIN + 5_000);
        assert_eq!(board.cars.len(), 2);
        assert_eq!(board.cars[1].label, "B 02 ABC");
        assert_eq!(board.cars[1].chassis_end.as_deref(), Some("000002"));
    }

    #[test]
    fn timer_adds_an_unknown_car_once() {
        let mut board = Board::default();
        assert!(board.observe(&timer(5, 0), &[], 0));
        assert!(!board.observe(&timer(4, 59), &[], 1000));
        assert_eq!(board.cars.len(), 1);
        let mut empty = Board::default();
        assert!(!empty.observe(&timer(0, 0), &[], 0));
        assert!(empty.cars.is_empty());
    }

    #[test]
    fn half_typed_chassis_is_not_used() {
        let mut board = Board::default();
        board.observe(&Screen::Search, &vin("WVWZZ"), 0);
        assert_eq!(board.operation.chassis_end, None);
        board.observe(&Screen::Search, &vin(A), 1000);
        assert_eq!(board.operation.chassis_end.as_deref(), Some("000001"));
    }

    #[test]
    fn saved_file_has_no_full_chassis_number() {
        let mut board = Board::default();
        identify(&mut board, A, 0);
        let json = serde_json::to_string(&board).unwrap();
        assert!(!json.contains(A) && json.contains("000001"));
        let loaded: Board = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.cars, board.cars);
    }
}
