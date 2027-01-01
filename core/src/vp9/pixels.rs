//! Everything that is done to the samples of a picture. What takes the most time has a second version for x86-64 in wide.rs.
use super::waves::{self, Lane, Sum};
#[cfg(target_arch = "x86_64")] use super::wide;

/// Eight numbers, one after the other: where there is nothing better
#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
#[derive(Clone, Copy)] pub struct Plain([i16; 8]);
#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
#[derive(Clone, Copy)] pub struct Wide([i32; 8]);
use std::array::from_fn;
impl Lane for Plain {
    type W = Wide;
    const ZERO: Plain = Plain([0; 8]);
    #[inline(always)] fn load(s: &[i16]) -> Plain { Plain(s[..8].try_into().unwrap()) }
    #[inline(always)] fn add(self, o: Plain) -> Plain { Plain(from_fn(|i| self.0[i].wrapping_add(o.0[i]))) }
    #[inline(always)] fn sub(self, o: Plain) -> Plain { Plain(from_fn(|i| self.0[i].wrapping_sub(o.0[i]))) }
    #[inline(always)] fn neg(self) -> Plain { Plain(self.0.map(i16::wrapping_neg)) }
    #[inline(always)] fn rot(a: Plain, b: Plain, x: i16, y: i16) -> Wide { Wide(from_fn(|i| a.0[i] as i32 * x as i32 + b.0[i] as i32 * y as i32)) }
    #[inline(always)] fn flip(v: [Plain; 8]) -> [Plain; 8] { from_fn(|i| Plain(from_fn(|k| v[k].0[i]))) }
    #[inline(always)] fn store(self, s: &mut [i16]) { s[..8].copy_from_slice(&self.0); }
    #[inline(always)] fn onto(self, d: &mut [u8], n: usize, by: i32) { for (d, v) in d[..n].iter_mut().zip(self.0) { *d = (*d as i32 + (v as i32 + (1 << (by - 1)) >> by)).clamp(0, 255) as u8; } }
}
impl Sum for Wide {
    type N = Plain;
    #[inline(always)] fn add(self, o: Wide) -> Wide { Wide(from_fn(|i| self.0[i].wrapping_add(o.0[i]))) }
    #[inline(always)] fn sub(self, o: Wide) -> Wide { Wide(from_fn(|i| self.0[i].wrapping_sub(o.0[i]))) }
    #[inline(always)] fn round(self) -> Plain { Plain(self.0.map(|v| (v.wrapping_add(8192) >> 14).clamp(-32768, 32767) as i16)) }
}
/// Add what was coded for a block (see waves.rs).
pub fn add(c: &mut [i16], t: usize, way: usize, n: usize, d: &mut [u8], st: usize) {
    #[cfg(target_arch = "x86_64")] return waves::add::<wide::Eight>(c, t, way, n, d, st);
    #[cfg(not(target_arch = "x86_64"))] waves::add::<Plain>(c, t, way, n, d, st)
}

