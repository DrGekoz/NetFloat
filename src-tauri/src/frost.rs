//! A genuinely blurred desktop, captured rather than borrowed from DWM.
//!
//! Windows 11 22H2 removed the blur-behind accent, and acrylic on this build
//! either no-ops or paints an opaque tint over the blur (measured: identical
//! pixels with a white text window and a dark desktop behind, so nothing shows
//! through). Rather than ship a widget whose "blur" is a flat panel, the region
//! behind the window is captured, smoothed and blurred here, and handed to the UI
//! as an image the glass sits on.
//!
//! The capture includes our own window, so the window's own rectangle is
//! discarded first and refilled by interpolating the ring around it. After a
//! heavy blur that reconstruction is indistinguishable from the real backdrop —
//! and it costs nothing, because a blur of that radius has no detail left to
//! lose.

use std::io::Cursor;

/// Extra pixels captured around the window, so the blur has real neighbours to
/// sample instead of a hard edge at the widget's own border.
pub const MARGIN: i32 = 48;
/// Box-blur passes; two passes of radius 6 is close to a gaussian of 8 and cheap.
const BLUR_RADIUS: usize = 6;
const BLUR_PASSES: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A captured region: RGBA, top-down, opaque.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Frame {
    /// Only the tests build a frame from nothing; a real one comes from a capture.
    #[cfg(test)]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height * 4],
        }
    }

    fn at(&self, x: usize, y: usize) -> usize {
        (y * self.width + x) * 4
    }

    /// Replace `hole` (in frame coordinates) with a smooth field interpolated
    /// from the pixels just outside it: horizontally, vertically, and averaged.
    /// Blurring afterwards hides the seam completely.
    pub fn fill_hole(&mut self, hole: Rect) {
        let (x0, y0) = (hole.x.max(0) as usize, hole.y.max(0) as usize);
        let x1 = (hole.x + hole.width).min(self.width as i32).max(0) as usize;
        let y1 = (hole.y + hole.height).min(self.height as i32).max(0) as usize;
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let left_x = x0.saturating_sub(1);
        let right_x = x1.min(self.width - 1);
        let top_y = y0.saturating_sub(1);
        let bottom_y = y1.min(self.height - 1);

        for y in y0..y1 {
            for x in x0..x1 {
                let left = self.at(left_x, y);
                let right = self.at(right_x, y);
                let top = self.at(x, top_y);
                let bottom = self.at(x, bottom_y);

                let fx = (x - x0) as f64 / (x1 - x0).max(1) as f64;
                let fy = (y - y0) as f64 / (y1 - y0).max(1) as f64;

                let index = self.at(x, y);
                for channel in 0..3 {
                    let across = f64::from(self.pixels[left + channel]) * (1.0 - fx)
                        + f64::from(self.pixels[right + channel]) * fx;
                    let down = f64::from(self.pixels[top + channel]) * (1.0 - fy)
                        + f64::from(self.pixels[bottom + channel]) * fy;
                    self.pixels[index + channel] = ((across + down) / 2.0).round() as u8;
                }
                self.pixels[index + 3] = 255;
            }
        }
    }

    /// Separable box blur. Cheap, and on an 8-bit desktop capture it is
    /// indistinguishable from a gaussian once the glass wash is on top.
    pub fn blur(&mut self, radius: usize, passes: usize) {
        if radius == 0 || self.width < 2 || self.height < 2 {
            return;
        }
        let mut scratch = self.pixels.clone();
        for _ in 0..passes {
            self.blur_horizontal(radius, &mut scratch);
            self.blur_vertical(radius, &mut scratch);
        }
        for alpha in self.pixels.iter_mut().skip(3).step_by(4) {
            *alpha = 255;
        }
    }

    fn blur_horizontal(&mut self, radius: usize, scratch: &mut [u8]) {
        let width = self.width;
        let radius = radius as isize;
        for y in 0..self.height {
            let row = y * width;
            let mut sums = [0i64; 3];

            // Seed with the window centred on x = 0: [0 ..= radius], clipped.
            for i in 0..=(radius as usize).min(width - 1) {
                for c in 0..3 {
                    sums[c] += i64::from(self.pixels[(row + i) * 4 + c]);
                }
            }

            for x in 0..width {
                if x > 0 {
                    // Slide: drop the index that just left the window, add the one
                    // that just entered. Clipping at both edges keeps the sum honest.
                    let leaving = x as isize - 1 - radius;
                    if leaving >= 0 {
                        let index = (row + leaving as usize) * 4;
                        for c in 0..3 {
                            sums[c] -= i64::from(self.pixels[index + c]);
                        }
                    }
                    let entering = x as isize + radius;
                    if entering < width as isize {
                        let index = (row + entering as usize) * 4;
                        for c in 0..3 {
                            sums[c] += i64::from(self.pixels[index + c]);
                        }
                    }
                }

                let left = (x as isize - radius).max(0) as usize;
                let right = (x as isize + radius).min(width as isize - 1) as usize;
                let count = (right - left + 1) as i64;
                for c in 0..3 {
                    scratch[(row + x) * 4 + c] = (sums[c] / count).clamp(0, 255) as u8;
                }
                scratch[(row + x) * 4 + 3] = 255;
            }
        }
        self.pixels.copy_from_slice(scratch);
    }

    fn blur_vertical(&mut self, radius: usize, scratch: &mut [u8]) {
        let width = self.width;
        let height = self.height;
        let radius = radius as isize;
        for x in 0..width {
            let mut sums = [0i64; 3];

            for i in 0..=(radius as usize).min(height - 1) {
                for c in 0..3 {
                    sums[c] += i64::from(self.pixels[(i * width + x) * 4 + c]);
                }
            }

            for y in 0..height {
                if y > 0 {
                    let leaving = y as isize - 1 - radius;
                    if leaving >= 0 {
                        let index = ((leaving as usize) * width + x) * 4;
                        for c in 0..3 {
                            sums[c] -= i64::from(self.pixels[index + c]);
                        }
                    }
                    let entering = y as isize + radius;
                    if entering < height as isize {
                        let index = ((entering as usize) * width + x) * 4;
                        for c in 0..3 {
                            sums[c] += i64::from(self.pixels[index + c]);
                        }
                    }
                }

                let top = (y as isize - radius).max(0) as usize;
                let bottom = (y as isize + radius).min(height as isize - 1) as usize;
                let count = (bottom - top + 1) as i64;
                for c in 0..3 {
                    scratch[(y * width + x) * 4 + c] = (sums[c] / count).clamp(0, 255) as u8;
                }
                scratch[(y * width + x) * 4 + 3] = 255;
            }
        }
        self.pixels.copy_from_slice(scratch);
    }

    /// PNG, base64, as a data URL the UI can drop into `background-image`.
    pub fn to_data_url(&self) -> Result<String, String> {
        let mut buffer: Vec<u8> = Vec::new();
        {
            let mut encoder = png::Encoder::new(Cursor::new(&mut buffer), self.width as u32, self.height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer
                .write_image_data(&self.pixels)
                .map_err(|e| e.to_string())?;
        }
        Ok(format!("data:image/png;base64,{}", base64(&buffer)))
    }
}

