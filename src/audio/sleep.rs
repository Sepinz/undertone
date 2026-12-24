//! The sleep timer: how long the sound still plays, and how loud meanwhile.

use std::time::{Duration, Instant};

/// The sound gets quieter over this long before it stops.
pub const FADE: Duration = Duration::from_secs(5 * 60);
/// Turning the timer off during the fade brings the sound back over this long,
/// because a sudden return would startle someone who is nearly asleep.
const RETURN: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SleepTimer {
    length: Option<Duration>,
    end: Option<Instant>,
}

impl SleepTimer {
    /// Counts from `now` when the sound is playing, or else from the next start.
    pub fn new(length: Option<Duration>, playing: bool, now: Instant) -> Self {
        let waiting = Self { length, end: None };
        if playing {
            waiting.started(now)
        } else {
            waiting
        }
    }

    pub fn started(self, now: Instant) -> Self {
        let end = self.length.and_then(|length| now.checked_add(length));
        Self { end, ..self }
    }

    pub fn length(&self) -> Option<Duration> {
        self.length
    }

    /// `None` when no timer is running.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        self.end.map(|end| end.saturating_duration_since(now))
    }

    pub fn volume(&self, now: Instant) -> f32 {
        let (Some(left), Some(length)) = (self.left(now), self.length) else {
            return 1.0;
        };
        let fade = FADE.min(length / 2).as_secs_f32().max(0.001);
        // Squared, because ears hear a straight line as a drop at the very end.
        (left.as_secs_f32() / fade).min(1.0).powi(2)
    }
}

/// The volume after `passed`: down at once, but up only slowly.
pub fn ease(volume: f32, target: f32, passed: Duration) -> f32 {
    target.min(volume + passed.as_secs_f32() / RETURN.as_secs_f32())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn plays_normally_then_fades_to_nothing() {
        let start = Instant::now();
        let timer = SleepTimer::new(Some(MINUTE * 30), true, start);
        let volume = |minutes: u32| timer.volume(start + MINUTE * minutes);
        assert_eq!(volume(0), 1.0);
        assert_eq!(volume(25), 1.0);
        let fading: Vec<f32> = (25..=30).map(volume).collect();
        assert!(fading.is_sorted_by(|a, b| a > b), "{fading:?}");
        assert_eq!(volume(30), 0.0);
        assert_eq!(volume(99), 0.0);
        assert_eq!(timer.left(start + MINUTE * 99), Some(Duration::ZERO));
    }

    #[test]
    fn waits_for_play_and_starts_over_each_time() {
        let now = Instant::now();
        let timer = SleepTimer::new(Some(MINUTE * 15), false, now);
        assert_eq!((timer.left(now), timer.volume(now)), (None, 1.0));
        let later = now + MINUTE * 40;
        assert_eq!(timer.started(later).left(later), Some(MINUTE * 15));
        let off = SleepTimer::new(None, true, now);
        assert_eq!((off.left(now), off.volume(now)), (None, 1.0));
    }

    #[test]
    fn comes_back_slowly_but_goes_down_at_once() {
        assert_eq!(ease(1.0, 0.2, Duration::from_millis(8)), 0.2);
        let back = ease(0.1, 1.0, Duration::from_millis(400));
        assert!((back - 0.2).abs() < 1e-4, "{back}");
        assert_eq!(ease(0.1, 1.0, RETURN), 1.0);
    }
}
