//! What camera.rs and usac.rs need to talk to Media Foundation: objects of COM, whose functions are called by their number.
use super::web::Guid;
use std::ffi::c_void;
pub type R = i32;
/// An object of COM: its first word leads to its functions
pub type P = *mut *const usize;
pub const NONE: P = std::ptr::null_mut();
#[link(name = "ole32")]
extern "system" { pub fn CoInitializeEx(r: usize, how: u32) -> R; pub fn CoTaskMemFree(p: *mut c_void); pub fn CoCreateInstance(class: *const Guid, outer: usize, how: u32, face: *const Guid, to: *mut P) -> R; }
pub const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> Guid { Guid::new(a, b, c, d) }
pub const MAJOR: Guid = guid(0x48eba18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]);
pub const SUBTYPE: Guid = guid(0xf7e34c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]);
/// Call function n of an object
macro_rules! com { ($o:expr, $n:expr $(, $t:ty : $a:expr)*) => {{ let o: P = $o; let f: unsafe extern "system" fn(P $(, $t)*) -> R = std::mem::transmute(*(*o).add($n)); f(o $(, $a)*) }} }
/// If something of Windows fails, that is the answer.
macro_rules! need { ($r:expr) => {{ let r: R = $r; if r < 0 { return r; } }} }
pub(crate) use {com, need};
/// An object that is given back at the end
pub struct Own(pub P);
impl Drop for Own { fn drop(&mut self) { if !self.0.is_null() { unsafe { com!(self.0, 2); } } } }