/// Samples around a block: the corner, then the line above, and the column to the left
pub struct Edge { pub up: [u8; 65], pub left: [u8; 32] }
/// Guess a block of n x n from its edge. `has`: what of the edge is there, above and left (only the mean wants to know)
pub fn guess(mode: u8, n: usize, e: &Edge, has: (bool, bool), d: &mut [u8], st: usize) {
    let (a, l, c) = (&e.up[1..], &e.left[..n], e.up[0]);
    let two = |x: u8, y: u8| (x as u32 + y as u32 + 1 >> 1) as u8;
    let three = |x: u8, y: u8, z: u8| (x as u32 + 2 * y as u32 + z as u32 + 2 >> 2) as u8;
    match mode {
        0 => {
            let s = |v: &[u8]| v.iter().map(|v| *v as u32).sum::<u32>();
            let n_ = n as u32;
            let v = match has { (true, true) => (s(&a[..n]) + s(l) + n_) / (2 * n_), (true, false) => (s(&a[..n]) + n_ / 2) / n_, (false, true) => (s(l) + n_ / 2) / n_, _ => 128 };
            for y in 0..n { d[y * st..][..n].fill(v as u8); }
        }
        1 => for y in 0..n { d[y * st..][..n].copy_from_slice(&a[..n]); },
        2 => for y in 0..n { d[y * st..][..n].fill(l[y]); },
        9 => for y in 0..n { let k = l[y] as i16 - c as i16; for (d, a) in d[y * st..][..n].iter_mut().zip(a) { *d = (*a as i16 + k).clamp(0, 255) as u8; } },
        3 => {
            // down to the left. Small blocks look further to the right.
            let mut r = [a[if n == 4 { 7 } else { n - 1 }]; 64];
            for x in 0..if n == 4 { 6 } else { n - 1 } { r[x] = three(a[x], a[x + 1], a[x + 2]); }
            for y in 0..n { d[y * st..][..n].copy_from_slice(&r[y..y + n]); }
        }
        8 => {
            let mut r = [[a[n - 1]; 64]; 2];
            for x in 0..if n == 4 { 5 } else { n } { r[0][x] = two(a[x], a[x + 1]); r[1][x] = three(a[x], a[x + 1], a[x + 2]); }
            if n == 4 { for y in 0..4 { d[y * st..][..4].copy_from_slice(&r[y & 1][y >> 1..][..4]); } return; }
            // what comes from beyond the edge of the first lines is the last sample above, not what the filter made of it
            for y in 0..n { let m = if y < 2 { n } else { n - 1 - (y >> 1) }; let d = &mut d[y * st..][..n]; d[..m].copy_from_slice(&r[y & 1][y >> 1..][..m]); d[m..].fill(a[n - 1]); }
        }
        7 => {
            let mut r = [l[n - 1]; 96];
            for y in 0..n - 1 { r[2 * y] = two(l[y], l[y + 1]); r[2 * y + 1] = three(l[y], l[y + 1], l[(y + 2).min(n - 1)]); }
            for y in 0..n { d[y * st..][..n].copy_from_slice(&r[2 * y..][..n]); }
        }
        _ => {
            // the edge as one line, from the bottom left over the corner to the right
            let mut s = [0u8; 66];
            for y in 0..n { s[n - 1 - y] = l[y]; }
            s[n] = c;
            s[n + 1..][..n].copy_from_slice(&a[..n]);
            match mode {
                4 => { let mut r = [0u8; 64]; for i in 0..2 * n - 1 { r[i] = three(s[i], s[i + 1], s[i + 2]); } for y in 0..n { d[y * st..][..n].copy_from_slice(&r[n - 1 - y..][..n]); } }
                5 => {
                    for x in 0..n { d[x] = two(s[n + x], s[n + x + 1]); d[st + x] = three(s[n + x - 1], s[n + x], s[n + x + 1]); }
                    for y in 2..n { d[y * st] = three(s[n - y + 2], s[n - y + 1], s[n - y]); d.copy_within((y - 2) * st..(y - 2) * st + n - 1, y * st + 1); }
                }
                _ => {
                    let mut r = [0u8; 96];
                    // two samples for every line, from the last one up, then what is above
                    for y in 0..n { let i = n - 1 - y; r[2 * i] = two(s[n - y], s[n - y - 1]); r[2 * i + 1] = three(s[n - y + 1], s[n - y], s[n - y - 1]); }
                    for x in 0..n - 2 { r[2 * n + x] = three(s[n + x], s[n + x + 1], s[n + x + 2]); }
                    for y in 0..n { d[y * st..][..n].copy_from_slice(&r[2 * (n - 1 - y)..][..n]); }
                }
            }
        }
    }
}

