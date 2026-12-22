use super::{native::Key, Mode};
#[derive(Debug, PartialEq)]
pub enum Action {
    Start(Mode),
    Cancel,
    Finish,
}
#[derive(Default)]
pub struct Gesture {
    down: Option<u64>,

    holding: bool,
}
impl Gesture {
    /// A chord is down but the grace period has not elapsed yet.
    pub fn pending(&self) -> bool {
        self.down.is_some() && !self.holding
    }
    pub fn poll(&mut self, now: u64) -> Option<Action> {
        // Allow Ctrl + Win + another key to pass through before opening the mic.
        if !self.holding && self.down.is_some_and(|t| now.saturating_sub(t) >= 120) {
            self.holding = true;
            return Some(Action::Start(Mode::Hold));
        }
        None
    }
    pub fn edge(&mut self, key: Key, pressed: bool, now: u64) -> Option<Action> {
        if key == Key::Interrupt {
            self.down = None;
            return std::mem::take(&mut self.holding).then_some(Action::Cancel);
        }
        if pressed {
            self.down.get_or_insert(now);
            return None;
        }
        let start = self.down.take()?;
        if !std::mem::take(&mut self.holding) {
            return None;
        }
        Some(if now.saturating_sub(start) >= 200 {
            Action::Finish
        } else {
            Action::Cancel
        })
    }
}
#[cfg(test)]
mod tests {
    use super::{Action::*, Key::*, Mode::*, *};
    #[test]
    fn double_tap_never_leaves_mic_on() {
        let mut g = Gesture::default();
        assert_eq!(g.edge(Chord, true, 1), None);
        assert_eq!(g.edge(Chord, false, 81), None);
        assert_eq!(g.edge(Chord, true, 210), None);
        assert_eq!(g.edge(Chord, false, 230), None);
        assert_eq!(g.edge(Chord, true, 999), None);
        assert_eq!(g.edge(Chord, false, 1010), None);
    }
    #[test]
    fn hold_and_release() {
        let mut g = Gesture::default();
        assert_eq!(g.edge(Chord, true, 100), None);
        assert_eq!(g.poll(219), None);
        assert_eq!(g.poll(220), Some(Start(Hold)));
        assert_eq!(g.poll(260), None);
        assert_eq!(g.edge(Chord, false, 300), Some(Finish));
    }
    #[test]
    fn repeated_holds_always_finish() {
        let mut g = Gesture::default();
        for start in [0, 300, 600] {
            assert_eq!(g.edge(Chord, true, start), None);
            assert_eq!(g.poll(start + 120), Some(Start(Hold)));
            assert_eq!(g.edge(Chord, false, start + 201), Some(Finish));
            assert_eq!(g.poll(start + 250), None);
        }
    }
    #[test]
    fn pending_only_during_grace_period() {
        let mut g = Gesture::default();
        assert!(!g.pending());
        g.edge(Chord, true, 0);
        assert!(g.pending());
        g.poll(120);
        assert!(!g.pending());
        g.edge(Chord, false, 400);
        assert!(!g.pending());
    }
    #[test]
    fn extra_key_cancels() {
        let mut g = Gesture::default();
        g.edge(Chord, true, 0);
        assert_eq!(g.edge(Interrupt, true, 50), None);
        assert_eq!(g.poll(300), None);
        g.edge(Chord, true, 400);
        g.poll(550);
        assert_eq!(g.edge(Interrupt, true, 610), Some(Cancel));
        assert_eq!(g.edge(Chord, false, 700), None);
    }
}
