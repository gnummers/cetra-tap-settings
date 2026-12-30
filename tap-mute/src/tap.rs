//! Tap reports from the Cetra Open Wireless.
//!
//! The headset sends `cc 22 43 00 00 <earbud> <taps>` on its private channel (page ff00).
//! This was worked out from one user's log. ASUS doesn't document it, and which earbud is 0
//! is an assumption.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Earbud {
    Left,
    Right,
}

#[derive(Debug, PartialEq)]
pub struct Tap {
    pub earbud: Earbud,
    pub count: u8,
}

impl Tap {
    pub fn from_report(bytes: &[u8]) -> Option<Tap> {
        match bytes {
            [0xcc, 0x22, 0x43, _, _, earbud @ (0 | 1), count @ 1..=255, ..] => Some(Tap {
                earbud: if *earbud == 0 { Earbud::Left } else { Earbud::Right },
                count: *count,
            }),
            _ => None,
        }
    }
}

/// Which earbud mutes. The numbers are the order in the drop-down, and what is saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Either = 0,
    Left = 1,
    Right = 2,
    /// Whatever "Set up tap" learned.
    Learned = 3,
}

impl Choice {
    pub fn from_number(number: u32) -> Choice {
        match number {
            1 => Choice::Left,
            2 => Choice::Right,
            3 => Choice::Learned,
            _ => Choice::Either,
        }
    }

    pub fn wants(self, tap: &Tap) -> bool {
        tap.count == 1
            && match self {
                Choice::Either => true,
                Choice::Left => tap.earbud == Earbud::Left,
                Choice::Right => tap.earbud == Earbud::Right,
                // Compared as a whole report instead.
                Choice::Learned => false,
            }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Choice::Either => "Tap either earbud once to mute or unmute.",
            Choice::Left => "Tap the left earbud once to mute or unmute.",
            Choice::Right => "Tap the right earbud once to mute or unmute.",
            Choice::Learned => "Use the tap you set up to mute or unmute.",
        }
    }
}

pub const PLAY_PAUSE: u32 = 0xB3;
/// Next, previous, stop, play/pause: the keys a tap could be set to send.
pub const MEDIA_KEYS: [u32; 4] = [0xB0, 0xB1, 0xB2, PLAY_PAUSE];

/// A tap learned with "Set up tap": a media key, or a raw report from the headset.
#[derive(Clone, Debug, PartialEq)]
pub enum Trigger {
    Key(u32),
    Report(Vec<u8>),
}

impl Trigger {
    pub fn to_text(&self) -> String {
        match self {
            Trigger::Key(key) => format!("key:{key:02x}"),
            Trigger::Report(bytes) => format!("report:{}", hex(bytes, "")),
        }
    }

    pub fn from_text(text: &str) -> Option<Trigger> {
        let (kind, value) = text.split_once(':')?;
        match kind {
            "key" => u32::from_str_radix(value, 16).ok().filter(|k| MEDIA_KEYS.contains(k)).map(Trigger::Key),
            "report" if !value.is_empty() && value.is_ascii() && value.len() % 2 == 0 => (0..value.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&value[i..i + 2], 16).ok())
                .collect::<Option<_>>()
                .map(Trigger::Report),
            _ => None,
        }
    }
}

pub fn hex(bytes: &[u8], between: &str) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(between)
}

/// Collects headset reports while the user taps. A report is only accepted when the same one
/// comes twice, with a gap, so that a stray battery or status message is not taken for a tap.
pub struct Learner {
    pub started: Instant,
    seen: Vec<(Vec<u8>, Instant)>,
}

impl Learner {
    pub const TIME: Duration = Duration::from_secs(20);
    const GAP: Duration = Duration::from_millis(900);

    pub fn new(now: Instant) -> Learner {
        Learner { started: now, seen: Vec::new() }
    }

    pub fn heard_anything(&self) -> bool {
        !self.seen.is_empty()
    }

    pub fn report(&mut self, bytes: &[u8], now: Instant) -> Option<Trigger> {
        // The first byte is the report number. All zeros after it means "button released".
        if bytes.iter().skip(1).all(|b| *b == 0) {
            return None;
        }
        match self.seen.iter().find(|(seen, _)| seen == bytes) {
            Some((_, first)) if now - *first >= Self::GAP => Some(Trigger::Report(bytes.to_vec())),
            Some(_) => None,
            None => {
                self.seen.push((bytes.to_vec(), now));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reports copied from a real headset's log, padded to full length.
    fn report(text: &str) -> Vec<u8> {
        let mut bytes: Vec<u8> = text.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
        bytes.resize(64, 0);
        bytes
    }

    #[test]
    fn each_choice_reacts_to_the_right_taps() {
        let first = Tap::from_report(&report("cc 22 43 00 00 00 01")).unwrap();
        let second = Tap::from_report(&report("cc 22 43 00 00 01 01")).unwrap();
        let triple = Tap::from_report(&report("cc 22 43 00 00 00 03")).unwrap();
        for (choice, on_first, on_second) in
            [(Choice::Either, true, true), (Choice::Left, true, false), (Choice::Right, false, true)]
        {
            assert_eq!(choice.wants(&first), on_first, "{choice:?}");
            assert_eq!(choice.wants(&second), on_second, "{choice:?}");
            assert!(!choice.wants(&triple), "three taps is the headset's own mute");
        }
    }

    #[test]
    fn other_reports_are_not_taps() {
        for text in ["cc 12 10 00 00 0f 14 01", "cc 22 43 00 00 00 00", "cc 22 43 00 00 02 01", "cc 22 01 00 00 01 01", "cc"] {
            assert_eq!(Tap::from_report(&report(text)), None, "{text}");
        }
        assert_eq!(Tap::from_report(&[0xcc, 0x22, 0x43]), None);
    }

    #[test]
    fn learns_a_report_that_repeats_after_a_gap() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut learner = Learner::new(t);
        assert_eq!(learner.report(&[2, 1], at(0)), None);
        assert_eq!(learner.report(&[2, 0], at(50)), None);
        assert_eq!(learner.report(&[2, 1], at(100)), None, "a bounce is not a second tap");
        assert_eq!(learner.report(&[204, 34, 1], at(500)), None, "a one-off status message");
        assert_eq!(learner.report(&[2, 1], at(2000)), Some(Trigger::Report(vec![2, 1])));
    }

    #[test]
    fn releases_are_never_learned() {
        let t = Instant::now();
        let mut learner = Learner::new(t);
        assert_eq!(learner.report(&[1, 0, 0], t), None);
        assert_eq!(learner.report(&[1, 0, 0], t + Duration::from_secs(3)), None);
        assert!(!learner.heard_anything());
    }

    #[test]
    fn saved_text_round_trips_and_rejects_junk() {
        for trigger in [Trigger::Key(PLAY_PAUSE), Trigger::Report(vec![1, 0xcd, 0])] {
            assert_eq!(Trigger::from_text(&trigger.to_text()), Some(trigger));
        }
        for junk in ["", "key:41", "report:", "report:1", "report:zz", "other:01"] {
            assert_eq!(Trigger::from_text(junk), None, "{junk}");
        }
    }
}
