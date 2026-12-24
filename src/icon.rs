//! The app's icon: water with the voice line under it. It is drawn, so every
//! size is sharp and the window and the program file always match.

const WATER: [u8; 3] = [26, 104, 110];
const SKY: [u8; 3] = [217, 228, 224];
const VOICE: [u8; 3] = [255, 138, 101];
/// Points per pixel side, for smooth edges.
const FINE: u32 = 4;

/// The colour at a point of a 64 by 64 icon, or nothing outside the circle.
fn color_at(x: f32, y: f32) -> Option<[u8; 3]> {
    if (x - 32.0).hypot(y - 32.0) > 31.5 {
        return None;
    }
    let surface = 24.0 + (x * 0.2).sin() * 3.0;
    let voice = 42.0 + (x * 0.55).sin() * 2.5;
    let on_line = (y - voice).abs() < 2.6 && (13.0..51.0).contains(&x);
    Some(match (on_line, y > surface) {
        (true, _) => VOICE,
        (false, true) => WATER,
        (false, false) => SKY,
    })
}

/// RGBA pixels of a square icon.
pub fn draw(size: u32) -> Vec<u8> {
    let step = 64.0 / (size * FINE) as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for (y, x) in (0..size).flat_map(|y| (0..size).map(move |x| (y, x))) {
        let points = (0..FINE * FINE).filter_map(|i| {
            let fine_x = (x * FINE + i % FINE) as f32 + 0.5;
            let fine_y = (y * FINE + i / FINE) as f32 + 0.5;
            color_at(fine_x * step, fine_y * step)
        });
        let (sum, count) = points.fold(([0u32; 3], 0u32), |(sum, count), color| {
            let sum = [0, 1, 2].map(|c| sum[c] + u32::from(color[c]));
            (sum, count + 1)
        });
        rgba.extend(sum.map(|total| (total / count.max(1)) as u8));
        rgba.push((count * 255 / (FINE * FINE)) as u8);
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_round_and_shows_the_voice_line() {
        for size in [16, 64, 256] {
            let rgba = draw(size);
            assert_eq!(rgba.len(), (size * size * 4) as usize);
            assert_eq!(rgba[3], 0, "the corner is see-through");
            let (pixels, _) = rgba.as_chunks::<4>();
            assert!(
                pixels
                    .iter()
                    .any(|p| p[0] > 200 && p[2] < 140 && p[3] == 255)
            );
        }
    }
}
