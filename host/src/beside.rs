//! Other windows of this device: each shows one app, in a process of its own (`--beside N`), as the first window does. They are parts of the one device that has started them and no devices
//! of their own: they have its storage, there are never more than a few, none has a home screen or an adb of its own, and an app is open only once, wherever that is.
//! Who is there is said by locks on files in `.open` of the storage folder, which the system lets go of when a process ends, however it ends:
//! `device` belongs to the first window, a number to each of the others, and the name of an APK to whoever shows that app.
use crate::os;
use std::fs::{File, OpenOptions};
use std::sync::atomic::*;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tinydroid_core::machine::Machine;

/// So many beside the first one. A part of the program, as the one device is: there is no option for it
pub const MOST: u32 = 3;
/// Which of them this process is; 0: the first window
static WHICH: AtomicU32 = AtomicU32::new(0);
static HELD: Mutex<Vec<(String, File)>> = Mutex::new(vec![]);
pub fn number() -> u32 { WHICH.load(Ordering::Relaxed) }
pub fn side() -> bool { number() != 0 }
fn file(data: &str, name: &str) -> String { format!("{data}/.open/{name}") }
/// The APK of what is opened ("<apk> <intent>"), as a name for a file. None: the home screen, which only the first window has
fn key(open: &str) -> Option<String> { let a = open.split(' ').next()?; (!a.is_empty() && a != "/system/app/home.apk").then(|| format!("app{}", a.replace(['/', '\\', ':'], "-"))) }
/// Try to get a lock, for so long. Err: somebody else has it
fn get(data: &str, name: &str, most: u64) -> Result<File, ()> {
    let _ = std::fs::create_dir_all(format!("{data}/.open"));
    let (p, t) = (file(data, name), Instant::now());
    loop {
        if let Ok(f) = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&p) { if f.try_lock().is_ok() { return Ok(f); } }
        if t.elapsed() >= Duration::from_millis(most) { return Err(()); }
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn hold(name: &str, f: File) { HELD.lock().unwrap().push((name.into(), f)); }

/// `--beside n`: is this process a part of the device that runs, and of the one with this storage? Otherwise it ends here.
pub fn join(n: u32, data: &str) {
    let no = |why: &str| -> ! { eprintln!("--beside: {why}"); std::process::exit(crate::one::TAKEN) };
    if !(1..=MOST).contains(&n) { no("there is no such window"); }
    if !os::one::part() { no("no device has started this"); }
    WHICH.store(n, Ordering::Relaxed);
    // (the first window lets go of it for a moment when it changes to another app)
    let t = Instant::now();
    while get(data, "device", 0).is_ok() { if t.elapsed() > Duration::from_secs(10) { no("this is not the storage of the device"); } std::thread::sleep(Duration::from_millis(50)); }
    match get(data, &n.to_string(), 3000) { Ok(f) => hold(&n.to_string(), f), Err(()) => no("this window is there already") }
}
/// This process shows that app from now on. False: another window does, and this one may not.
pub fn show(data: &str, open: &str) -> bool {
    if !side() { match get(data, "device", 3000) { Ok(f) => hold("device", f), Err(()) => eprintln!("the lock on the storage folder is not to be had, so there are no other windows") } }
    let Some(k) = key(open) else { return !side() };
    match get(data, &k, 3000) { Ok(f) => { hold(&k, f); true } Err(()) => false }
}
/// The next process in this window needs them.
pub fn let_go() { HELD.lock().unwrap().clear(); }
/// Does another window show this app? `front`: then it comes to the front.
pub fn elsewhere(data: &str, open: &str, front: bool) -> bool {
    let Some(k) = key(open) else { return false };
    if HELD.lock().unwrap().iter().any(|h| h.0 == k) || !std::path::Path::new(&file(data, &k)).exists() || get(data, &k, 0).is_ok() { return false; }
    #[cfg(windows)]
    if front { if let Some(w) = std::fs::read_to_string(file(data, &format!("{k}.window"))).ok().and_then(|s| s.trim().parse().ok()) { os::window::to_front(w); } }
    let _ = front;
    true
}
/// The window of this process, for whoever wants to bring it to the front
#[cfg(windows)]
pub fn window(data: &str, open: &str, w: isize) { if let Some(k) = key(open) { let _ = std::fs::write(file(data, &format!("{k}.window")), w.to_string()); } }

/// Open an app in a window of its own. `more`: what that process has to know beside what programs of apps know. Ok: its number
pub fn open(data: &str, app: &str, more: &[String], port: Option<u16>) -> Result<u32, &'static str> {
    if side() || key(app).is_none() || elsewhere(data, app, true) { return Err(""); }
    let n = (1..=MOST).find(|n| get(data, &n.to_string(), 0).is_ok()).ok_or(tinydroid_core::tr!("There are too many windows. Close one first."))?;
    let mut c = std::process::Command::new(std::env::current_exe().map_err(|_| "")?);
    c.args(["--beside", &n.to_string(), "--open", app, "--age", "1"]).args(crate::prog::WITH.get().into_iter().flatten()).args(more).stdin(std::process::Stdio::null());
    if let Some(p) = port { c.args(["--serve", &(p + n as u16).to_string()]); }
    // these are for one process alone
    for n in ["TINYDROID_PID", "TINYDROID_CPU", "TINYDROID_HEAP", "TINYDROID_WROTE", "TINYDROID_LEFT", "TINYDROID_SAY"] { c.env_remove(n); }
    let p = c.spawn().map_err(|e| { eprintln!("another window: {e}"); "" })?;
    os::one::name(&p);
    eprintln!("window {n} is process {}: {app}", p.id());
    GONE.lock().unwrap().push(p);
    Ok(n)
}
/// Those that this process has started. (On Linux somebody has to ask for them once they have ended)
static GONE: Mutex<Vec<std::process::Child>> = Mutex::new(vec![]);
pub fn reap() { GONE.lock().unwrap().retain_mut(|c| matches!(c.try_wait(), Ok(None))); }