/// A block of another picture: where it starts, and its line length
#[derive(Clone, Copy)] pub struct From<'a> { pub s: &'a [u8], pub o: usize, pub st: usize }
type Taps = [i16; 8];
fn across(f: From, d: &mut [u8], st: usize, w: usize, h: usize, k: &Taps) {
    #[cfg(target_arch = "x86_64")] if wide::across(f, d, st, w, h, k) { return; }
    for y in 0..h { let s = &f.s[f.o + y * f.st - 3..][..w + 7]; for (x, d) in d[y * st..][..w].iter_mut().enumerate() { *d = ((0..8).map(|i| s[x + i] as i32 * k[i] as i32).sum::<i32>() + 64 >> 7).clamp(0, 255) as u8; } }
}
fn down(f: From, d: &mut [u8], st: usize, w: usize, h: usize, k: &Taps) {
    #[cfg(target_arch = "x86_64")] if wide::down(f, d, st, w, h, k) { return; }
    for y in 0..h {
        let r: [&[u8]; 8] = from_fn(|i| &f.s[f.o + (y + i) * f.st - 3 * f.st..][..w]);
        for (x, d) in d[y * st..][..w].iter_mut().enumerate() { *d = ((0..8).map(|i| r[i][x] as i32 * k[i] as i32).sum::<i32>() + 64 >> 7).clamp(0, 255) as u8; }
    }
}
/// Fetch a block that lies between samples, or the mean of it and what is there already.
pub fn fetch(f: From, d: &mut [u8], st: usize, w: usize, h: usize, (kx, ky): (Option<&Taps>, Option<&Taps>), mean: bool) {
    let mut t = [0u8; 64 * 64];
    if mean { fetch(f, &mut t, 64, w, h, (kx, ky), false); return mix(&t, 64, d, st, w, h); }
    match (kx, ky) {
        (None, None) => for y in 0..h { d[y * st..][..w].copy_from_slice(&f.s[f.o + y * f.st..][..w]); },
        (Some(k), None) => across(f, d, st, w, h, k),
        (None, Some(k)) => down(f, d, st, w, h, k),
        (Some(kx), Some(ky)) => {
            let mut t = [0u8; 64 * 71];
            across(From { o: f.o - 3 * f.st, ..f }, &mut t, 64, w, h + 7, kx);
            down(From { s: &t, o: 3 * 64, st: 64 }, d, st, w, h, ky);
        }
    }
}
pub fn mix(s: &[u8], ss: usize, d: &mut [u8], st: usize, w: usize, h: usize) { for y in 0..h { for (d, s) in d[y * st..][..w].iter_mut().zip(&s[y * ss..][..w]) { *d = (*d as u16 + *s as u16 + 1 >> 1) as u8; } } }
/// The same from a picture of another size: every sample is (sx, sy) sixteenths after the one before.
pub fn scaled(f: From, d: &mut [u8], st: usize, w: usize, h: usize, taps: &[Taps; 16], (x0, y0): (usize, usize), (sx, sy): (usize, usize), mean: bool) {
    let mut t = [0u8; 64 * 135];
    let one = |k: &Taps, v: [u8; 8]| ((0..8).map(|i| v[i] as i32 * k[i] as i32).sum::<i32>() + 64 >> 7).clamp(0, 255) as u8;
    let rows = ((h - 1) * sy + y0 >> 4) + 8;
    for y in 0..rows { let s = &f.s[f.o + y * f.st - 3 * f.st - 3..]; for x in 0..w { let q = x0 + x * sx; t[y * 64 + x] = one(&taps[q & 15], s[q >> 4..][..8].try_into().unwrap()); } }
    for y in 0..h { let q = y0 + y * sy; for x in 0..w { let v = one(&taps[q & 15], from_fn(|i| t[((q >> 4) + i) * 64 + x])); let d = &mut d[y * st + x]; *d = if mean { (*d as u16 + v as u16 + 1 >> 1) as u8 } else { v }; } }
}

