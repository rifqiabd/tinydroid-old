//! The microphone of this computer, for core/src/fw/mic.rs: win/mic.rs. In builds for testing TINYDROID_MIC=test is one that hears a tone of 440 Hz.
#[cfg(windows)]
use crate::os::mic as real;
#[cfg(not(windows))]
mod real {
    pub fn there() -> bool { false }
    pub fn listen(_: bool) -> bool { false }
    pub fn heard(_: &mut Vec<i16>) -> Result<(), String> { Err("there is no microphone".into()) }
}
#[cfg(feature = "trace")]
mod made {
    static ON: std::sync::Mutex<Option<(std::time::Instant, u64)>> = std::sync::Mutex::new(None);
    pub fn there() -> bool { static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *T.get_or_init(|| std::env::var("TINYDROID_MIC").is_ok_and(|v| v == "test")) }
    pub fn listen(on: bool) -> bool { eprintln!("microphone: {}", if on { "on" } else { "off" }); *ON.lock().unwrap() = on.then(|| (std::time::Instant::now(), 0)); true }
    pub fn heard(to: &mut Vec<i16>) -> Result<(), String> {
        let mut g = ON.lock().unwrap();
        let Some((t, n)) = &mut *g else { return Err("nobody listens".into()) };
        let end = t.elapsed().as_micros() as u64 * 48 / 1000;
        to.extend((*n..end).map(|i| ((i as f64 * 440. / 48000. * std::f64::consts::TAU).sin() * 10000.) as i16));
        *n = end;
        Ok(())
    }
}
#[cfg(not(feature = "trace"))]
mod made {
    pub fn there() -> bool { false }
    pub fn listen(_: bool) -> bool { false }
    pub fn heard(_: &mut Vec<i16>) -> Result<(), String> { Ok(()) }
}
pub fn there() -> bool { made::there() || real::there() }
pub fn listen(on: bool) -> bool { if made::there() { made::listen(on) } else { real::listen(on) } }
pub fn heard(to: &mut Vec<i16>) -> Result<(), String> { if made::there() { made::heard(to) } else { real::heard(to) } }
