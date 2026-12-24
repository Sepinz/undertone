//! Pictures: moving backdrops with the words on top. Drawn on the CPU, so the
//! preview and the exported video are the same picture.

pub mod backdrop;
pub mod photos;
pub mod renderer;
pub mod schedule;
pub mod show;
pub mod text;
pub mod tone_color;

/// Four colors, dark to light.
pub type Shades = [[u8; 3]; 4];

pub struct Palette {
    pub name: &'static str,
    pub colors: Shades,
}

pub const PALETTES: &[Palette] = &[
    Palette {
        name: "Tide",
        colors: [[10, 38, 48], [21, 86, 98], [94, 158, 156], [214, 226, 206]],
    },
    Palette {
        name: "Night",
        colors: [[8, 10, 28], [24, 28, 66], [62, 60, 118], [178, 170, 206]],
    },
    Palette {
        name: "Ember",
        colors: [[40, 14, 22], [116, 38, 36], [206, 98, 56], [246, 200, 142]],
    },
    Palette {
        name: "Moss",
        colors: [[16, 30, 22], [42, 72, 48], [116, 140, 84], [218, 216, 170]],
    },
    Palette {
        name: "Dawn",
        colors: [
            [52, 36, 62],
            [142, 84, 108],
            [226, 150, 132],
            [250, 222, 188],
        ],
    },
    Palette {
        name: "Ink",
        colors: [[14, 14, 16], [38, 38, 42], [84, 84, 90], [220, 218, 212]],
    },
];