/// This process is not needed any more. (Windows: see window::end)
pub fn end(code: i32) -> ! {
    #[cfg(windows)]
    os::window::end(code as u32);
    #[cfg(unix)]
    std::process::exit(code)
}
/// In every turn of another window: without the device it is a part of nothing. The app gets the time to save, as if somebody had closed its window.
pub fn look(m: &mut Machine, data: &str) {
    /// next look; how often in a row there was no device, and nobody who has its storage; since when this window closes
    static T: Mutex<(Option<Instant>, u32, u32, Option<Instant>)> = Mutex::new((None, 0, 0, None));
    let now = Instant::now();
    let mut t = T.lock().unwrap();
    if let Some(since) = t.3 { if now - since > Duration::from_secs(3) { drop(t); crate::leave(m); end(0); } return; }
    if t.0.is_some_and(|n| now < n) { return; }
    t.0 = Some(now + Duration::from_secs(1));
    t.1 = if os::one::there() { 0 } else { t.1 + 1 };
    t.2 = if get(data, "device", 0).is_ok() { t.2 + 1 } else { 0 };
    // (another app may take a while to come where a scanner for viruses reads all of the program first)
    if t.1 < 2 && t.2 < 15 { return; }
    eprintln!("the device has ended, and so does this window of it");
    t.3 = Some(now);
    drop(t);
    m.key(0, 3, 0);
    m.key(1, 3, 0);
}
#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::key("/data/app/a.apk intent:#Intent;end").as_deref(), Some("app-data-app-a.apk"));
        assert_eq!((super::key(""), super::key("/system/app/home.apk x")), (None, None));
    }
    /// What one has nobody else gets, until it lets go of it
    #[test]
    fn once() {
        let d = std::env::temp_dir().join(format!("tinydroid-beside-{}", std::process::id()));
        let d = d.to_str().unwrap();
        let a = super::get(d, "x", 0);
        let b = super::get(d, "x", 0).is_ok();
        drop(a);
        let c = super::get(d, "x", 0).is_ok();
        std::fs::remove_dir_all(d).unwrap();
        assert!(!b && c);
    }
}
