//! What counts as "one tap": a media key, or a raw report from the headset, learned from the user.
use std::time::{Duration, Instant};

pub const PLAY_PAUSE: u32 = 0xB3;
/// Next, previous, stop, play/pause: the keys a tap could be set to send.
pub const MEDIA_KEYS: [u32; 4] = [0xB0, 0xB1, 0xB2, PLAY_PAUSE];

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
