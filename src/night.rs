//! A whole night of sound: waves of about 90 minutes from light to deep and
//! back, and a livelier beat at the very end.

const CYCLE_MINUTES: f32 = 90.0;
const WAKING_MINUTES: f32 = 5.0;
/// Waking never takes more than this part of a short night.
const MAX_WAKING_SHARE: f32 = 0.1;

/// How light the sound gets between two waves, where 0 is the start.
const LIGHTEST_AGAIN: f32 = 0.37;
/// (part of the wave, how deep). Deepest from about half to three quarters
/// of the way.
const WAVE: [(f32, f32); 8] = [
    (0.0, 0.0),
    (0.055, 0.15),
    (0.14, LIGHTEST_AGAIN),
    (0.33, 0.73),
    (0.47, 1.0),
    (0.72, 1.0),
    (0.82, 0.73),
    (1.0, LIGHTEST_AGAIN),
];
/// The middle of the deepest part of a wave.
const DEEPEST: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// 0 is how it sounds while falling asleep, 1 is deep sleep.
    pub depth: f32,
    /// Goes from 0 to 1 while the beat gets livelier at the end.
    pub waking: f32,
}

/// Whole waves only, so the night always ends on the light side.
fn waves(minutes: f32) -> f32 {
    (minutes / CYCLE_MINUTES).round().max(1.0)
}

fn wave_depth(part: f32) -> f32 {
    let after = WAVE.iter().position(|(at, _)| *at > part);
    let Some(i) = after.filter(|i| *i > 0) else {
        return LIGHTEST_AGAIN;
    };
    let ((from, low), (to, high)) = (WAVE[i - 1], WAVE[i]);
    low + (high - low) * (part - from) / (to - from)
}

/// The night at `t`, from 0 to 1, when it lasts this many minutes.
pub fn moment(t: f32, minutes: f32) -> Moment {
    let t = t.clamp(0.0, 1.0);
    let at = t * waves(minutes);
    let deep = wave_depth(at.fract());
    // Only the first wave starts from being awake.
    let deep = if at >= 1.0 {
        deep.max(LIGHTEST_AGAIN)
    } else {
        deep
    };
    let share = (WAKING_MINUTES / minutes).min(MAX_WAKING_SHARE);
    let ending = (1.0 - (1.0 - t) / share).clamp(0.0, 1.0);
    // First back to the start, then on to the livelier beat.
    Moment {
        depth: deep * (1.0 - 2.0 * ending).max(0.0),
        waking: (2.0 * ending - 1.0).max(0.0),
    }
}

/// Where the first deep sleep is, from 0 to 1.
pub fn deepest(minutes: f32) -> f32 {
    DEEPEST / waves(minutes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTHS: [f32; 6] = [0.25, 10.0, 90.0, 200.0, 480.0, 600.0];

    #[test]
    fn a_night_goes_deep_once_for_every_wave() {
        for (minutes, want) in [(20.0, 1), (90.0, 1), (450.0, 5), (480.0, 5), (600.0, 7)] {
            let deep = |i: i32| moment(i as f32 / 10_000.0, minutes).depth > 0.95;
            let times = (1..=10_000).filter(|i| deep(*i) && !deep(i - 1)).count();
            assert_eq!(times, want, "{minutes} minutes");
        }
    }

    #[test]
    fn it_starts_awake_and_ends_awake() {
        for minutes in LENGTHS {
            let [start, end] = [0.0, 1.0].map(|t| moment(t, minutes));
            assert_eq!((start.depth, start.waking), (0.0, 0.0));
            assert_eq!((end.depth, end.waking), (0.0, 1.0));
            assert_eq!(moment(deepest(minutes), minutes).depth, 1.0);
        }
    }

    #[test]
    fn waking_is_only_in_the_last_five_minutes() {
        assert_eq!(moment(474.9 / 480.0, 480.0).waking, 0.0);
        assert!(moment(479.0 / 480.0, 480.0).waking > 0.5);
    }

    #[test]
    fn nothing_ever_jumps() {
        for minutes in LENGTHS {
            let steps = 100_000;
            let all: Vec<_> = (0..=steps)
                .map(|i| moment(i as f32 / steps as f32, minutes))
                .collect();
            for two in all.windows(2) {
                assert!((two[1].depth - two[0].depth).abs() < 0.005, "{minutes}");
                assert!((two[1].waking - two[0].waking).abs() < 0.005, "{minutes}");
            }
        }
    }
}
