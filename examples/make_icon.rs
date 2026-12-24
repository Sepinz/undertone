//! Writes the icon that Windows shows for the program file:
//! `cargo run --example make_icon`

use image::ExtendedColorType::Rgba8;
use image::codecs::ico::{IcoEncoder, IcoFrame};

fn main() -> anyhow::Result<()> {
    let frames = [16, 20, 24, 32, 40, 48, 64, 128, 256]
        .map(|size| IcoFrame::as_png(&undertone::icon::draw(size), size, size, Rgba8));
    let frames = frames.into_iter().collect::<Result<Vec<_>, _>>()?;
    let file = std::fs::File::create("assets/undertone.ico")?;
    IcoEncoder::new(file).encode_images(&frames)?;
    Ok(())
}
