//! Speech arrives at 16 to 24 kHz; the mixer runs at 48 kHz.

use std::f64::consts::PI;

const REACH: f64 = 16.0;

/// Windowed-sinc resampling of a whole mono clip.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() || from == 0 {
        return input.to_vec();
    }
    let step = f64::from(from) / f64::from(to);
    // When going down, cut everything the new rate cannot hold.
    let cutoff = (1.0 / step).min(1.0);
    let reach = (REACH / cutoff).ceil() as i64;
    let count = (input.len() as f64 / step).round() as usize;
    (0..count)
        .map(|i| {
            let centre = i as f64 * step;
            let first = centre.floor() as i64 - reach + 1;
            (first..first + 2 * reach)
                .filter_map(|n| {
                    let sample = *input.get(usize::try_from(n).ok()?)?;
                    let distance = centre - n as f64;
                    let x = PI * distance * cutoff;
                    let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                    let window = 0.5 + 0.5 * (PI * distance / reach as f64).cos();
                    Some(f64::from(sample) * sinc * window * cutoff)
                })
                .sum::<f64>() as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::testing::level_at;
    use super::*;

    fn sine(hz: f32, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn keeps_pitch_and_level_without_images() {
        let out = resample(&sine(1_000.0, 16_000, 16_000), 16_000, 48_000);
        assert_eq!(out.len(), 48_000);
        assert!((level_at(&out, 1_000.0) - 1.0).abs() < 0.03);
        assert!(
            level_at(&out, 15_000.0) < 0.01,
            "mirror image of the tone leaked through"
        );
    }

    #[test]
    fn going_down_removes_what_does_not_fit() {
        let out = resample(&sine(30_000.0, 96_000, 96_000), 96_000, 48_000);
        assert!(level_at(&out, 18_000.0) < 0.02);
    }

    #[test]
    fn handles_empty_and_equal_rates() {
        assert!(resample(&[], 16_000, 48_000).is_empty());
        assert_eq!(resample(&[0.5, 0.25], 48_000, 48_000), vec![0.5, 0.25]);
    }
}
