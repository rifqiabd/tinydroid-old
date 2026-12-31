//! What a camera of the computer sees, handed on as the camera of a phone does it (java/tinydroid/Cameras.java and OldCamera.java have the rest). The sensor of a phone lies across: its
//! picture is wide, and stands upright only after a quarter of a turn. Apps know that and turn it. So a picture that is upright already is laid down first, and of a wide one the part in
//! the middle is taken that a phone held upright would see.
use super::view::*;
use super::*;
use crate::gfx::paint::Bmp;
use crate::video::{Frame, Shot};

/// A picture of the camera: brightness, then U and V in turns, each of them for four points. `full`: brightness goes from 0 to 255, not from 16 to 235.
#[derive(Default)]
pub struct Seen { pub w: usize, pub h: usize, pub full: bool, pub px: Vec<u8> }
/// The newest one, and what was made of it so far: (width, height, quarters, mirrored)
#[derive(Default)]
pub struct Lens { seen: Seen, made: Vec<((usize, usize, u8, bool), Rc<Shot>)> }

/// For each of `n` places along an edge: the two samples of the line of `of` between which it lies (`from` is where the part begins that is `len` long), and how near it is to the second one (of 256)
fn places(n: usize, from: f32, len: f32, of: usize, back: bool) -> Vec<(u32, u32, i32)> {
    (0..n).map(|i| {
        let i = if back { n - 1 - i } else { i };
        let at = (from + (i as f32 + 0.5) * len / n as f32 - 0.5).clamp(0., (of - 1) as f32);
        let k = at as usize;
        (k as u32, (k + 1).min(of - 1) as u32, ((at - k as f32) * 256.) as i32)
    }).collect()
}
/// One plane: samples of `src` (`step` from one to the next, `line` from line to line) where `a` (along a line of the result) and `b` (from line to line) say. `lies`: the lines of the result are columns of the source.
fn fill(out: *mut u8, stride: usize, src: &[u8], step: usize, line: usize, a: &[(u32, u32, i32)], b: &[(u32, u32, i32)], lies: bool, tone: &[u8; 256]) {
    let (along, down) = if lies { (line, step) } else { (step, line) };
    for (y, &(b0, b1, bf)) in b.iter().enumerate() {
        let (b0, b1) = (b0 as usize * down, b1 as usize * down);
        // SAFETY: `out` has a line of `stride` bytes for each of `b`, and `a` is no longer than that (`laid`)
        let o = unsafe { std::slice::from_raw_parts_mut(out.add(y * stride), a.len()) };
        for (o, &(a0, a1, af)) in o.iter_mut().zip(a) {
            let (a0, a1) = (a0 as usize * along, a1 as usize * along);
            let s = |i: usize| src[i] as i32;
            let (p, q) = (s(a0 + b0) * (256 - af) + s(a1 + b0) * af, s(a0 + b1) * (256 - af) + s(a1 + b1) * af);
            *o = tone[((p * (256 - bf) + q * bf + 0x8000) >> 16) as usize];
        }
    }
}
/// Half as wide and half as high, so that points in between are not lost where a small picture is made of a big one
fn half(s: &Seen) -> Seen {
    let (w, h) = (s.w / 4 * 2, s.h / 4 * 2);
    let mut px = Vec::with_capacity(w * h * 3 / 2);
    let mean = |i: usize, n: usize| ((s.px[i] as u32 + s.px[i + n] as u32 + s.px[i + s.w] as u32 + s.px[i + s.w + n] as u32 + 2) / 4) as u8;
    for y in 0..h { for x in 0..w { px.push(mean(2 * y * s.w + 2 * x, 1)); } }
    let c = s.w * s.h;
    for y in 0..h / 2 { for x in 0..w { px.push(mean(c + 2 * y * s.w + (x / 2 * 4 + x % 2), 2)); } }
    Seen { w, h, full: s.full, px }
}
/// A picture of w x h (both even) that is upright after `turn` quarters clockwise. `mirror`: then left and right are the other way round.
pub fn laid(s: &Seen, w: usize, h: usize, turn: u8, mirror: bool) -> Rc<Shot> {
    let lies = turn & 1 != 0;
    let (uw, uh) = if lies { (h, w) } else { (w, h) };
    // the part in the middle that has this shape
    let cut = |s: &Seen| { let (sw, sh) = (s.w as f32, s.h as f32); let cw = sw.min(sh * uw as f32 / uh as f32); (cw, sh.min(sw * uh as f32 / uw as f32)) };
    let mut smaller = None;
    while { let s = smaller.as_ref().unwrap_or(s); cut(s).0 >= 2. * uw as f32 && s.w >= 8 && s.h >= 8 } { smaller = Some(half(smaller.as_ref().unwrap_or(s))); }
    let s = smaller.as_ref().unwrap_or(s);
    let (cw, ch) = cut(s);
    let (l, t) = ((s.w as f32 - cw) / 2., (s.h as f32 - ch) / 2.);
    let f = Frame::empty(w, w, h);
    let out = f.px.as_ptr() as *mut u8;
    // which way the columns and the lines of the upright picture go in this one
    let (flip_x, flip_y) = match turn & 3 { 0 => (false, false), 1 => (true, false), 2 => (true, true), _ => (false, true) };
    let flip_x = flip_x != mirror;
    let (y_of, c_of): ([u8; 256], [u8; 256]) = if s.full { let t = std::array::from_fn(|i| i as u8); (t, t) } else {
        (std::array::from_fn(|i| ((i as i32 - 16) * 255 / 219).clamp(0, 255) as u8), std::array::from_fn(|i| (128 + (i as i32 - 128) * 255 / 224).clamp(0, 255) as u8))
    };
    for p in 0..3 {
        let (k, (o, stride)) = ((p > 0) as usize, f.plane(p));
        let (src, step) = if p == 0 { (&s.px[..], 1) } else { (&s.px[s.w * s.h + p - 1..], 2) };
        let (x, y) = (places(uw >> k, l / (1 + k) as f32, cw / (1 + k) as f32, s.w >> k, flip_x), places(uh >> k, t / (1 + k) as f32, ch / (1 + k) as f32, s.h >> k, flip_y));
        let (a, b) = if lies { (&y, &x) } else { (&x, &y) };
        // SAFETY: the plane has room for all of its lines, and nobody else has this picture yet
        fill(unsafe { out.add(o) }, stride, src, step, s.w, a, b, lies, if p == 0 { &y_of } else { &c_of });
    }
    f.shot().part([0, 0, w, h], true, false)
}
impl Lens {
    fn take(&mut self, w: i32, h: i32, turn: i32, mirror: bool) -> Option<Rc<Shot>> {
        if self.seen.px.is_empty() || w < 2 || h < 2 || w > 8192 || h > 8192 { return None; }
        let k = (w as usize & !1, h as usize & !1, turn as u8 & 3, mirror);
        if let Some(m) = self.made.iter().find(|m| m.0 == k) { return Some(m.1.clone()); }
        let f = laid(&self.seen, k.0, k.1, k.2, k.3);
        self.made.push((k, f.clone()));
        Some(f)
    }
}
fn surf(vm: &Vm, o: Ref) -> Option<SurfRc> { let h = if o == 0 { 0 } else { vm.get_field(o, "mNativeObject") as usize }; if h == 0 { return None; } let s = unsafe { &*(h as *const SurfRc) }.clone(); let there = { let s = s.borrow(); s.id != 0 && !s.dead }; there.then_some(s) }

