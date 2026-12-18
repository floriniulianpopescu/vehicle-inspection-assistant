//! The cars in progress and when each may be searched in ITP.
//! Times are milliseconds since 1970.

use serde::{Deserialize, Serialize};

use crate::assist::Operation;
use crate::screen::{self, Node, Process, Screen};

/// SIRAR opens the ITP 20 minutes after the Identificare save (Q-026).
pub const WAIT_MS: i64 = 20 * 60 * 1000;
const KEEP_DONE_MS: i64 = 5 * 60 * 1000;
/// An ITP may be finished on another day.
const KEEP_READY_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// SIRAR's own clock is the truth, but ignore the jitter of reading it.
const TIMER_JITTER_MS: i64 = 3_000;
/// How close two countdowns must be to count as the same car when no VIN is known.
const SAME_TIMER_MS: i64 = 20_000;
/// A car seen without its chassis number and one seen this close to it are the same car:
/// two identifications cannot be saved within a minute.
const SAME_SAVE_MS: i64 = 60_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Car {
    pub id: u64,
    /// The plate, typed by the inspector or found with the photos. Empty until then.
    pub label: String,
    /// Kept until the ITP is saved, to fill in the second search.
    pub civ: Option<String>,
    pub vin: Option<String>,
    pub ready_at: i64,
    pub alerted: bool,
    pub done_at: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Board {
    pub cars: Vec<Car>,
}

impl Board {
    /// Takes in what one SIRAR window shows. Returns true if the cars changed.
    /// `op` is that window's operation. It starts over at each login, in the menu (also
    /// after "Renunță"), and at a search for another car.
    pub fn observe(&mut self, op: &mut Operation, screen: &Screen, nodes: &[Node], front: bool, now: i64) -> bool {
        if matches!(screen, Screen::Login | Screen::Menu) {
            *op = Operation::default();
            return false;
        }
        let process = screen::process(screen, nodes);
        if *screen == Screen::Search {
            let other = process.is_some() && op.process.is_some() && process != op.process;
            if op.past_search || other {
                *op = Operation::default();
            }
        } else if !matches!(screen, Screen::Timer { .. }) {
            op.past_search = true;
        }
        // Only a search may change it: an ITP never turns into an Identificare.
        op.process = op.process.or(process);
        note_car(op, screen, nodes);
        match screen {
            Screen::IdentificationSaved if !op.identification_saved && op.process != Some(Process::Itp) => {
                op.identification_saved = true;
                self.start(op, now + WAIT_MS);
                true
            }
            // In the background SIRAR's countdown may stand still, so it is not trusted.
            Screen::Timer { seconds_left } if front => self.correct(op, now, now + seconds_left * 1000),
            Screen::ItpSaved => self.finish(op, now),
            _ => false,
        }
    }

    pub fn current(&mut self, op: &Operation) -> Option<&mut Car> {
        let vin = op.vin.as_deref()?;
        self.cars.iter_mut().find(|c| c.done_at.is_none() && c.vin.as_deref() == Some(vin))
    }

    fn start(&mut self, op: &Operation, ready_at: i64) {
        if let Some(car) = self.current(op) {
            car.ready_at = ready_at;
            car.alerted = false;
            if op.civ.is_some() {
                car.civ = op.civ.clone();
            }
            return;
        }
        let unnamed = self.cars.iter_mut().find(|c| {
            c.done_at.is_none() && c.vin.is_none() && (c.ready_at - ready_at).abs() < SAME_SAVE_MS
        });
        let car = match unnamed {
            Some(car) => car,
            None => self.push(ready_at),
        };
        car.ready_at = ready_at;
        car.civ = op.civ.clone();
        car.vin = op.vin.clone();
    }

    fn correct(&mut self, op: &Operation, now: i64, ready_at: i64) -> bool {
        let car = if op.vin.is_some() {
            self.current(op)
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
            // Only a saved Identificare adds a car.
            None => false,
        }
    }

    fn finish(&mut self, op: &Operation, now: i64) -> bool {
        let Some(car) = self.current(op) else { return false };
        car.done_at = Some(now);
        car.civ = None;
        car.vin = None;
        true
    }

    fn push(&mut self, ready_at: i64) -> &mut Car {
        let id = self.cars.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        self.cars.push(Car {
            id,
            label: String::new(),
            civ: None,
            vin: None,
            ready_at,
            alerted: false,
            done_at: None,
        });
        let last = self.cars.len() - 1;
        &mut self.cars[last]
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

fn note_car(op: &mut Operation, screen: &Screen, nodes: &[Node]) {
    if *screen == Screen::Search
        && let Some(civ) = screen::civ(nodes)
    {
        op.civ = Some(civ);
    }
    let Some(number) = screen::chassis_number(nodes) else { return };
    if screen::is_vin(&number) || op.unsure_vin.as_deref() == Some(&number) {
        op.vin = Some(number.clone());
    }
    op.unsure_vin = Some(number);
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

    fn search(civ: &str, vin: &str) -> Vec<Node> {
        vec![node(Kind::Edit, "Serie CIV", civ), node(Kind::Edit, "Număr identificare", vin)]
    }
    fn see(board: &mut Board, op: &mut Operation, screen: Screen, now: i64) -> bool {
        board.observe(op, &screen, &[], true, now)
    }
    fn look_up(board: &mut Board, op: &mut Operation, vin: &str, now: i64) {
        see(board, op, Screen::Login, now);
        board.observe(op, &Screen::Search, &search("K123456", vin), true, now);
    }
    fn identify(board: &mut Board, vin: &str, now: i64) -> Operation {
        let mut op = Operation::default();
        look_up(board, &mut op, vin, now);
        assert!(see(board, &mut op, Screen::IdentificationSaved, now));
        op
    }
    fn timer(minutes: i64, seconds: i64) -> Screen {
        Screen::Timer { seconds_left: minutes * 60 + seconds }
    }

    /// Cars A and C of session 2026-12-17_180656, with made-up numbers, in two windows.
    #[test]
    fn two_cars_in_parallel() {
        let mut board = Board::default();
        let mut one = identify(&mut board, A, 0);
        let mut two = identify(&mut board, B, 16 * MIN);
        assert_eq!(board.cars.len(), 2);
        assert_eq!((board.cars[0].ready_at, board.cars[0].civ.as_deref()), (20 * MIN, Some("K123456")));

        // Back to car A, too early: SIRAR's clock corrects ours.
        look_up(&mut board, &mut one, A, 17 * MIN);
        assert!(!see(&mut board, &mut one, timer(3, 0), 17 * MIN));
        assert!(!board.observe(&mut one, &timer(9, 0), &[], false, 17 * MIN), "background timer");
        assert!(see(&mut board, &mut one, timer(2, 50), 17 * MIN));
        assert_eq!(board.cars[0].ready_at, 17 * MIN + 170_000);
        assert_eq!(board.cars[1].ready_at, 36 * MIN);

        assert_eq!(board.tick(20 * MIN), (true, true));
        assert_eq!(board.tick(20 * MIN + 1000), (false, false));
        see(&mut board, &mut two, Screen::Unknown, 21 * MIN);
        assert!(see(&mut board, &mut one, Screen::ItpSaved, 25 * MIN));
        assert!(!see(&mut board, &mut one, Screen::ItpSaved, 25 * MIN + 1000));
        assert!(board.cars[0].done_at.is_some() && board.cars[1].done_at.is_none());
        assert_eq!((&board.cars[0].civ, &board.cars[0].vin), (&None, &None), "forgotten once saved");
        board.tick(31 * MIN);
        assert_eq!(board.cars.len(), 1);
    }

    #[test]
    fn staying_on_or_returning_to_the_saved_screen_keeps_the_first_time() {
        let mut board = Board::default();
        let mut op = identify(&mut board, A, 0);
        assert!(!see(&mut board, &mut op, Screen::IdentificationSaved, MIN));
        see(&mut board, &mut op, Screen::Unknown, 2 * MIN);
        assert!(!see(&mut board, &mut op, Screen::IdentificationSaved, 3 * MIN));
        assert_eq!((board.cars.len(), board.cars[0].ready_at), (1, 20 * MIN));
    }

    #[test]
    fn a_login_forgets_the_previous_car() {
        let mut board = Board::default();
        let mut op = identify(&mut board, A, 0);
        see(&mut board, &mut op, Screen::Login, MIN);
        // Chassis number missed this time: must not touch car A.
        assert!(see(&mut board, &mut op, Screen::IdentificationSaved, 2 * MIN));
        assert_eq!((board.cars.len(), board.cars[0].ready_at), (2, 20 * MIN));
        assert!(!see(&mut board, &mut op, Screen::ItpSaved, 3 * MIN));
    }

    #[test]
    fn a_chassis_number_read_late_is_the_same_car() {
        let (mut board, mut op) = (Board::default(), Operation::default());
        assert!(see(&mut board, &mut op, Screen::IdentificationSaved, 0));
        assert_eq!(board.cars[0].vin, None);
        identify(&mut board, A, 5_000);
        assert_eq!((board.cars.len(), board.cars[0].vin.as_deref()), (1, Some(A)));
        identify(&mut board, B, 3 * MIN);
        assert_eq!(board.cars.len(), 2);
    }

    fn page(title: &str, vin: &str) -> Vec<Node> {
        [vec![node(Kind::Text, title, "")], search("K-123456", vin)].concat()
    }

    #[test]
    fn only_an_identification_starts_a_timer() {
        let (mut board, mut op) = (Board::default(), Operation::default());
        assert!(!see(&mut board, &mut op, timer(5, 0), 0));
        // The whole ITP of a car identified earlier, with any card SIRAR may show at the end.
        identify(&mut board, A, 0);
        board.observe(&mut op, &Screen::Search, &page("ITP", A), true, 21 * MIN);
        assert_eq!((op.process, op.vin.as_deref()), (Some(Process::Itp), Some(A)));
        see(&mut board, &mut op, Screen::Unknown, 22 * MIN);
        assert!(see(&mut board, &mut op, Screen::ItpSaved, 30 * MIN));
        assert!(!see(&mut board, &mut op, Screen::IdentificationSaved, 30 * MIN));
        assert!(!see(&mut board, &mut op, timer(5, 0), 30 * MIN));
        assert_eq!(board.cars.len(), 1);
        assert!(board.cars[0].done_at.is_some());
    }

    #[test]
    fn giving_up_starts_over() {
        let mut board = Board::default();
        let mut op = Operation::default();
        let begin = |board: &mut Board, op: &mut Operation| {
            board.observe(op, &Screen::Search, &page("ITP", A), true, 0);
            see(board, op, Screen::Unknown, 0);
            op.once("x");
            op.km = Some(1);
        };
        // Back to the menu, or straight to a search, without a login in between.
        begin(&mut board, &mut op);
        see(&mut board, &mut op, Screen::Menu, 0);
        assert_eq!((op.km, op.vin.is_none(), op.once("x")), (None, true, true));
        begin(&mut board, &mut op);
        board.observe(&mut op, &Screen::Search, &page("Identificare", B), true, 0);
        assert_eq!((op.km, op.process), (None, Some(Process::Identification)));
        assert_eq!(op.vin.as_deref(), Some(B));
        assert!(see(&mut board, &mut op, Screen::IdentificationSaved, 0));
        // The time-left dialog goes back to the same search.
        let mut op = Operation::default();
        board.observe(&mut op, &Screen::Search, &page("ITP", B), true, 0);
        op.once("x");
        see(&mut board, &mut op, timer(5, 0), 0);
        board.observe(&mut op, &Screen::Search, &page("ITP", B), true, 0);
        assert!(!op.once("x"));
    }

    #[test]
    fn half_typed_chassis_is_not_used() {
        let (mut board, mut op) = (Board::default(), Operation::default());
        board.observe(&mut op, &Screen::Search, &search("", "WVWZZ"), true, 0);
        assert_eq!(op.vin, None);
        board.observe(&mut op, &Screen::Search, &search("", A), true, 1000);
        assert_eq!(op.vin.as_deref(), Some(A));
    }
}
