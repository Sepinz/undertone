//! A see-through window over the whole screen that never takes a click, a key
//! press or the focus. It leaves the taskbar free.

use anyhow::{Context, Result, ensure};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, ReleaseDC, SRCCOPY, StretchDIBits,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HTTRANSPARENT, HWND_TOPMOST,
    LWA_ALPHA, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetLayeredWindowAttributes, SetWindowPos,
    SystemParametersInfoW, WM_CLOSE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

/// The picture is drawn this large and then stretched. It is too faint for the
/// difference to show, and saves most of the work.
const LONG_SIDE: i32 = 960;
/// How often to check that the screen is still the same and nothing is on top.
const CHECK: Duration = Duration::from_secs(2);
const CLASS: PCWSTR = w!("UndertoneOverScreen");

pub struct Pane {
    window: HWND,
    area: RECT,
    size: (u32, u32),
    /// Blue, green, red and an unused byte, as Windows wants them.
    pixels: Vec<u8>,
    strength: Option<u8>,
    checked: Instant,
}

extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // Only Undertone itself takes it away.
        WM_CLOSE => LRESULT(0),
        // SAFETY: passes on exactly what Windows handed to this function.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

/// Tells Windows about this kind of window, once.
fn register() -> Result<()> {
    static DONE: OnceLock<bool> = OnceLock::new();
    let done = DONE.get_or_init(|| {
        // SAFETY: asks for this program's own handle, which is always valid.
        let Ok(program) = (unsafe { GetModuleHandleW(None) }) else {
            return false;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(answer),
            hInstance: program.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // SAFETY: the name is a constant ending in a zero, and `answer` lives as
        // long as the program. Windows copies the rest.
        unsafe { RegisterClassW(&class) != 0 }
    });
    ensure!(*done, "Windows would not make a window for this.");
    Ok(())
}

/// The main screen without its taskbar.
fn work_area() -> Result<RECT> {
    let mut area = RECT::default();
    // SAFETY: this question is answered with one RECT, and `area` is one.
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut area).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }?;
    ensure!(
        area.right > area.left && area.bottom > area.top,
        "No screen was found."
    );
    Ok(area)
}

/// The size to draw at, in the shape of the screen.
fn drawn_size(area: &RECT) -> (u32, u32) {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let long = w.max(h);
    let side = |side: i32| (side * LONG_SIDE.min(long) / long).max(2) as u32;
    (side(w), side(h))
}

impl Pane {
    pub fn open() -> Result<Self> {
        register()?;
        let area = work_area()?;
        let look =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: the class was registered above, both names are constants ending
        // in a zero, and no other pointers are passed.
        let window = unsafe {
            CreateWindowExW(
                look,
                CLASS,
                w!("Undertone over the screen"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        }
        .context("Windows would not make a window for this.")?;
        let mut pane = Self {
            window,
            size: drawn_size(&area),
            area,
            pixels: Vec::new(),
            strength: None,
            checked: Instant::now(),
        };
        // Not to be seen before there is something to see.
        pane.set_strength(0.0)?;
        pane.place()?;
        Ok(pane)
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Puts the window over the screen and above all others.
    fn place(&self) -> Result<()> {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = self.area;
        // SAFETY: the window was made by this thread and lives until `drop`.
        unsafe {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }?;
        Ok(())
    }

    /// 0 cannot be seen, 1 covers everything.
    pub fn set_strength(&mut self, strength: f32) -> Result<()> {
        let strength = (strength.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.strength != Some(strength) {
            // SAFETY: the window was made by this thread and lives until `drop`.
            unsafe { SetLayeredWindowAttributes(self.window, COLORREF(0), strength, LWA_ALPHA) }?;
            self.strength = Some(strength);
        }
        Ok(())
    }

    /// `pixels` are red, green, blue and an unused byte, `size` of them.
    pub fn show(&mut self, pixels: &[u8]) -> Result<()> {
        let (w, h) = self.size;
        ensure!(
            pixels.len() == w as usize * h as usize * 4,
            "The picture has the wrong size."
        );
        self.pixels.clear();
        let swapped = pixels.as_chunks::<4>().0.iter();
        self.pixels
            .extend(swapped.flat_map(|[r, g, b, _]| [*b, *g, *r, 0]));
        let about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                // Negative: the first row is the top one.
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let area = &self.area;
        // SAFETY: `about` describes `self.pixels`, whose length was checked above:
        // `h` rows of `w` pixels of 4 bytes. The surface belongs to this thread's
        // own window and is given back right after.
        unsafe {
            let surface = GetDC(Some(self.window));
            ensure!(!surface.is_invalid(), "Windows would not let it draw.");
            StretchDIBits(
                surface,
                0,
                0,
                area.right - area.left,
                area.bottom - area.top,
                0,
                0,
                w as i32,
                h as i32,
                Some(self.pixels.as_ptr().cast()),
                &about,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ReleaseDC(Some(self.window), surface);
        }
        Ok(())
    }

    /// Answers Windows, which otherwise calls the window frozen, and follows the
    /// screen when it changes.
    pub fn look_after(&mut self) {
        let mut message = MSG::default();
        // SAFETY: `message` is a valid place for one message, and only messages
        // for this thread's window are taken.
        unsafe {
            while PeekMessageW(&mut message, Some(self.window), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        if self.checked.elapsed() < CHECK {
            return;
        }
        self.checked = Instant::now();
        // There may be no screen for a moment, like while the computer sleeps.
        if let Ok(area) = work_area() {
            self.size = drawn_size(&area);
            self.area = area;
            let _ = self.place();
        }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // SAFETY: made by this thread, and not used after this.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::GetPixel;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, WindowFromPoint};

    /// At strength 0, so nothing is seen on the screen while testing.
    #[test]
    fn it_shows_the_picture_and_lets_clicks_through() {
        let mut pane = Pane::open().unwrap();
        let (w, h) = pane.size();
        let orange = [240, 120, 10, 255].repeat(w as usize * h as usize);
        pane.show(&orange).unwrap();
        pane.look_after();
        assert!(pane.show(&orange[4..]).is_err(), "never reads too far");
        let (x, y) = (
            (pane.area.left + pane.area.right) / 2,
            (pane.area.top + pane.area.bottom) / 2,
        );
        // SAFETY: only asks about the window that `pane` keeps alive.
        let (color, under, focused) = unsafe {
            let surface = GetDC(Some(pane.window));
            let color = GetPixel(surface, 50, 50);
            ReleaseDC(Some(pane.window), surface);
            (
                color,
                WindowFromPoint(POINT { x, y }),
                GetForegroundWindow(),
            )
        };
        assert_eq!(color.0, 0x000A_78F0, "blue, green, red");
        assert_ne!(under, pane.window, "a click goes to what is below");
        assert_ne!(focused, pane.window);
    }

    #[test]
    fn it_is_drawn_in_the_shape_of_the_screen() {
        let screen = |right, bottom| RECT {
            left: 0,
            top: 0,
            right,
            bottom,
        };
        assert_eq!(drawn_size(&screen(1920, 1040)), (960, 520));
        assert_eq!(drawn_size(&screen(1080, 1920)), (540, 960));
        assert_eq!(drawn_size(&screen(800, 600)), (800, 600));
    }
}
