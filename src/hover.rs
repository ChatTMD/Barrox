use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(160);

pub struct Fade {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}
impl Fade {
    pub fn new(from: f32, to: f32, start: Instant, duration: Duration) -> Self {
        Self {
            from,
            to,
            start,
            duration,
        }
    }
    pub fn value(&self, now: Instant) -> f32 {
        if !self.running(now) {
            return self.to;
        }
        let t =
            now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32();
        self.from + (self.to - self.from) * t * t * (3. - 2. * t)
    }
    pub fn running(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.duration
    }
}

pub struct Hover<A> {
    target: Option<A>,
    fades: Vec<(A, Fade)>,
}
impl<A> Default for Hover<A> {
    fn default() -> Self {
        Self {
            target: None,
            fades: Vec::new(),
        }
    }
}
impl<A: Copy + Eq> Hover<A> {
    pub fn set(&mut self, next: Option<A>, now: Instant) -> bool {
        if self.target == next {
            return false;
        }
        self.target = next;
        // Retarget only the affected buttons. Other fade-outs keep their end time.
        for (action, f) in &mut self.fades {
            let to = if Some(*action) == next { 1. } else { 0. };
            if f.to != to {
                *f = Fade::new(f.value(now), to, now, DURATION);
            }
        }
        self.fades.retain(|(_, f)| f.to > 0. || f.value(now) > 0.);
        if let Some(action) = next {
            if !self.fades.iter().any(|(a, _)| *a == action) {
                self.fades.push((action, Fade::new(0., 1., now, DURATION)));
            }
        }
        true
    }
    pub fn value(&self, action: A, now: Instant) -> f32 {
        self.fades
            .iter()
            .find(|(a, _)| *a == action)
            .map_or(0., |(_, f)| f.value(now))
    }
    pub fn active_value(&self, action: A, now: Instant) -> f32 {
        if self.target == Some(action) {
            self.value(action, now)
        } else {
            0.
        }
    }
    pub fn running(&self, now: Instant) -> bool {
        self.fades.iter().any(|(_, f)| f.running(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::Action;
    #[test]
    fn active_feedback_disappears_on_exit_even_while_fading() {
        for next in [None, Some(Action::Minimize)] {
            let mut h = Hover::default();
            let start = Instant::now();
            assert_eq!(h.active_value(Action::Update, start), 0.);
            h.set(Some(Action::Update), start);
            let end = start + DURATION;
            assert_eq!(h.active_value(Action::Update, end), 1.);
            h.set(next, end);
            assert_eq!(h.active_value(Action::Update, end), 0.);
            assert_eq!(h.value(Action::Update, end), 1.);
        }
    }
    #[test]
    fn interrupted_hover_reverses_without_a_jump() {
        let mut h = Hover::default();
        let a = Action::Chip("jpg");
        let b = Action::Close;
        let start = Instant::now();
        h.set(Some(a), start);
        assert_eq!(h.value(a, start), 0.);
        let mid = start + DURATION / 2;
        assert_eq!(h.value(a, mid), 0.5);
        assert!(!h.set(Some(a), mid));
        h.set(Some(b), mid);
        assert_eq!(h.value(a, mid), 0.5);
        let reverse = mid + DURATION / 2;
        assert_eq!(h.value(a, reverse), 0.25);
        assert_eq!(h.value(b, reverse), 0.5);
        h.set(Some(a), reverse);
        assert_eq!(h.value(a, reverse), 0.25);
        assert_eq!(h.value(b, reverse), 0.5);
        let end = reverse + DURATION;
        assert_eq!(h.value(a, end), 1.);
        assert_eq!(h.value(b, end), 0.);
        assert!(!h.running(end));
        h.set(None, end);
        assert!(h.running(end));
        assert_eq!(h.value(a, end + DURATION), 0.);
        assert!(!h.running(end + DURATION));
    }
}
