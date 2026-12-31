//! The microphone: AudioRecord. The host gives 48,000 samples a second as soon as they are there, and everybody who records gets them at the rate and in the form that they want.
//! Who may record is asked in java/tinydroid/Mic.java.
use super::*;
use std::collections::VecDeque;

/// What comes from the host
const RATE: u32 = 48_000;
struct Rec { id: u64, rate: u32, ch: usize, fmt: i32, /* frames that wait at most */ cap: usize, on: bool, q: VecDeque<i16>, /* where the next sample begins in what comes next, and what is known of it already */ at: f64, sum: f64, len: f64, last: f64, frames: u64 }
#[derive(Default)]
pub struct Mic { recs: Vec<Rec>, ids: u64, new: Vec<i16>, on: bool, dead: bool }

impl Rec {
    fn new(id: u64, rate: u32, ch: usize, fmt: i32, bytes: usize) -> Rec { Rec { id, rate, ch, fmt, cap: (bytes / (ch * wide(fmt))).max(rate as usize / 10), on: false, q: VecDeque::new(), at: 0., sum: 0., len: 0., last: 0., frames: 0 } }
    /// Fewer samples: each one is the mean of those that it stands for. More of them: they lie on the line between two.
    fn take(&mut self, new: &[i16]) {
        let step = RATE as f64 / self.rate as f64;
        for s in new {
            let s = *s as f64;
            if step >= 1. {
                let mut left = 1.;
                while self.len + left >= step { let k = step - self.len; self.q.push_back(((self.sum + s * k) / step).round() as i16); left -= k; (self.sum, self.len) = (0., 0.); }
                self.sum += s * left; self.len += left;
            } else {
                while self.at < 1. { self.q.push_back((self.last + (s - self.last) * self.at).round() as i16); self.at += step; }
                self.at -= 1.;
                self.last = s;
            }
        }
        // nobody has fetched it: what is old is lost
        while self.q.len() > self.cap { self.q.pop_front(); self.frames += 1; }
    }
    /// Whole frames, as many as there are and as fit
    fn give(&mut self, to: &mut [u8]) -> usize {
        let w = wide(self.fmt);
        let n = self.q.len().min(to.len() / (w * self.ch));
        for f in to.chunks_exact_mut(w * self.ch).take(n) {
            let s = self.q.pop_front().unwrap();
            for c in f.chunks_exact_mut(w) { match self.fmt { 3 => c[0] = ((s >> 8) + 128) as u8, 4 => c.copy_from_slice(&(s as f32 / 32768.).to_ne_bytes()), _ => c.copy_from_slice(&s.to_ne_bytes()) } }
        }
        self.frames += n as u64;
        n * w * self.ch
    }
}
/// Bytes of a sample: 2 is 16 bits, 3 is 8 bits, 4 is a float
fn wide(fmt: i32) -> usize { match fmt { 3 => 1, 4 => 4, _ => 2 } }
/// What has been said since the last time goes to all who listen.
fn hear(vm: &mut Vm) {
    let m = &mut vm.ext.fw.mic;
    if !m.on { return; }
    m.new.clear();
    if let Err(e) = vm.host.heard(&mut m.new) { if !m.dead { m.dead = true; vm.host.log(5, "microphone", &e); } }
    for r in &mut m.recs { if r.on { r.take(&m.new); } }
}
/// It is on as long as somebody records.
fn see(vm: &mut Vm) {
    let m = &mut vm.ext.fw.mic;
    let want = m.recs.iter().any(|r| r.on);
    if want == m.on { return; }
    (m.on, m.dead) = (want, false);
    if !vm.host.listen(want) && want { m.dead = true; }
}
fn rec<'a>(vm: &'a mut Vm, a: A) -> Option<&'a mut Rec> { let id = vm.get_field(a.r(0), "mNativeRecorderInJavaObj"); vm.ext.fw.mic.recs.iter_mut().find(|r| id != 0 && r.id == id) }
fn set(vm: &mut Vm, a: A, on: bool) { hear(vm); if let Some(r) = rec(vm, a) { if on && !r.on { r.q.clear(); (r.at, r.sum, r.len, r.last) = (0., 0., 0., 0.); } r.on = on; } see(vm); }
fn end(vm: &mut Vm, a: A) -> NRes { if let Some(r) = rec(vm, a) { let id = r.id; vm.ext.fw.mic.recs.retain(|r| r.id != id); vm.set_field(a.r(0), "mNativeRecorderInJavaObj", 0); see(vm); } Ok(0) }

/// n bytes to a place that may move while this thread waits. Whoever blocks gets all of it, unless somebody stops the recording.
fn read(vm: &mut Vm, a: A, to: &dyn Fn(&mut Vm) -> *mut u8, n: usize, block: bool) -> Result<usize, Trap> {
    const GONE: usize = -6i32 as u32 as usize;
    hear(vm);
    let th = vm.t();
    if th.nstate == 0 { (th.nstate, th.saved) = (1, 0); }
    // (as long as nothing else is said below, this is over)
    th.wake_at = u64::MAX;
    let had = th.saved as usize;
    // SAFETY: the caller has checked that n bytes are there
    let d = unsafe { std::slice::from_raw_parts_mut(to(vm), n) };
    let dead = vm.ext.fw.mic.dead;
    let Some(r) = rec(vm, a) else { return Ok(if had > 0 { had } else { -3i32 as u32 as usize }) };
    let had = had + r.give(&mut d[had..]);
    let fb = wide(r.fmt) * r.ch;
    if !block || !r.on || had + fb > n { return Ok(had); }
    if dead { return Ok(if had > 0 { had } else { GONE }); }
    let wait = ((n - had) / fb) as u64 * 1_000_000_000 / r.rate as u64;
    let now = vm.host.now();
    let th = vm.t();
    th.saved = had as _;
    th.wake_at = now + wait.clamp(2_000_000, 20_000_000);
    Err(Trap::Block(Wait::Sleep))
}
/// The same for an array with elements of w bytes; the answer counts those.
fn array(vm: &mut Vm, a: A, w: usize) -> NRes {
    let (r, o, n) = (a.r(1), a.i(2), a.i(3));
    if r == 0 || o < 0 || n < 0 || o as i64 + n as i64 > vm.heap.len(r) as i64 { return Ok(-2i32 as u32 as u64); }
    read(vm, a, &move |vm| unsafe { vm.heap.ptr(r).add(8 + o as usize * w) as *mut u8 }, n as usize * w, a.z(4)).map(|k| if k as u32 as i32 >= 0 { (k / w) as u64 } else { k as u64 })
}

pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Mic;");
    n.n("there", |vm, _| Ok(vm.host.microphone() as u64));
    // recorder, rate, channels, format, bytes of its buffer
    n.n("make", |vm, a| {
        let m = &mut vm.ext.fw.mic;
        m.ids += 1;
        let id = m.ids;
        m.recs.push(Rec::new(id, a.u(1).clamp(4000, 192_000), a.u(2).clamp(1, 8) as usize, a.i(3), a.i(4).max(0) as usize));
        vm.set_field(a.r(0), "mNativeRecorderInJavaObj", id);
        Ok(0)
    });

    n.n("hush", |vm, _| { for r in &mut vm.ext.fw.mic.recs { r.on = false; } see(vm); Ok(0) });

    n.class("Landroid/media/AudioRecord;");
    n.n("native_get_min_buff_size", |_, a| { let b = match a.i(2) { 3 => 1, 2 => 2, 4 => 4, _ => return Ok(-2i32 as u32 as u64) }; if !(4000..=192_000).contains(&a.i(0)) { return Ok(-2i32 as u32 as u64); } Ok(((a.i(0) / 25).max(256) * a.i(1).max(1) * b) as u64) });
    n.n("native_setup", |vm, a| super::codec::ours(vm, a, "Ltinydroid/Mic;"));
    n.n("native_start", |vm, a| { set(vm, a, true); Ok(0) });
    n.n("native_stop", |vm, a| { set(vm, a, false); Ok(0) });
    for s in ["native_finalize", "native_release"] { n.n(s, end); }
    n.n("native_read_in_byte_array", |vm, a| array(vm, a, 1));
    n.n("native_read_in_short_array", |vm, a| array(vm, a, 2));
    n.n("native_read_in_float_array", |vm, a| array(vm, a, 4));
    n.n("native_read_in_direct_buffer", |vm, a| {
        let (r, n) = (a.r(1), a.i(2));
        let p = if r == 0 { 0 } else { vm.get_field(r, "address") };
        if p == 0 || n < 0 || n > vm.get_field(r, "capacity") as i32 { return Ok(-2i32 as u32 as u64); }
        read(vm, a, &move |_| p as *mut u8, n as usize, a.z(3)).map(|k| k as u64)
    });
    n.n("native_get_buffer_size_in_frames", |vm, a| Ok(rec(vm, a).map_or(0, |r| r.cap as u64)));
    n.n("native_get_timestamp", |vm, a| {
        hear(vm);
        let now = vm.host.now();
        let Some(f) = rec(vm, a).filter(|r| r.on).map(|r| r.frames + r.q.len() as u64) else { return Ok(-3i32 as u32 as u64) };
        vm.set_field(a.r(1), "framePosition", f); vm.set_field(a.r(1), "nanoTime", now);
        Ok(0)
    });
    for s in ["native_getPortId", "native_getRoutedDeviceId", "native_get_active_microphones", "native_get_marker_pos", "native_get_pos_update_period", "native_set_marker_pos", "native_set_pos_update_period", "native_set_preferred_microphone_direction", "native_set_preferred_microphone_field_dimension", "native_disableDeviceCallback", "native_enableDeviceCallback", "native_getMetrics"] { n.n(s, |_, _| Ok(0)); }
    n.n("native_setInputDevice", |_, _| Ok(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A tone keeps its length, its pitch and its strength at every rate
    #[test]
    fn rates() {
        for rate in [8000, 16000, 44100, 48000, 96000] {
            let mut r = Rec::new(1, rate, 1, 2, 1 << 20);
            let tone: Vec<i16> = (0..RATE).map(|i| ((i as f64 * 440. * std::f64::consts::TAU / RATE as f64).sin() * 10000.) as i16).collect();
            for p in tone.chunks(777) { r.take(p); }
            assert!((r.q.len() as i64 - rate as i64).abs() <= 2, "{rate}: {}", r.q.len());
            let v: Vec<i16> = r.q.iter().copied().collect();
            let up = v.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
            assert!((438..=441).contains(&up), "{rate}: {up}");
            assert!((9700..=10001).contains(&v.iter().copied().max().unwrap()));
        }
    }
    #[test]
    fn forms() {
        let mut r = Rec::new(1, RATE, 2, 4, 1 << 20);
        r.take(&[16384, -16384, 0]);
        let mut b = [0u8; 17];
        assert_eq!(r.give(&mut b), 16);
        assert_eq!(b.chunks_exact(4).take(4).map(|c| f32::from_ne_bytes(c.try_into().unwrap())).collect::<Vec<_>>(), [0.5, 0.5, -0.5, -0.5]);
        (r.fmt, r.ch) = (3, 1);
        assert_eq!((r.give(&mut b), b[0]), (1, 128));
    }
}
