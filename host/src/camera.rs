//! The cameras of this computer, for core/src/fw/camera.rs. What the system has is in win/camera.rs. In builds for testing there is also one that sees a drawing (TINYDROID_CAMERA=test): something
//! light at the top left, a code to scan, red on the left and blue on the right, and a line that moves. It is made up here and cannot be anything else.
use tinydroid_core::fw::camera::Seen;

#[cfg(windows)]
use crate::os::camera as real;
#[cfg(not(windows))]
mod real {
    pub fn count() -> u32 { 0 }
    pub fn film(_: u32, _: u32, _: u32) -> bool { false }
    pub fn filmed(_: &mut super::Seen) -> Result<bool, String> { Err("there is no camera".into()) }
    pub fn cut() {}
}

#[cfg(feature = "trace")]
mod drawn {
    use super::Seen;
    use std::time::Instant;
    /// (since when, pictures so far, size)
    static ON: std::sync::Mutex<Option<(Instant, u64, usize, usize)>> = std::sync::Mutex::new(None);
    pub fn there() -> bool { static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *T.get_or_init(|| std::env::var("TINYDROID_CAMERA").is_ok_and(|v| v == "test")) }
    /// A code that says TINYDROID
    const CODE: [u32; 21] = [0x1fd37f, 0x104241, 0x17535d, 0x174e5d, 0x17585d, 0x105f41, 0x1fd57f, 0x1600, 0x1486c5, 0x1c6c13, 0xfb8fc, 0x126dab, 0x1dfed3, 0xd0700, 0x2c17f, 0x49441, 0x15c25d, 0x4ea5d, 0x1d3f5d, 0x116e41, 0x1bff7f];
    pub fn film(w: u32, h: u32) -> bool { let (w, h) = if w > 1280 || h > 720 { (1920, 1080) } else { (1280, 720) }; *ON.lock().unwrap() = Some((Instant::now(), 0, w, h)); eprintln!("camera: on {w}x{h}"); true }
    pub fn cut() { if ON.lock().unwrap().take().is_some() { eprintln!("camera: off"); } }
    pub fn filmed(to: &mut Seen) -> Result<bool, String> {
        let mut g = ON.lock().unwrap();
        let Some((since, n, w, h)) = &mut *g else { return Err("nobody looks".into()) };
        // the first one takes its time, as in a real one
        let due = (since.elapsed().as_millis() as u64).saturating_sub(200) * 30 / 1000;
        if due <= *n { return Ok(false); }
        *n = due;
        let (w, h, n) = (*w, *h, *n as usize);
        (to.w, to.h, to.full) = (w, h, true);
        to.px.clear();
        to.px.resize(w * h, 90);
        let mut area = |x: usize, y: usize, aw: usize, ah: usize, v: u8| for l in y..(y + ah).min(h) { to.px[l * w + x..l * w + (x + aw).min(w)].fill(v) };
        let u = h / 60;
        // (what a phone sees that is held upright is not much of a wide picture: all of this is in the middle)
        area(w / 2 - h / 4, h / 20, h / 4, h / 8, 230);
        area(0, h - u, n * 8 % w, u, 250);
        // the code, with a white margin
        let (cx, cy) = (w / 2 - 14 * u + u / 2, h / 2 - 14 * u + u / 2);
        area(cx, cy, 27 * u, 27 * u, 255);
        for (y, l) in CODE.iter().enumerate() { for x in 0..21 { if l >> x & 1 != 0 { area(cx + (x + 3) * u, cy + (y + 3) * u, u, u, 0); } } }
        // red on the left, blue on the right
        for _ in 0..h / 2 { for x in 0..w / 2 { to.px.extend(if x < w / 4 { [100, 200] } else { [200, 100] }); } }
        Ok(true)
    }
}
#[cfg(not(feature = "trace"))]
mod drawn {
    pub fn there() -> bool { false }
    pub fn film(_: u32, _: u32) -> bool { false }
    pub fn cut() {}
    pub fn filmed(_: &mut super::Seen) -> Result<bool, String> { Ok(false) }
}

/// TINYDROID_CAMERA=real says that there is one, whatever the list of devices says: what is said then if there is none after all can be tried without a camera
fn sworn() -> bool { cfg!(feature = "trace") && std::env::var("TINYDROID_CAMERA").is_ok_and(|v| v == "real") }
pub fn count() -> u32 { if drawn::there() || sworn() { 1 } else { real::count() } }
pub fn film(n: u32, w: u32, h: u32) -> bool { if drawn::there() { drawn::film(w, h) } else { real::film(n, w, h) } }
pub fn filmed(to: &mut Seen) -> Result<bool, String> { if drawn::there() { drawn::filmed(to) } else { real::filmed(to) } }
pub fn cut() { if drawn::there() { drawn::cut() } else { real::cut() } }