/// How much an edge may differ and still be made smooth
#[derive(Clone, Copy, Default)] pub struct Limit { pub both: u8, pub side: u8, pub sharp: u8 }
/// Smooth an edge that is 8 samples long and starts at `o`. `s` leads from one sample to the next across the edge, `n` along it. `k`: how far it reaches, 4, 8 or 16.
pub fn smooth(d: &mut [u8], o: usize, s: usize, n: usize, k: usize, l: Limit) {
    #[cfg(target_arch = "x86_64")] if wide::smooth(d, o, s, n, k, l) { return; }
    smooth_plain(d, o, s, n, k, l)
}
pub fn smooth_plain(d: &mut [u8], o: usize, s: usize, n: usize, k: usize, l: Limit) {
    let clip = |v: i32| v.clamp(-128, 127);
    for i in 0..8 {
        let o = o + i * n;
        let at = |j: i32| (o as isize + j as isize * s as isize) as usize;
        let v: [i32; 8] = from_fn(|j| d[at(j as i32 - 4)] as i32);
        let [p3, p2, p1, p0, q0, q1, q2, q3] = v;
        let far = |a: i32, b: i32, t: i32| (a - b).abs() > t;
        let t = l.side as i32;
        if far(p3, p2, t) || far(p2, p1, t) || far(p1, p0, t) || far(q1, q0, t) || far(q2, q1, t) || far(q3, q2, t) || (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 > l.both as i32 { continue; }
        let flat = k > 4 && ![p1, p2, p3].iter().any(|p| far(*p, p0, 1)) && ![q1, q2, q3].iter().any(|q| far(*q, q0, 1));
        if flat && k == 16 {
            let w: [i32; 16] = from_fn(|j| d[at(j as i32 - 8)] as i32);
            if !w[..4].iter().any(|p| far(*p, p0, 1)) && !w[12..].iter().any(|q| far(*q, q0, 1)) {
                // a window of 15 samples and the middle once more; the outermost ones stand for what lies beyond
                for j in 1..15i32 { let sum: i32 = (j - 7..=j + 7).map(|i| w[i.clamp(0, 15) as usize]).sum(); d[at(j - 8)] = (sum + w[j as usize] + 8 >> 4) as u8; }
                continue;
            }
        }
        if flat { for j in 1..7i32 { let sum: i32 = (j - 3..=j + 3).map(|i| v[i.clamp(0, 7) as usize]).sum(); d[at(j - 4)] = (sum + v[j as usize] + 4 >> 3) as u8; } continue; }
        let sharp = far(p1, p0, l.sharp as i32) || far(q1, q0, l.sharp as i32);
        let f = clip(if sharp { clip(p1 - q1) } else { 0 } + 3 * (q0 - p0));
        let (a, b) = (clip(f + 4) >> 3, clip(f + 3) >> 3);
        let put = |v: i32| (clip(v - 128) + 128) as u8;
        (d[at(0)], d[at(-1)]) = (put(q0 - a), put(p0 + b));
        if !sharp { let a = a + 1 >> 1; (d[at(1)], d[at(-2)]) = (put(q1 - a), put(p1 + a)); }
    }
}
#[cfg(all(test, target_arch = "x86_64"))]
mod test {
    use super::*;
    struct Dice(u32);
    impl Dice { fn roll(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as usize % n } }
    #[test] fn transforms_are_the_same() {
        let mut r = Dice(7);
        for k in 0..4000 {
            let (t, way) = (k % 4, if k % 4 == 3 { 0 } else { r.roll(4) });
            let n = 4usize << t;
            // what a stream would say: few big numbers in the corner, or many
            let most = [1, 10, 34, 135, 1024][r.roll(5)].min(n * n);
            let side = match most { 1 => 1, 2..=34 => 4, 35..=135 => 8, _ => n }.min(n);
            let mut c = vec![0i16; 1032];
            for _ in 0..most { let (x, y) = (r.roll(side), r.roll(side)); c[x * n + y] = r.roll(4001) as i16 - 2000; }
            let d: Vec<u8> = (0..32 * 40).map(|_| r.roll(256) as u8).collect();
            let (mut a, mut b, mut c2) = (d.clone(), d, c.clone());
            waves::add::<Plain>(&mut c, t, way, most, &mut a, 40);
            waves::add::<wide::Eight>(&mut c2, t, way, most, &mut b, 40);
            assert!(a == b, "transform {t}, kind {way}, {most} numbers");
            assert!(c.iter().chain(&c2).all(|v| *v == 0));
        }
    }
    #[test] fn filters_are_the_same() {
        let mut r = Dice(9);
        for k in 0..3000 {
            // the hardest case: only black and white
            let s: Vec<u8> = (0..96 * 96).map(|_| if k % 2 == 0 { r.roll(256) as u8 } else { r.roll(2) as u8 * 255 }).collect();
            let (w, h) = ([4, 8, 16, 32, 64][r.roll(5)], [4, 8, 16, 32, 64][r.roll(5)]);
            let taps = &super::super::tables::TAPS[r.roll(4)][1 + r.roll(15)];
            let f = From { s: &s, o: 3 * 96 + 3 + r.roll(8), st: 96 };
            let (mut a, mut b) = (vec![0u8; 64 * 64], vec![0u8; 64 * 64]);
            assert!(wide::across(f, &mut a, 64, w, h, taps));
            for y in 0..h { for x in 0..w { b[y * 64 + x] = ((0..8).map(|i| s[f.o + y * 96 + x + i - 3] as i32 * taps[i] as i32).sum::<i32>() + 64 >> 7).clamp(0, 255) as u8; } }
            assert!(a == b, "across, {w} x {h}");
            assert!(wide::down(f, &mut a, 64, w, h, taps));
            for y in 0..h { for x in 0..w { b[y * 64 + x] = ((0..8).map(|i| s[f.o + (y + i) * 96 + x - 3 * 96] as i32 * taps[i] as i32).sum::<i32>() + 64 >> 7).clamp(0, 255) as u8; } }
            assert!(a == b, "down, {w} x {h}");
        }
    }
    #[test] fn edges_are_the_same() {
        let mut r = Dice(11);
        let mut changed = [0; 3];
        for i in 0..60000 {
            // flat areas with a step between them, and noise
            let (a, b, noise) = (r.roll(256) as i32, r.roll(24) as i32 - 12, [1, 2, 3, 12][r.roll(4)]);
            let across = r.roll(2) == 0;
            let d: Vec<u8> = (0..32 * 32).map(|k| (a + if (if across { k % 32 } else { k / 32 }) >= 16 { b } else { 0 } + r.roll(noise) as i32).clamp(0, 255) as u8).collect();
            let l = super::super::edges::limits(r.roll(8) as i32)[1 + r.roll(63)];
            let k = [4, 8, 16][i % 3];
            let (mut x, mut y) = (d.clone(), d.clone());
            let (o, s, n) = if across { (8 * 32 + 16, 1, 32) } else { (16 * 32 + 8, 32, 1) };
            assert!(wide::smooth(&mut x, o, s, n, k, l));
            smooth_plain(&mut y, o, s, n, k, l);
            assert!(x == y, "edge of {k}, {}", if across { "across" } else { "down" });
            if x != d { changed[i % 3] += 1; }
        }
        assert!(changed.iter().all(|c| *c > 5000), "{changed:?}");
    }
}
