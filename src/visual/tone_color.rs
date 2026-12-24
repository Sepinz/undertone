//! A color for a tone. Doubling a tone about 40 times gives a number that is
//! also the frequency of a color. That is a playful match, not physics: sound
//! and light are different things.

use super::Shades;

const LIGHT_SPEED: f64 = 299_792_458.0;
/// The slowest light we count as visible, 750 nanometres.
const DEEPEST_RED: f64 = 400e12;

struct Light {
    octaves: u32,
    nanometres: f64,
}

fn light_of(hz: f32) -> Light {
    let hz = f64::from(hz.max(1.0));
    let octaves = (DEEPEST_RED / hz).log2().ceil().max(0.0) as u32;
    Light {
        octaves,
        nanometres: LIGHT_SPEED / (hz * 2f64.powi(octaves as i32)) * 1e9,
    }
}

/// What a screen can show that comes closest, 0..=1.
fn seen_as(nanometres: f64) -> [f32; 3] {
    let nm = nanometres as f32;
    match nm {
        ..440.0 => [(440.0 - nm.max(380.0)) / 60.0, 0.0, 1.0],
        ..490.0 => [0.0, (nm - 440.0) / 50.0, 1.0],
        ..510.0 => [0.0, 1.0, (510.0 - nm) / 20.0],
        ..580.0 => [(nm - 510.0) / 70.0, 1.0, 0.0],
        ..645.0 => [1.0, (645.0 - nm) / 65.0, 0.0],
        _ => [1.0, 0.0, 0.0],
    }
}

fn name_of(nanometres: f64) -> &'static str {
    match nanometres {
        ..450.0 => "violet",
        ..495.0 => "blue",
        ..570.0 => "green",
        ..590.0 => "yellow",
        ..620.0 => "orange",
        _ => "red",
    }
}

/// Calm shades of the color that belongs to a tone.
pub fn shades(hz: f32) -> Shades {
    let pure = seen_as(light_of(hz).nanometres);
    // Softened, because strong pure red is hard on the eyes.
    let shade = |grey: f32, softness: f32, light: f32| {
        pure.map(|c| ((c + (grey - c) * softness) * light * 255.0) as u8)
    };
    [
        shade(0.35, 0.60, 0.17),
        shade(0.35, 0.55, 0.46),
        shade(0.55, 0.58, 0.88),
        shade(0.95, 0.78, 0.97),
    ]
}

pub fn explain(hz: f32) -> String {
    let light = light_of(hz);
    format!(
        "{} Hz raised {} octaves lands on {} light ({:.0} nm). A playful match, not a proven effect.",
        (hz * 10.0).round() / 10.0,
        light.octaves,
        name_of(light.nanometres),
        light.nanometres
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_tones_land_on_their_colors() {
        for (hz, octaves, nanometres, name) in [
            (174.0, 42, 391.8, "violet"),
            (285.0, 41, 478.4, "blue"),
            (396.0, 40, 688.5, "red"),
            (432.0, 40, 631.2, "red"),
            (528.0, 40, 516.4, "green"),
            (639.0, 40, 426.7, "violet"),
            (741.0, 39, 735.9, "red"),
            (963.0, 39, 566.3, "green"),
        ] {
            let light = light_of(hz);
            assert_eq!(light.octaves, octaves, "{hz}");
            assert!((light.nanometres - nanometres).abs() < 0.1, "{hz}");
            assert_eq!(name_of(light.nanometres), name, "{hz}");
        }
    }

    #[test]
    fn every_tone_gives_shades_from_dark_to_light() {
        for hz in 20..=2000 {
            let light = light_of(hz as f32).nanometres;
            assert!((374.0..=750.0).contains(&light), "{hz} {light}");
            let sums = shades(hz as f32).map(|c| c.iter().map(|v| u32::from(*v)).sum::<u32>());
            assert!(
                sums.windows(2).all(|pair| pair[0] < pair[1]),
                "{hz} {sums:?}"
            );
        }
    }
}