/// Standard base64 with padding. Ten lines beats a dependency here.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Ask DWM for a real acrylic backdrop, in the order that actually works.
///
/// The bare `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE)` call is accepted and
/// then draws a solid material, because the composition accent policy left behind
/// by earlier attempts keeps the window opaque. Both `win-acrylic-sys` and
/// `elua-ui` (github.com/RagibHasin/win-acrylic-sys, github.com/vivaui/viva) clear
/// it first, mark the frame dark, and stop Windows painting the caption as a solid
/// band — this is that sequence, hand-rolled so it needs no crate whose `windows`
/// version has to match Tauri's.
///
/// Returns whether the final attribute call was accepted. Acceptance is not proof:
/// `tools/verify_frost.py` measures transparency and blur separately.
#[cfg(windows)]
pub fn dwm_acrylic(window: &tauri::WebviewWindow) -> bool {
    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    #[repr(C)]
    struct AccentPolicy {
        state: i32,
        flags: u32,
        gradient: u32,
        animation: u32,
    }
    #[repr(C)]
    struct WindowCompositionAttributeData {
        attribute: i32,
        data: *mut core::ffi::c_void,
        size: usize,
    }
    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }

    /// `WCA_ACCENT_POLICY`
    const ACCENT_POLICY: i32 = 19;
    /// `ACCENT_DISABLED`
    const ACCENT_DISABLED: i32 = 0;
    /// `DWMWA_USE_IMMERSIVE_DARK_MODE`
    const USE_IMMERSIVE_DARK_MODE: u32 = 20;
    /// `DWMWA_CAPTION_COLOR`, and its "let Windows decide" sentinel.
    const CAPTION_COLOR: u32 = 35;
    const COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
    /// `DWMWA_SYSTEMBACKDROP_TYPE` and `DWMSBT_TRANSIENTWINDOW`.
    const SYSTEM_BACKDROP_TYPE: u32 = 38;
    const TRANSIENT_WINDOW: i32 = 3;

    let Ok(handle) = window.hwnd() else {
        return false;
    };
    let hwnd = handle.0 as isize;

    unsafe {
        // 1. Clear whatever accent policy is in force, or DWM keeps it opaque.
        let module_name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        let user32 = GetModuleHandleW(module_name.as_ptr());
        if user32.is_null() {
            return false;
        }
        let module: HMODULE = user32;
        let entry_name = b"SetWindowCompositionAttribute\0";
        let Some(entry) = GetProcAddress(module, entry_name.as_ptr()) else {
            return false;
        };
        let set_composition: unsafe extern "system" fn(
            isize,
            *const WindowCompositionAttributeData,
        ) -> i32 = std::mem::transmute(entry);

        let mut policy = AccentPolicy {
            state: ACCENT_DISABLED,
            flags: 2,
            gradient: 0,
            animation: 0,
        };
        let data = WindowCompositionAttributeData {
            attribute: ACCENT_POLICY,
            data: &mut policy as *mut AccentPolicy as *mut core::ffi::c_void,
            size: std::mem::size_of::<AccentPolicy>(),
        };
        set_composition(hwnd, &data);

        // 2. Let the frame reach over the whole client area.
        let margins = Margins {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins);

        // 3. Dark frame, and no caption band painted over the material.
        let dark: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let caption = COLOR_DEFAULT;
        DwmSetWindowAttribute(
            hwnd,
            CAPTION_COLOR,
            &caption as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );

        // 4. And the material itself.
        let backdrop = TRANSIENT_WINDOW;
        let set = DwmSetWindowAttribute(
            hwnd,
            SYSTEM_BACKDROP_TYPE,
            &backdrop as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );

        set == 0
    }
}

