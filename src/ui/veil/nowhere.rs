//! Stands in for the window on other systems than Windows.

use anyhow::{Result, bail};

pub struct Pane;

impl Pane {
    pub fn open() -> Result<Self> {
        bail!("Showing the picture over the screen only works on Windows.")
    }

    pub fn size(&self) -> (u32, u32) {
        (2, 2)
    }

    pub fn show(&mut self, _pixels: &[u8]) -> Result<()> {
        Ok(())
    }

    pub fn set_strength(&mut self, _strength: f32) -> Result<()> {
        Ok(())
    }

    pub fn look_after(&mut self) {}
}
