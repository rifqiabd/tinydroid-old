//! The microphone: ten pieces of 20 ms go round, as in sound.rs. A thread opens and closes it, which takes seconds for headphones without a wire.
use super::api::*;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::SeqCst};
const N: usize = 10;
const BYTES: usize = 960 * 2;
#[repr(C)] struct Format { tag: u16, ch: u16, rate: u32, bytes: u32, align: u16, bits: u16, more: u16 }
#[repr(C)] struct Head { data: *mut u8, len: u32, rec: u32, user: usize, flags: u32, loops: u32, next: usize, res: usize }
const HEAD: u32 = std::mem::size_of::<Head>() as u32;
type Open = unsafe extern "system" fn(*mut H, u32, *const Format, usize, usize, u32) -> u32;
type Do = unsafe extern "system" fn(H, *mut Head, u32) -> u32;
type End = unsafe extern "system" fn(H) -> u32;
/// What the thread and the device share, in pages of its own: the system writes there while pages of the heap are locked. `state`: 0 while it begins, 1: it hears, below that: why not
struct Ear { h: H, end: H, open: Open, prepare: Do, add: Do, unprepare: Do, start: End, reset: End, close: End, next: usize, state: AtomicI32, users: AtomicU32, heads: [Head; N] }
static mut EAR: *mut Ear = std::ptr::null_mut();

pub fn there() -> bool {
    static mut KNOWN: Option<(std::time::Instant, bool)> = None;
    // SAFETY: only the thread of the device asks
    unsafe {
        if let Some((t, y)) = *(&raw const KNOWN) { if t.elapsed().as_millis() < 2000 { return y; } }
        let f = far("winmm.dll", c"waveInGetNumDevs");
        let y = f != 0 && std::mem::transmute::<usize, unsafe extern "system" fn() -> u32>(f)() > 0;
        KNOWN = Some((std::time::Instant::now(), y));
        y
    }
}
pub fn listen(on: bool) -> bool {
    // SAFETY: the memory is there until both have left it
    unsafe {
        let e = EAR;
        if !e.is_null() { EAR = std::ptr::null_mut(); SetEvent((*e).end); leave(e); }
        if !on { return true; }
        let f = |n: &std::ffi::CStr| far("winmm.dll", n);
        let v = [f(c"waveInOpen"), f(c"waveInPrepareHeader"), f(c"waveInAddBuffer"), f(c"waveInUnprepareHeader"), f(c"waveInStart"), f(c"waveInReset"), f(c"waveInClose")];
        if v.contains(&0) { return false; }
        let m = super::page::grab(4096 + N * BYTES);
        if m == 0 { return false; }
        let e = m as *mut Ear;
        e.write(Ear { h: 0, end: CreateEventW(0, 1, 0, std::ptr::null()), open: std::mem::transmute(v[0]), prepare: std::mem::transmute(v[1]), add: std::mem::transmute(v[2]), unprepare: std::mem::transmute(v[3]), start: std::mem::transmute(v[4]), reset: std::mem::transmute(v[5]), close: std::mem::transmute(v[6]),
            next: 0, state: AtomicI32::new(0), users: AtomicU32::new(2), heads: std::array::from_fn(|i| Head { data: (m + 4096 + i * BYTES) as *mut u8, len: BYTES as u32, rec: 0, user: 0, flags: 0, loops: 0, next: 0, res: 0 }) });
        let t = CreateThread(0, 256 << 10, listener, e as *mut _, 0x1_0000, std::ptr::null_mut());
        if t == 0 { CloseHandle((*e).end); VirtualFree(m, 0, 0x8000); return false; }
        CloseHandle(t);
        EAR = e;
        true
    }
}
unsafe fn leave(e: *mut Ear) { if (*e).users.fetch_sub(1, SeqCst) == 1 { CloseHandle((*e).end); VirtualFree(e as usize, 0, 0x8000); } }
unsafe extern "system" fn listener(a: *mut std::ffi::c_void) -> u32 {
    let e = a as *mut Ear;
    let heads = (&raw mut (*e).heads) as *mut Head;
    let r = ((*e).open)(&raw mut (*e).h, u32::MAX, &Format { tag: 1, ch: 1, rate: 48000, bytes: 96_000, align: 2, bits: 16, more: 0 }, 0, 0, 0);
    if r != 0 { (*e).state.store(-(r as i32), SeqCst); leave(e); return 0; }
    let h = (*e).h;
    for i in 0..N { ((*e).prepare)(h, heads.add(i), HEAD); ((*e).add)(h, heads.add(i), HEAD); }
    let r = ((*e).start)(h);
    (*e).state.store(if r == 0 { 1 } else { -(r as i32) }, SeqCst);
    WaitForSingleObject((*e).end, u32::MAX);
    ((*e).reset)(h);
    for i in 0..N { ((*e).unprepare)(h, heads.add(i), HEAD); }
    // a device that is gone may not give its pieces back; then their memory stays, too
    if ((*e).close)(h) == 0 { leave(e); }
    0
}
pub fn heard(to: &mut Vec<i16>) -> Result<(), String> {
    // SAFETY: as in `listen`; a piece with bit 0 in its flags belongs to this side
    unsafe {
        let e = EAR;
        if e.is_null() { return Err("nobody listens".into()); }
        let s = (*e).state.load(SeqCst);
        if s < 0 { return Err(format!("the microphone does not work: {}", -s)); }
        if s == 0 { return Ok(()); }
        for _ in 0..N {
            let b = ((&raw mut (*e).heads) as *mut Head).add((*e).next);
            if (&raw const (*b).flags).read_volatile() & 1 == 0 { break; }
            to.extend_from_slice(std::slice::from_raw_parts((*b).data as *const i16, (*b).rec as usize / 2));
            (*b).flags &= !1;
            let r = ((*e).add)((*e).h, b, HEAD);
            if r != 0 { (*b).flags |= 1; return Err(format!("the microphone is gone: {r}")); }
            (*e).next = ((*e).next + 1) % N;
        }
        Ok(())
    }
}