#[cfg(not(windows))]
pub fn dwm_acrylic(_window: &tauri::WebviewWindow) -> bool {
    false
}

/// The primary screen, as a rect in screen coordinates.
#[cfg(windows)]
fn screen() -> Rect {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    Rect {
        x: 0,
        y: 0,
        width: width.max(1),
        height: height.max(1),
    }
}

/// Overlap of two rects, or `None` when they do not touch.
fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    if right <= x || bottom <= y {
        return None;
    }
    Some(Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

/// Capture the desktop around `area` and paint the widget's own `hole` out of it.
///
/// The capture is clamped to the screen: a widget in the bottom-right corner has
/// no desktop below it, and blitting past the screen edge returns black — which
/// shows up as a hard black band under the glass. `hole` is the window's real
/// rect in screen coordinates, so a resting pill only masks the pill.
#[cfg(windows)]
pub fn capture(area: Rect, hole: Rect) -> Result<Frame, String> {
    let expanded = Rect {
        x: area.x - MARGIN,
        y: area.y - MARGIN,
        width: area.width + MARGIN * 2,
        height: area.height + MARGIN * 2,
    };
    let outer = intersect(expanded, screen()).ok_or("capture area is off screen")?;

    let mut frame = gdi::grab(outer)?;
    if let Some(hole) = intersect(hole, outer) {
        frame.fill_hole(Rect {
            x: hole.x - outer.x,
            y: hole.y - outer.y,
            width: hole.width,
            height: hole.height,
        });
    }
    frame.blur(BLUR_RADIUS, BLUR_PASSES);
    Ok(frame)
}

#[cfg(not(windows))]
pub fn capture(_area: Rect, _hole: Rect) -> Result<Frame, String> {
    Err("desktop capture is Windows-only".into())
}

#[cfg(windows)]
mod gdi {
    use std::ffi::c_void;

    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };

    use super::{Frame, Rect};

    pub fn grab(area: Rect) -> Result<Frame, String> {
        if area.width <= 0 || area.height <= 0 {
            return Err("empty capture area".into());
        }
        let width = area.width as usize;
        let height = area.height as usize;

        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return Err("no screen device context".into());
            }
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, area.width, area.height);
            if memory.is_null() || bitmap.is_null() {
                if !memory.is_null() {
                    DeleteDC(memory);
                }
                if !bitmap.is_null() {
                    DeleteObject(bitmap as *mut c_void);
                }
                ReleaseDC(std::ptr::null_mut(), screen);
                return Err("could not create a capture surface".into());
            }

            let previous = SelectObject(memory, bitmap as *mut c_void);
            let copied = BitBlt(
                memory,
                0,
                0,
                area.width,
                area.height,
                screen,
                area.x,
                area.y,
                SRCCOPY,
            );
            SelectObject(memory, previous);

            if copied == 0 {
                DeleteObject(bitmap as *mut c_void);
                DeleteDC(memory);
                ReleaseDC(std::ptr::null_mut(), screen);
                return Err("BitBlt failed".into());
            }

            let mut buffer = vec![0u8; width * height * 4];
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: area.width,
                biHeight: -area.height, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let scanlines = GetDIBits(
                memory,
                bitmap,
                0,
                area.height as u32,
                buffer.as_mut_ptr() as *mut c_void,
                &mut info,
                DIB_RGB_COLORS,
            );

            DeleteObject(bitmap as *mut c_void);
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), screen);

            if scanlines == 0 {
                return Err("GetDIBits failed".into());
            }

            // GDI hands back BGRA; the encoder wants RGBA.
            for pixel in buffer.chunks_exact_mut(4) {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }

            Ok(Frame {
                width,
                height,
                pixels: buffer,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: usize, height: usize, fill: [u8; 3]) -> Frame {
        let mut f = Frame::new(width, height);
        for pixel in f.pixels.chunks_exact_mut(4) {
            pixel[0] = fill[0];
            pixel[1] = fill[1];
            pixel[2] = fill[2];
            pixel[3] = 255;
        }
        f
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn blur_averages_a_two_tone_image() {
        // Left half black, right half white: after a wide blur the middle is grey
        // and nothing is left of the original step.
        let mut f = Frame::new(40, 8);
        for y in 0..8 {
            for x in 0..40 {
                let value = if x < 20 { 0 } else { 255 };
                let i = (y * 40 + x) * 4;
                f.pixels[i] = value;
                f.pixels[i + 1] = value;
                f.pixels[i + 2] = value;
                f.pixels[i + 3] = 255;
            }
        }
        f.blur(6, 2);
        let middle = (4 * 40 + 20) * 4;
        assert!(
            (90..=165).contains(&f.pixels[middle]),
            "middle should be mid grey, got {}",
            f.pixels[middle]
        );
        // The extremes stay dark or light — a blur is not a wash.
        let left = (4 * 40 + 1) * 4;
        let right = (4 * 40 + 38) * 4;
        assert!(f.pixels[left] < 40, "left {}", f.pixels[left]);
        assert!(f.pixels[right] > 210, "right {}", f.pixels[right]);
    }

    #[test]
    fn blur_keeps_a_flat_image_flat() {
        // A constant frame must stay that value: any drift means the running sum
        // is unbalanced (the bug was an off-by-one leaving index).
        let mut f = frame(37, 23, [77, 88, 99]);
        f.blur(6, 2);
        for pixel in f.pixels.chunks_exact(4) {
            assert_eq!(&pixel[0..3], &[77, 88, 99]);
        }
    }

    #[test]
    fn blur_does_not_wrap_around() {
        // u8 arithmetic that underflows wraps to 255; a mid grey must never
        // produce bright speckle.
        let mut f = Frame::new(9, 5);
        for (i, pixel) in f.pixels.chunks_exact_mut(4).enumerate() {
            let value = if i % 2 == 0 { 0 } else { 255 };
            pixel[0] = value;
            pixel[1] = value;
            pixel[2] = value;
            pixel[3] = 255;
        }
        let before: i64 = f.pixels.chunks_exact(4).map(|p| i64::from(p[0])).sum();
        f.blur(3, 2);
        let after: i64 = f.pixels.chunks_exact(4).map(|p| i64::from(p[0])).sum();
        let count = (f.width * f.height) as i64;
        let mean_shift = ((after - before) as f64 / count as f64).abs();
        assert!(mean_shift < 12.0, "brightness drifted by {mean_shift}");
        // A two-tone image blurred twice is a smooth wash: nothing should survive at
        // the extremes, and nothing should have wrapped around to the other end.
        assert!(
            f.pixels.chunks_exact(4).all(|p| (25..=230).contains(&p[0])),
            "blur left hard extremes or wrapped"
        );
    }

    #[test]
    fn hole_is_filled_from_the_ring_around_it() {
        let mut f = frame(40, 40, [10, 20, 30]);
        // Paint the ring bright so the interpolated hole is evidently not zero.
        for x in 0..40 {
            for y in 0..40 {
                if x < 10 || x >= 30 || y < 10 || y >= 30 {
                    let i = (y * 40 + x) * 4;
                    f.pixels[i] = 200;
                    f.pixels[i + 1] = 120;
                    f.pixels[i + 2] = 40;
                }
            }
        }
        f.fill_hole(Rect { x: 10, y: 10, width: 20, height: 20 });
        let centre = (20 * 40 + 20) * 4;
        assert_eq!(&f.pixels[centre..centre + 3], &[200, 120, 40]);
        assert_eq!(f.pixels[centre + 3], 255);
    }

    #[test]
    fn hole_outside_the_frame_is_ignored() {
        let mut f = frame(8, 8, [1, 2, 3]);
        f.fill_hole(Rect { x: -50, y: -50, width: 10, height: 10 });
        f.fill_hole(Rect { x: 100, y: 100, width: 10, height: 10 });
        assert_eq!(&f.pixels[0..3], &[1, 2, 3]);
    }

    #[test]
    fn data_url_is_a_png() {
        let f = frame(4, 4, [9, 9, 9]);
        let url = f.to_data_url().unwrap();
        assert!(url.starts_with("data:image/png;base64,"), "{url}");
        assert!(url.len() > 40);
    }

    #[test]
    fn intersection_clamps_to_the_screen() {
        let screen = Rect { x: 0, y: 0, width: 100, height: 100 };
        let wanted = Rect { x: 80, y: 80, width: 60, height: 60 };
        assert_eq!(
            intersect(wanted, screen),
            Some(Rect { x: 80, y: 80, width: 20, height: 20 })
        );
        assert!(intersect(Rect { x: 200, y: 0, width: 10, height: 10 }, screen).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn captures_the_screen_and_returns_a_frame() {
        let area = Rect { x: 0, y: 0, width: 120, height: 80 };
        let f = capture(area, area).expect("capture");
        // Clamped to the screen, so the corner case cannot blit black.
        let expected = intersect(
            Rect {
                x: -MARGIN,
                y: -MARGIN,
                width: 120 + MARGIN * 2,
                height: 80 + MARGIN * 2,
            },
            screen(),
        )
        .unwrap();
        assert_eq!(f.width, expected.width as usize);
        assert_eq!(f.height, expected.height as usize);
        assert!(f.pixels.iter().skip(3).step_by(4).all(|a| *a == 255));
        // A blurred blit of a real desktop is never a single flat colour.
        let distinct = f.pixels.chunks_exact(4).map(|p| p[0]).collect::<std::collections::HashSet<_>>();
        assert!(distinct.len() > 1, "capture looked empty");
    }
}
