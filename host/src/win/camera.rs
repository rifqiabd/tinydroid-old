//! The camera, through Media Foundation. It is only loaded when an app wants pictures; whether there is one at all is asked from the list of devices, which costs nothing. To begin takes a second or
//! more and each picture is waited for, so a thread of its own does that. It hands them over in three buffers: one is written, one is read, and the newest one lies between them. None of them is in
//! the heap: the system writes into them while pages of the heap are locked.
use super::api::*;
use super::web::Guid;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::SeqCst};
use tinydroid_core::fw::camera::Seen;

type R = i32;
/// An object of COM: its first word leads to its functions
type P = *mut *const usize;
const NONE: P = std::ptr::null_mut();
#[link(name = "ole32")]
extern "system" { fn CoInitializeEx(r: usize, how: u32) -> R; fn CoTaskMemFree(p: *mut c_void); }

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> Guid { Guid::new(a, b, c, d) }
const VIDEO_CAMERA: Guid = guid(0xe5323777, 0xf976, 0x4f5b, [0x9b, 0x55, 0xb9, 0x46, 0x99, 0xc4, 0x6e, 0x44]);
const SOURCE_TYPE: Guid = guid(0xc60ac5fe, 0x252a, 0x478f, [0xa0, 0xef, 0xbc, 0x8f, 0xa5, 0xf7, 0xca, 0xd3]);
const VIDCAP: Guid = guid(0x8ac3587a, 0x4ae7, 0x42d8, [0x99, 0xe0, 0x0a, 0x60, 0x13, 0xee, 0xf9, 0x0f]);
const MEDIA_SOURCE: Guid = guid(0x279a808d, 0xaec7, 0x40c8, [0x9c, 0x6b, 0xa6, 0xb4, 0x92, 0xc7, 0x8a, 0x66]);
const MAJOR: Guid = guid(0x48eba18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]);
const SUBTYPE: Guid = guid(0xf7e34c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]);
const VIDEO: Guid = guid(0x73646976, 0, 0x10, [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
const NV12: Guid = guid(0x3231564e, 0, 0x10, [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
const FRAME_SIZE: Guid = guid(0x1652c33d, 0xd6b2, 0x4012, [0xb8, 0x34, 0x72, 0x03, 0x08, 0x49, 0xa3, 0x7d]);
const FRAME_RATE: Guid = guid(0xc459a2e8, 0x3d2c, 0x4e44, [0xb1, 0x32, 0xfe, 0xe5, 0x15, 0x6c, 0x7b, 0xb0]);
const STRIDE: Guid = guid(0x644b4e48, 0x1e02, 0x4516, [0xb0, 0xeb, 0xc0, 0x1c, 0xa9, 0xd4, 0x9a, 0xc6]);
const RANGE: Guid = guid(0xc21b8ee5, 0xb956, 0x4071, [0x8d, 0xaf, 0x32, 0x5e, 0xdf, 0x5c, 0xab, 0x11]);
const PROCESSING: Guid = guid(0x0f81da2c, 0xb537, 0x4672, [0xa8, 0xb2, 0xa6, 0x81, 0xb1, 0x73, 0x07, 0xa3]);
/// MF_SOURCE_READER_FIRST_VIDEO_STREAM
const STREAM: u32 = 0xffff_fffc;
/// The largest picture that is taken: 1920 x 1088
const ROOM: usize = 1920 * 1088 * 3 / 2;

/// Call function n of an object
macro_rules! com { ($o:expr, $n:expr $(, $t:ty : $a:expr)*) => {{ let o: P = $o; let f: unsafe extern "system" fn(P $(, $t)*) -> R = std::mem::transmute(*(*o).add($n)); f(o $(, $a)*) }} }
/// An object that is given back at the end
struct Own(P);
impl Drop for Own { fn drop(&mut self) { if !self.0.is_null() { unsafe { com!(self.0, 2); } } } }

/// What the thread and the device share. `mid`: the buffer between them, and 4 if it is newer than what was read. `state`: 0 while it begins, 1: there are pictures, below that: why there are none any more.
/// `users`: whoever is the last one to leave gives the memory back.
struct Desk { f: [usize; 6], n: u32, w: u32, h: u32, before: H, stop: AtomicU32, users: AtomicU32, mid: AtomicU32, state: AtomicI32, sizes: [(u32, u32, u32); 3], px: usize, front: u32 }
static mut DESK: *mut Desk = std::ptr::null_mut();
/// The thread that looked last: it may still be on its way out, and the camera is not free before
static mut LAST: H = 0;

/// How many there are
pub fn count() -> u32 {
    static mut KNOWN: Option<(std::time::Instant, u32)> = None;
    // SAFETY: only the thread of the device asks
    unsafe {
        if let Some((t, n)) = *(&raw const KNOWN) { if t.elapsed().as_millis() < 2000 { return n; } }
        let n = list().unwrap_or(0);
        KNOWN = Some((std::time::Instant::now(), n));
        n
    }
}
unsafe fn list() -> Option<u32> {
    let (s, l) = (far("cfgmgr32.dll", c"CM_Get_Device_Interface_List_SizeW"), far("cfgmgr32.dll", c"CM_Get_Device_Interface_ListW"));
    if s == 0 || l == 0 { return None; }
    let s: unsafe extern "system" fn(*mut u32, *const Guid, usize, u32) -> u32 = std::mem::transmute(s);
    let l: unsafe extern "system" fn(*const Guid, usize, *mut u16, u32, u32) -> u32 = std::mem::transmute(l);
    let mut n = 0;
    if s(&mut n, &VIDEO_CAMERA, 0, 0) != 0 || n < 2 { return None; }
    let mut b = vec![0u16; n as usize + 1];
    if l(&VIDEO_CAMERA, 0, b.as_mut_ptr(), n, 0) != 0 { return None; }
    Some(b.split(|c| *c == 0).filter(|s| !s.is_empty()).count() as u32)
}
pub fn film(n: u32, w: u32, h: u32) -> bool {
    cut();
    let f = [far("mfplat.dll", c"MFStartup"), far("mfplat.dll", c"MFShutdown"), far("mfplat.dll", c"MFCreateAttributes"), far("mfplat.dll", c"MFCreateMediaType"), far("mf.dll", c"MFEnumDeviceSources"), far("mfreadwrite.dll", c"MFCreateSourceReaderFromMediaSource")];
    // (editions of Windows without media have none of them)
    if f.contains(&0) { eprintln!("camera: Media Foundation is missing"); return false; }
    // SAFETY: the memory is there until both have left it, and what both change is atomic
    unsafe {
        let m = super::page::grab(4096 + 3 * ROOM);
        if m == 0 { return false; }
        let d = m as *mut Desk;
        d.write(Desk { f, n, w, h, before: LAST, stop: AtomicU32::new(0), users: AtomicU32::new(2), mid: AtomicU32::new(1), state: AtomicI32::new(0), sizes: [(0, 0, 0); 3], px: m + 4096, front: 2 });
        LAST = CreateThread(0, 512 << 10, looker, d as *mut _, 0x1_0000, std::ptr::null_mut());
        if LAST == 0 { if (*d).before != 0 { CloseHandle((*d).before); } VirtualFree(m, 0, 0x8000); return false; }
        DESK = d;
        true
    }
}
pub fn cut() { unsafe { let d = DESK; if !d.is_null() { DESK = std::ptr::null_mut(); (*d).stop.store(1, SeqCst); leave(d); } } }
unsafe fn leave(d: *mut Desk) { if (*d).users.fetch_sub(1, SeqCst) == 1 { VirtualFree(d as usize, 0, 0x8000); } }
pub fn filmed(to: &mut Seen) -> Result<bool, String> {
    // SAFETY: as in `film`; buffer `front` belongs to this side
    unsafe {
        let d = DESK;
        if d.is_null() { return Err("nobody looks".into()); }
        if (*d).mid.load(SeqCst) & 4 == 0 {
            let s = (*d).state.load(SeqCst);
            return if s >= 0 { Ok(false) } else { Err(format!("the camera does not work: {s:08x}{}", match s as u32 { 0x8007_0005 => " (Windows does not allow it: Settings, Privacy, Camera)", 0xc00d_3704 | 0xc00d_3e85 | 0x8007_0020 => " (another program has it)", 0xc00d_3ea2 | 0xc00d_36b7 => " (it is gone)", _ => "" })) };
        }
        let i = (*d).mid.swap((*d).front, SeqCst) & 3;
        (*d).front = i;
        let (w, h, full) = (*d).sizes[i as usize];
        (to.w, to.h, to.full) = (w as usize, h as usize, full != 0);
        to.px.clear();
        to.px.extend_from_slice(std::slice::from_raw_parts(((*d).px + i as usize * ROOM) as *const u8, to.w * to.h * 3 / 2));
        Ok(true)
    }
}

unsafe extern "system" fn looker(a: *mut c_void) -> u32 {
    let d = a as *mut Desk;
    if (*d).before != 0 { WaitForSingleObject((*d).before, 5000); CloseHandle((*d).before); }
    CoInitializeEx(0, 0);
    let start: unsafe extern "system" fn(u32, u32) -> R = std::mem::transmute((*d).f[0]);
    let stop: unsafe extern "system" fn() -> R = std::mem::transmute((*d).f[1]);
    let mut r = start(0x2_0070, 1);
    if r >= 0 { r = look(d); stop(); }
    // (0 only if nobody wants it any more)
    (*d).state.store(if r < 0 { r } else { -1 }, SeqCst);
    leave(d);
    0
}
/// `if` something of Windows fails, that is why there are no pictures.
macro_rules! need { ($r:expr) => {{ let r: R = $r; if r < 0 { return r; } }} }
unsafe fn look(d: *mut Desk) -> R {
    let attributes: unsafe extern "system" fn(*mut P, u32) -> R = std::mem::transmute((*d).f[2]);
    let kind: unsafe extern "system" fn(*mut P) -> R = std::mem::transmute((*d).f[3]);
    let devices: unsafe extern "system" fn(P, *mut *mut P, *mut u32) -> R = std::mem::transmute((*d).f[4]);
    let reader: unsafe extern "system" fn(P, P, *mut P) -> R = std::mem::transmute((*d).f[5]);
    let mut a = Own(NONE);
    need!(attributes(&mut a.0, 1));
    need!(com!(a.0, 24, *const Guid: &SOURCE_TYPE, *const Guid: &VIDCAP));
    let (mut all, mut n) = (std::ptr::null_mut(), 0);
    need!(devices(a.0, &mut all, &mut n));
    let (mut source, mut r) = (Own(NONE), 0xc00d_3ea2u32 as R);
    for i in 0..n {
        let one = Own(*all.add(i as usize));
        if i == (*d).n.min(n - 1) { r = com!(one.0, 33, *const Guid: &MEDIA_SOURCE, *mut P: &mut source.0); }
    }
    if !all.is_null() { CoTaskMemFree(all as *mut _); }
    need!(r);
    let r = read(d, source.0, attributes, kind, reader);
    // without this its light stays on
    com!(source.0, 12);
    r
}
unsafe fn size(t: P) -> (u32, u32) { let mut v = 0u64; if com!(t, 8, *const Guid: &FRAME_SIZE, *mut u64: &mut v) < 0 { return (0, 0); } ((v >> 32) as u32, v as u32) }
unsafe fn read(d: *mut Desk, source: P, attributes: unsafe extern "system" fn(*mut P, u32) -> R, kind: unsafe extern "system" fn(*mut P) -> R, reader: unsafe extern "system" fn(P, P, *mut P) -> R) -> R {
    let (mut a, mut o) = (Own(NONE), Own(NONE));
    need!(attributes(&mut a.0, 1));
    need!(com!(a.0, 21, *const Guid: &PROCESSING, u32: 1));
    need!(reader(source, a.0, &mut o.0));
    // the smallest of its pictures that is big enough and comes often enough, or else the biggest
    let (mut best, mut score) = (Own(NONE), i64::MIN);
    for i in 0.. {
        let mut t = Own(NONE);
        if com!(o.0, 5, u32: STREAM, u32: i, *mut P: &mut t.0) < 0 || t.0.is_null() { break; }
        let (w, h) = size(t.0);
        let mut f = 0u64;
        com!(t.0, 8, *const Guid: &FRAME_RATE, *mut u64: &mut f);
        let fps = (f >> 32) / (f & 0xffff_ffff).max(1);
        if w < 160 || h < 120 || w as usize * h as usize * 3 / 2 > ROOM { continue; }
        let area = w as i64 * h as i64;
        let s = if fps < 14 { -1 << 40 } else if fps < 24 { -1 << 30 } else { 0 } + if w >= (*d).w && h >= (*d).h { 1 << 28 } else { 0 } + if w >= (*d).w && h >= (*d).h { -area } else { area };
        if s > score { score = s; best = t; }
    }
    if best.0.is_null() { return 0xc00d_36b4u32 as R; }
    need!(com!(o.0, 7, u32: STREAM, usize: 0, P: best.0));
    // and Windows makes of it what is wanted here
    let mut t = Own(NONE);
    need!(kind(&mut t.0));
    need!(com!(t.0, 24, *const Guid: &MAJOR, *const Guid: &VIDEO));
    need!(com!(t.0, 24, *const Guid: &SUBTYPE, *const Guid: &NV12));
    let (w, h) = size(best.0);
    com!(t.0, 22, *const Guid: &FRAME_SIZE, u64: (w as u64) << 32 | h as u64);
    if com!(o.0, 7, u32: STREAM, usize: 0, P: t.0) < 0 { com!(t.0, 19, *const Guid: &FRAME_SIZE); need!(com!(o.0, 7, u32: STREAM, usize: 0, P: t.0)); }
    let (mut now, mut back) = ((0, 0, 0, 0), 0u32);
    while (*d).stop.load(SeqCst) == 0 {
        if now.0 == 0 {
            let mut t = Own(NONE);
            need!(com!(o.0, 6, u32: STREAM, *mut P: &mut t.0));
            let ((w, h), mut line, mut range) = (size(t.0), 0u32, 0u32);
            com!(t.0, 7, *const Guid: &STRIDE, *mut u32: &mut line);
            com!(t.0, 7, *const Guid: &RANGE, *mut u32: &mut range);
            if w < 2 || h < 2 || w as usize * h as usize * 3 / 2 > ROOM { return 0xc00d_36b4u32 as R; }
            now = (w, h, if (line as i32) < w as i32 { w } else { line }, (range == 1) as u32);
        }
        let (mut which, mut flags, mut at, mut s) = (0u32, 0u32, 0i64, Own(NONE));
        need!(com!(o.0, 9, u32: STREAM, u32: 0, *mut u32: &mut which, *mut u32: &mut flags, *mut i64: &mut at, *mut P: &mut s.0));
        if flags & 3 != 0 { return 0xc00d_3ea2u32 as R; }
        // (its size has changed, and this picture has the new one)
        if flags & 0x20 != 0 { now.0 = 0; continue; }
        if s.0.is_null() { continue; }
        let mut b = Own(NONE);
        need!(com!(s.0, 41, *mut P: &mut b.0));
        let (mut p, mut len) = (std::ptr::null::<u8>(), 0u32);
        need!(com!(b.0, 3, *mut *const u8: &mut p, usize: 0, *mut u32: &mut len));
        let (w, h, line) = (now.0 as usize & !1, now.1 as usize & !1, now.2 as usize);
        // the colours begin after all lines, also after one that is cut off here
        let c = line * now.1 as usize;
        if len as usize >= c + line * (h / 2 - 1) + w {
            let o = ((*d).px + back as usize * ROOM) as *mut u8;
            for y in 0..h { std::ptr::copy_nonoverlapping(p.add(y * line), o.add(y * w), w); }
            for y in 0..h / 2 { std::ptr::copy_nonoverlapping(p.add(c + y * line), o.add((h + y) * w), w); }
            (&raw mut (*d).sizes).cast::<(u32, u32, u32)>().add(back as usize).write((w as u32, h as u32, now.3));
            back = (*d).mid.swap(back | 4, SeqCst) & 3;
            (*d).state.store(1, SeqCst);
        }
        com!(b.0, 4);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    /// There is no camera where this is tried, but a film is read in the same way: TINYDROID_FILM=<file> is one of 320 x 240 or more. All but the list of cameras is the same.
    #[test]
    fn reads_what_windows_gives() {
        let Ok(name) = std::env::var("TINYDROID_FILM") else { return };
        unsafe {
            CoInitializeEx(0, 0);
            let f = [far("mfplat.dll", c"MFStartup"), far("mfplat.dll", c"MFShutdown"), far("mfplat.dll", c"MFCreateAttributes"), far("mfplat.dll", c"MFCreateMediaType"), far("mf.dll", c"MFEnumDeviceSources"), far("mfreadwrite.dll", c"MFCreateSourceReaderFromMediaSource")];
            assert!(!f.contains(&0));
            let start: unsafe extern "system" fn(u32, u32) -> R = std::mem::transmute(f[0]);
            assert_eq!(start(0x2_0070, 1), 0);
            let m = super::super::page::grab(4096 + 3 * ROOM);
            let d = m as *mut Desk;
            d.write(Desk { f, n: 0, w: 640, h: 480, before: 0, stop: AtomicU32::new(0), users: AtomicU32::new(3), mid: AtomicU32::new(1), state: AtomicI32::new(0), sizes: [(0, 0, 0); 3], px: m + 4096, front: 2 });
            let r = look(d);
            println!("no camera: {:08x}", r);
            assert!(r < 0);
            let make: unsafe extern "system" fn(*mut P) -> R = std::mem::transmute(far("mfplat.dll", c"MFCreateSourceResolver"));
            let (mut o, mut s, mut kind) = (Own(NONE), Own(NONE), 0u32);
            assert_eq!(make(&mut o.0), 0);
            let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let r = com!(o.0, 3, *const u16: name.as_ptr(), u32: 1, usize: 0, *mut u32: &mut kind, *mut P: &mut s.0);
            assert!(r >= 0, "open: {r:08x}");
            let mut source = Own(NONE);
            assert_eq!(com!(s.0, 0, *const Guid: &MEDIA_SOURCE, *mut P: &mut source.0), 0);
            let r = read(d, source.0, std::mem::transmute(f[2]), std::mem::transmute(f[3]), std::mem::transmute(f[5]));
            com!(source.0, 12);
            println!("the end: {r:08x}, state {}", (*d).state.load(SeqCst));
            DESK = d;
            let mut seen = Seen::default();
            assert_eq!(filmed(&mut seen), Ok(true));
            println!("{}x{} full {} first {:?} colours {:?}", seen.w, seen.h, seen.full, &seen.px[..4], &seen.px[seen.w * seen.h..][..4]);
            assert_eq!(seen.px.len(), seen.w * seen.h * 3 / 2);
            assert!(filmed(&mut seen).is_ok());
            DESK = std::ptr::null_mut();
        }
    }
}