/// "This surface has been given up", as a number of Linux
const GONE: u64 = -19i32 as u32 as u64;
fn what(s: &Surf) -> [i32; 4] { let (k, f) = match &s.line { Some(l) => (0, l.fmt), None => ((s.st == 0) as i32 + 1, 0) }; [k, s.w, s.h, f] }

pub fn register(n: &mut Nats) {
    n.class("Landroid/hardware/Camera;");
    for s in ["getNumberOfCameras", "_getCameraInfo", "native_setup", "native_release", "native_autoFocus", "native_cancelAutoFocus", "native_getParameters", "native_setParameters", "native_takePicture", "_addCallbackBuffer", "_enableShutterSound", "_startFaceDetection", "_stopFaceDetection", "_stopPreview", "enableFocusMoveCallback",
        "setHasPreviewCallback", "setPreviewCallbackSurface", "getAudioRestriction", "setAudioRestriction", "lock", "unlock", "reconnect", "previewEnabled", "setDisplayOrientation", "setPreviewSurface", "setPreviewTexture", "startPreview", "startSmoothZoom", "stopSmoothZoom"] { n.n(s, |vm, a| super::codec::ours(vm, a, "Ltinydroid/OldCamera;")); }
    n.class("Landroid/hardware/camera2/impl/CameraMetadataNative;");
    for s in ["nativeAllocate", "nativeAllocateCopy", "nativeClose", "nativeDump", "nativeGetAllVendorKeys", "nativeGetEntryCount", "nativeGetTagFromKey", "nativeGetTagFromKeyLocal", "nativeGetTypeFromTag", "nativeGetTypeFromTagLocal", "nativeIsEmpty", "nativeReadFromParcel", "nativeReadValues", "nativeSetupGlobalVendorTagDescriptor", "nativeSwap",
        "nativeWriteToParcel", "nativeWriteValues"] { n.n(s, |vm, a| super::codec::ours(vm, a, "Ltinydroid/CameraData;")); }

    // what the framework wants to know about the surfaces that an app hands to a camera
    n.class("Landroid/hardware/camera2/legacy/LegacyCameraDevice;");
    n.n("nativeDetectSurfaceType", |vm, a| Ok(surf(vm, a.r(0)).map_or(GONE, |s| match what(&s.borrow()) { [0, _, _, super::hard::JPEG] => 0x21, [0, _, _, f] => f as u32 as u64, _ => 0x22 })));
    n.n("nativeDetectSurfaceDataspace", |vm, a| Ok(surf(vm, a.r(0)).map_or(GONE, |s| match what(&s.borrow()) { [0, _, _, super::hard::JPEG] => 0x8c2_0000, _ => 0 })));
    n.n("nativeDetectSurfaceDimens", |vm, a| { let Some(s) = surf(vm, a.r(0)) else { return Ok(GONE) }; let [_, w, h, _] = what(&s.borrow()); vm.heap.w32(a.r(1), 8, w as u32); vm.heap.w32(a.r(1), 12, h as u32); Ok(0) });
    n.n("nativeDetectSurfaceUsageFlags", |vm, a| Ok(surf(vm, a.r(0)).map_or(GONE, |s| match what(&s.borrow())[0] { 0 => 3, 1 => 0x100, _ => 0x900 })));
    n.n("nativeGetSurfaceId", |vm, a| Ok(surf(vm, a.r(0)).map_or(0, |s| s.borrow().id)));

    n.class("Ltinydroid/Cameras;");
    n.n("there", |vm, _| Ok(vm.host.cameras() as u64));
    n.n("open", |vm, a| Ok(vm.host.film(a.u(0), a.i(1).max(0) as u32, a.i(2).max(0) as u32) as u64));
    n.n("off", |vm, _| { vm.host.cut(); vm.ext.fw.lens = Lens::default(); Ok(0) });
    // 1: there is a new picture, 0: not yet, -1: the camera is gone, or somebody else has it
    n.n("look", |vm, _| {
        let l = &mut vm.ext.fw.lens;
        match vm.host.filmed(&mut l.seen) { Ok(true) => { l.made.clear(); Ok(1) } Ok(false) => Ok(0), Err(e) => { vm.host.log(5, "camera", &e); Ok(-1i32 as u32 as u64) } }
    });
    // who shows what comes into this surface? 0: an ImageReader, 1: a SurfaceTexture, 2: the screen; -1: nobody any more
    n.n("what", |vm, a| { let v = surf(vm, a.r(0)).map_or([-1, 0, 0, 0], |s| what(&s.borrow())); Ok(vm.arr_ints(&v) as u64) });
    n.n("room", |vm, a| { let now = vm.host.now(); Ok(surf(vm, a.r(0)).map_or(true, |s| s.borrow().line.as_ref().map_or(true, |l| !l.full(now))) as u64) });
    n.n("size", |vm, _| { let s = &vm.ext.fw.lens.seen; let v = [s.w as i32 & !1, s.h as i32 & !1]; Ok(vm.arr_ints(&v) as u64) });
    // surface, time, width, height, how it lies, mirrored, turned by whoever shows it
    n.n("put", |vm, a| {
        let Some(s) = surf(vm, a.r(0)) else { return Ok(0) };
        let Some(f) = vm.ext.fw.lens.take(a.i(3), a.i(4), a.i(5), a.z(6)) else { return Ok(0) };
        let turn = a.u(7) as u8 & 3;
        queue_at(vm, &s, Rc::new(Bmp::video(if turn != 0 { f.turned(turn) } else { f })), a.j(1));
        Ok(1)
    });
    // width, height, how it lies, mirrored, quality
    n.n("jpeg", |vm, a| {
        let Some(f) = vm.ext.fw.lens.take(a.i(0), a.i(1), a.i(2), a.z(3)) else { return Ok(0) };
        let (b, mut all) = (Bmp::video(f), vec![]);
        let (w, h) = (b.w as usize, b.h as usize);
        let mut l = vec![0u32; w];
        for y in 0..h { b.line(y as i32, &mut l); all.extend_from_slice(&l); }
        let j = crate::gfx::jpeg::encode(w, h, a.i(4).clamp(1, 100), &|x, y| all[y * w + x]);
        Ok(vm.arr_bytes(&j) as u64)
    });
    // the same for the surface of an ImageReader: it gets the file
    n.n("file", |vm, a| {
        let Some(s) = surf(vm, a.r(0)) else { return Ok(0) };
        let d = vm.heap.bytes(a.r(3)).to_vec();
        queue_at(vm, &s, Rc::new(Bmp::with(d.len() as i32, 1, crate::gfx::paint::Fmt::A8, d)), a.j(1));
        Ok(1)
    });
    // brightness, then V and U in turns (NV21), or V and then U (YV12), as the first cameras of Android give it to apps
    n.n("bytes", |vm, a| {
        let (w, h) = (a.i(1) as usize & !1, a.i(2) as usize & !1);
        let Some(f) = vm.ext.fw.lens.take(a.i(1), a.i(2), a.i(3), false) else { return Ok(0) };
        let planar = a.z(4);
        // (lines of YV12 are multiples of 16 long)
        let (ls, cs) = if planar { (w.next_multiple_of(16), (w.next_multiple_of(16) / 2).next_multiple_of(16)) } else { (w, w) };
        let need = ls * h + if planar { cs * h } else { w * h / 2 };
        if a.r(0) == 0 || vm.heap.len(a.r(0)) as usize != need && (vm.heap.len(a.r(0)) as usize) < need { return Ok(0); }
        let o = vm.heap.bytes(a.r(0));
        let ((_, st), (u, c), (v, _)) = (f.plane(0), f.plane(1), f.plane(2));
        for y in 0..h { o[y * ls..][..w].copy_from_slice(&f.px[y * st..][..w]); }
        for y in 0..h / 2 {
            let (u, v) = (&f.px[u + y * c..][..w / 2], &f.px[v + y * c..][..w / 2]);
            if planar { o[ls * h + y * cs..][..w / 2].copy_from_slice(v); o[ls * h + cs * h / 2 + y * cs..][..w / 2].copy_from_slice(u); }
            else { for (o, (u, v)) in o[ls * h + y * w..][..w].chunks_exact_mut(2).zip(u.iter().zip(v)) { (o[0], o[1]) = (*v, *u); } }
        }
        Ok(1)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 64 x 32, each quarter with a brightness of its own: 50 60 over 70 80, and the left half blue
    fn four() -> Seen {
        let (w, h) = (64, 32);
        let mut px: Vec<u8> = (0..w * h).map(|i| [50, 60, 70, 80][(i % w >= w / 2) as usize + 2 * (i / w >= h / 2) as usize]).collect();
        px.extend((0..w * h / 2).map(|i| if i % 2 == 1 { 128 } else if i % w < w / 2 { 200 } else { 90 }));
        Seen { w, h, full: true, px }
    }
    fn corners(f: &Shot) -> [u8; 4] { let (_, st) = f.plane(0); let [_, _, w, h] = f.crop; [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)].map(|(x, y)| f.px[y * st + x]) }
    #[test]
    fn lies_as_it_should() {
        let s = four();
        assert_eq!(corners(&laid(&s, 64, 32, 0, false)), [50, 60, 70, 80]);
        assert_eq!(corners(&laid(&s, 64, 32, 0, true)), [60, 50, 80, 70]);
        assert_eq!(corners(&laid(&s, 64, 32, 2, false)), [80, 70, 60, 50]);
        // laid down: a quarter clockwise puts the last line on the left, so what is upright then has its left edge at the bottom now... and the other way round
        assert_eq!(corners(&laid(&s, 64, 32, 1, false)), [60, 80, 50, 70]);
        assert_eq!(corners(&laid(&s, 64, 32, 3, false)), [70, 50, 80, 60]);
    }
    /// Whatever way it lies, turned upright it shows the same
    #[test]
    fn upright_again() {
        for mirror in [false, true] {
            let want = if mirror { [60, 50, 80, 70] } else { [50, 60, 70, 80] };
            for turn in 0..4u8 {
                let b = Bmp::video(laid(&four(), 48, 32, turn, mirror).turned(turn));
                let mut l = vec![0u32; b.w as usize];
                let mut at = |x: i32, y: i32| { b.line(y, &mut l); l[x as usize] >> 8 & 255 };
                let got = [at(1, 1), at(b.w - 2, 1), at(1, b.h - 2), at(b.w - 2, b.h - 2)];
                let mut order: Vec<usize> = (0..4).collect(); order.sort_by_key(|i| want[*i]);
                // (green has something of the colour in it, but the two on one side have the same colour)
                let (left, right) = if mirror { ((1, 3), (0, 2)) } else { ((0, 2), (1, 3)) };
                assert!(got[left.0] < got[left.1] && got[right.0] < got[right.1], "turn {turn} mirror {mirror}: {got:?} {order:?}");
                assert!(got[left.0] != got[right.0]);
            }
        }
    }
    #[test]
    fn colours_and_sizes() {
        let s = four();
        // blue stays on the left, also where the picture gets much smaller, and in the middle of a part
        for (w, h) in [(64, 32), (16, 8), (8, 8), (30, 40), (128, 96)] {
            let f = laid(&s, w, h, 0, false);
            let ((u, c), (v, _)) = (f.plane(1), f.plane(2));
            assert_eq!((f.px[u], f.px[u + w / 2 - 1], f.px[v]), (200, 90, 128), "{w}x{h}");
            assert_eq!(c, w / 2);
            assert_eq!(f.crop, [0, 0, w, h]);
        }
        // brightness from 16 to 235 becomes 0 to 255
        let mut dark = four(); dark.full = false; dark.px[..64 * 32].iter_mut().enumerate().for_each(|(i, p)| *p = if i % 64 < 32 { 16 } else { 235 });
        let f = laid(&dark, 64, 32, 0, false);
        assert_eq!((f.px[0], f.px[63]), (0, 255));
    }
}
