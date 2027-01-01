//! The same as in pixels.rs and waves.rs, 8 or 16 samples at once, for x86-64. A test there compares them.
use super::pixels::{From, Limit};
use super::waves::{Lane, Sum};
use std::arch::x86_64::*;

/// Lines of `w` samples from `o` on, `h` of them, are in there.
#[inline(always)] fn sure(len: usize, o: usize, st: usize, w: usize, h: usize) -> bool { h > 0 && o + (h - 1) * st + w <= len }

#[derive(Clone, Copy)] pub struct Eight(__m128i);
#[derive(Clone, Copy)] pub struct Two(__m128i, __m128i);
// SSE2 is there on every x86-64, and the slices are measured before they are touched
impl Lane for Eight {
    type W = Two;
    const ZERO: Eight = Eight(unsafe { std::mem::zeroed() });
    #[inline(always)] fn load(s: &[i16]) -> Eight { let s = &s[..8]; Eight(unsafe { _mm_loadu_si128(s.as_ptr() as *const __m128i) }) }
    #[inline(always)] fn add(self, o: Eight) -> Eight { Eight(unsafe { _mm_add_epi16(self.0, o.0) }) }
    #[inline(always)] fn sub(self, o: Eight) -> Eight { Eight(unsafe { _mm_sub_epi16(self.0, o.0) }) }
    #[inline(always)] fn neg(self) -> Eight { Eight(unsafe { _mm_sub_epi16(_mm_setzero_si128(), self.0) }) }
    #[inline(always)] fn rot(a: Eight, b: Eight, x: i16, y: i16) -> Two { unsafe { let k = _mm_set1_epi32((x as u16 as u32 | (y as u16 as u32) << 16) as i32); Two(_mm_madd_epi16(_mm_unpacklo_epi16(a.0, b.0), k), _mm_madd_epi16(_mm_unpackhi_epi16(a.0, b.0), k)) } }
    #[inline(always)] fn flip(v: [Eight; 8]) -> [Eight; 8] {
        unsafe {
            let [a, b, c, d, e, f, g, h] = v.map(|v| v.0);
            let (a, b, c, d, e, f, g, h) = (_mm_unpacklo_epi16(a, b), _mm_unpackhi_epi16(a, b), _mm_unpacklo_epi16(c, d), _mm_unpackhi_epi16(c, d), _mm_unpacklo_epi16(e, f), _mm_unpackhi_epi16(e, f), _mm_unpacklo_epi16(g, h), _mm_unpackhi_epi16(g, h));
            let (a, c, b, d, e, g, f, h) = (_mm_unpacklo_epi32(a, c), _mm_unpackhi_epi32(a, c), _mm_unpacklo_epi32(b, d), _mm_unpackhi_epi32(b, d), _mm_unpacklo_epi32(e, g), _mm_unpackhi_epi32(e, g), _mm_unpacklo_epi32(f, h), _mm_unpackhi_epi32(f, h));
            [_mm_unpacklo_epi64(a, e), _mm_unpackhi_epi64(a, e), _mm_unpacklo_epi64(c, g), _mm_unpackhi_epi64(c, g), _mm_unpacklo_epi64(b, f), _mm_unpackhi_epi64(b, f), _mm_unpacklo_epi64(d, h), _mm_unpackhi_epi64(d, h)].map(Eight)
        }
    }
    #[inline(always)] fn store(self, s: &mut [i16]) { let s = &mut s[..8]; unsafe { _mm_storeu_si128(s.as_mut_ptr() as *mut __m128i, self.0) } }
    #[inline(always)] fn onto(self, d: &mut [u8], n: usize, by: i32) {
        unsafe {
            let v = _mm_sra_epi16(_mm_adds_epi16(self.0, _mm_set1_epi16(1 << (by - 1))), _mm_cvtsi32_si128(by));
            if n == 4 { let p = d[..4].as_mut_ptr() as *mut i32; p.write_unaligned(_mm_cvtsi128_si32(_mm_packus_epi16(_mm_add_epi16(v, _mm_cvtepu8_epi16(_mm_cvtsi32_si128(p.read_unaligned()))), v))); return; }
            let p = d[..8].as_mut_ptr() as *mut __m128i;
            _mm_storel_epi64(p, _mm_packus_epi16(_mm_add_epi16(v, _mm_cvtepu8_epi16(_mm_loadl_epi64(p))), v));
        }
    }
}
impl Sum for Two {
    type N = Eight;
    #[inline(always)] fn add(self, o: Two) -> Two { unsafe { Two(_mm_add_epi32(self.0, o.0), _mm_add_epi32(self.1, o.1)) } }
    #[inline(always)] fn sub(self, o: Two) -> Two { unsafe { Two(_mm_sub_epi32(self.0, o.0), _mm_sub_epi32(self.1, o.1)) } }
    #[inline(always)] fn round(self) -> Eight { unsafe { let r = _mm_set1_epi32(8192); Eight(_mm_packs_epi32(_mm_srai_epi32::<14>(_mm_add_epi32(self.0, r)), _mm_srai_epi32::<14>(_mm_add_epi32(self.1, r)))) } }
}

#[inline(always)] unsafe fn pairs(k: &[i16; 8]) -> [__m128i; 4] { std::array::from_fn(|i| _mm_set1_epi16((k[2 * i] as u8 as u16 | (k[2 * i + 1] as u8 as u16) << 8) as i16)) }
/// Add up four products of pairs. The big ones come last: only the result may reach the limit.
#[inline(always)] unsafe fn total(a: __m128i, b: __m128i, c: __m128i, d: __m128i) -> __m128i {
    let s = _mm_adds_epi16(_mm_adds_epi16(_mm_adds_epi16(a, d), _mm_min_epi16(b, c)), _mm_max_epi16(b, c));
    _mm_srai_epi16::<7>(_mm_adds_epi16(s, _mm_set1_epi16(64)))
}
#[inline(always)] unsafe fn put(d: *mut u8, v: __m128i, w: usize) { if w == 4 { (d as *mut i32).write_unaligned(_mm_cvtsi128_si32(v)) } else { _mm_storel_epi64(d as *mut __m128i, v) } }
pub fn across(f: From, d: &mut [u8], st: usize, w: usize, h: usize, k: &[i16; 8]) -> bool {
    // the last load of a line may reach beyond what is needed
    if f.o < 3 || !sure(f.s.len(), f.o - 3, f.st, w.max(8) + 8, h) || !sure(d.len(), 0, st, w, h) { return false; }
    unsafe {
        let p = pairs(k);
        let m: [__m128i; 4] = std::array::from_fn(|i| { let b: [u8; 16] = std::array::from_fn(|j| (2 * i + j.div_ceil(2)) as u8); _mm_loadu_si128(b.as_ptr() as *const __m128i) });
        for y in 0..h {
            let (s, d) = (f.s.as_ptr().add(f.o + y * f.st - 3), d.as_mut_ptr().add(y * st));
            for x in (0..w).step_by(8) {
                let v = _mm_loadu_si128(s.add(x) as *const __m128i);
                let [a, b, c, e]: [__m128i; 4] = std::array::from_fn(|i| _mm_maddubs_epi16(_mm_shuffle_epi8(v, m[i]), p[i]));
                let v = total(a, b, c, e);
                put(d.add(x), _mm_packus_epi16(v, v), w);
            }
        }
    }
    true
}
pub fn down(f: From, d: &mut [u8], st: usize, w: usize, h: usize, k: &[i16; 8]) -> bool {
    if f.o < 3 * f.st || !sure(f.s.len(), f.o - 3 * f.st, f.st, w.max(8), h + 7) || !sure(d.len(), 0, st, w, h) { return false; }
    unsafe {
        let p = pairs(k);
        for x in (0..w).step_by(if w < 16 { 8 } else { 16 }) {
            let s = f.s.as_ptr().add(f.o - 3 * f.st + x);
            let d = d.as_mut_ptr().add(x);
            if w < 16 {
                let at = |i: usize| _mm_loadl_epi64(s.add(i * f.st) as *const __m128i);
                let mut r: [__m128i; 8] = std::array::from_fn(|i| if i < 7 { at(i) } else { _mm_setzero_si128() });
                for y in 0..h {
                    r[7] = at(y + 7);
                    let v: [__m128i; 4] = std::array::from_fn(|i| _mm_maddubs_epi16(_mm_unpacklo_epi8(r[2 * i], r[2 * i + 1]), p[i]));
                    let v = total(v[0], v[1], v[2], v[3]);
                    put(d.add(y * st), _mm_packus_epi16(v, v), w);
                    r.copy_within(1.., 0);
                }
                continue;
            }
            let at = |i: usize| _mm_loadu_si128(s.add(i * f.st) as *const __m128i);
            let mut r: [__m128i; 8] = std::array::from_fn(|i| if i < 7 { at(i) } else { _mm_setzero_si128() });
            for y in 0..h {
                r[7] = at(y + 7);
                let v: [__m128i; 4] = std::array::from_fn(|i| _mm_maddubs_epi16(_mm_unpacklo_epi8(r[2 * i], r[2 * i + 1]), p[i]));
                let u: [__m128i; 4] = std::array::from_fn(|i| _mm_maddubs_epi16(_mm_unpackhi_epi8(r[2 * i], r[2 * i + 1]), p[i]));
                _mm_storeu_si128(d.add(y * st) as *mut __m128i, _mm_packus_epi16(total(v[0], v[1], v[2], v[3]), total(u[0], u[1], u[2], u[3])));
                r.copy_within(1.., 0);
            }
        }
    }
    true
}

/// Eight lines of 8 samples become eight columns; each is in the lower half.
#[inline(always)] unsafe fn turn(v: [__m128i; 8]) -> [__m128i; 8] {
    let [a, b, c, d, e, f, g, h] = v;
    let (a, b, c, d) = (_mm_unpacklo_epi8(a, b), _mm_unpacklo_epi8(c, d), _mm_unpacklo_epi8(e, f), _mm_unpacklo_epi8(g, h));
    let (a, b, c, d) = (_mm_unpacklo_epi16(a, b), _mm_unpackhi_epi16(a, b), _mm_unpacklo_epi16(c, d), _mm_unpackhi_epi16(c, d));
    let (a, b, c, d) = (_mm_unpacklo_epi32(a, c), _mm_unpackhi_epi32(a, c), _mm_unpacklo_epi32(b, d), _mm_unpackhi_epi32(b, d));
    [a, _mm_srli_si128::<8>(a), b, _mm_srli_si128::<8>(b), c, _mm_srli_si128::<8>(c), d, _mm_srli_si128::<8>(d)]
}
pub fn smooth(d: &mut [u8], o: usize, s: usize, n: usize, k: usize, l: Limit) -> bool {
    let half = if k == 16 { 8 } else { 4 };
    let flat = s == 1;
    if flat { if o < half || !sure(d.len(), o - half, n, half * 2, 8) { return false; } } else if n != 1 || o < half * s || !sure(d.len(), o - half * s, s, 8, half * 2) { return false; }
    unsafe {
        let p = d.as_mut_ptr().add(o - half * s);
        let mut v = [_mm_setzero_si128(); 16];
        let m = 8 - half;
        if flat { for j in (0..2 * half).step_by(8) { let t = turn(std::array::from_fn(|i| _mm_loadl_epi64(p.add(i * n + j) as *const __m128i))); v[m + j..m + j + 8].copy_from_slice(&t); } } else { for j in 0..2 * half { v[m + j] = _mm_loadl_epi64(p.add(j * s) as *const __m128i); } }
        let (from, to) = match edge(&mut v, k, l) { Some(r) => r, None => return true };
        if !flat { for j in from..to { _mm_storel_epi64(p.add((j - m) * s) as *mut __m128i, v[j]); } return true; }
        for j in (0..2 * half).step_by(8) {
            if m + j >= to || m + j + 8 <= from { continue; }
            for (i, v) in turn(v[m + j..m + j + 8].try_into().unwrap()).into_iter().enumerate() { _mm_storel_epi64(p.add(i * n + j) as *mut __m128i, v); }
        }
    }
    true
}
/// The samples across an edge, 8 times; the edge is in the middle. Which of them have changed, if any have
#[inline(always)] unsafe fn edge(v: &mut [__m128i; 16], k: usize, l: Limit) -> Option<(usize, usize)> {
    let zero = _mm_setzero_si128();
    let set = |x: u8| _mm_set1_epi8(x as i8);
    let gap = |a: __m128i, b: __m128i| _mm_or_si128(_mm_subs_epu8(a, b), _mm_subs_epu8(b, a));
    // all ones where a <= b
    let most = |a: __m128i, b: __m128i| _mm_cmpeq_epi8(_mm_subs_epu8(a, b), zero);
    let [p3, p2, p1, p0, q0, q1, q2, q3]: [__m128i; 8] = v[4..12].try_into().unwrap();
    let (gp, gq) = (gap(p1, p0), gap(q1, q0));
    let near = _mm_max_epu8(gp, gq);
    let side = [gap(p3, p2), gap(p2, p1), gap(q2, q1), gap(q3, q2)].into_iter().fold(near, |a, b| _mm_max_epu8(a, b));
    let g = gap(p0, q0);
    let over = _mm_adds_epu8(_mm_adds_epu8(g, g), _mm_and_si128(_mm_srli_epi16::<1>(gap(p1, q1)), set(127)));
    let on = _mm_and_si128(most(side, set(l.side)), most(over, set(l.both)));
    let low = |m: __m128i| _mm_movemask_epi8(m) & 255;
    if low(on) == 0 { return None; }
    let pick = |m: __m128i, a: __m128i, b: __m128i| _mm_blendv_epi8(b, a, m);
    let mut range = (6, 10);
    // the short filter
    let sharp = _mm_xor_si128(most(near, set(l.sharp)), _mm_cmpeq_epi8(zero, zero));
    let sign = set(128);
    let [a1, a0, b0, b1] = [p1, p0, q0, q1].map(|x| _mm_xor_si128(x, sign));
    let f = _mm_and_si128(_mm_subs_epi8(a1, b1), sharp);
    let w = _mm_subs_epi8(b0, a0);
    let f = _mm_and_si128(_mm_adds_epi8(_mm_adds_epi8(_mm_adds_epi8(f, w), w), w), on);
    let by3 = |x: __m128i| _mm_srai_epi16::<11>(_mm_unpacklo_epi8(zero, x));
    let (x, y) = (by3(_mm_adds_epi8(f, set(4))), by3(_mm_adds_epi8(f, set(3))));
    let z = _mm_srai_epi16::<1>(_mm_add_epi16(x, _mm_set1_epi16(1)));
    let z = _mm_andnot_si128(sharp, _mm_packs_epi16(z, z));
    let (x, y) = (_mm_packs_epi16(x, x), _mm_packs_epi16(y, y));
    v[8] = _mm_xor_si128(_mm_subs_epi8(b0, x), sign);
    v[7] = _mm_xor_si128(_mm_adds_epi8(a0, y), sign);
    v[9] = _mm_xor_si128(_mm_subs_epi8(b1, z), sign);
    v[6] = _mm_xor_si128(_mm_adds_epi8(a1, z), sign);
    if k == 4 { return Some(range); }
    let one = set(1);
    let flat = [gap(p2, p0), gap(p3, p0), gap(q2, q0), gap(q3, q0)].into_iter().fold(near, |a, b| _mm_max_epu8(a, b));
    let flat = _mm_and_si128(on, most(flat, one));
    if low(flat) == 0 { return Some(range); }
    let s: [__m128i; 8] = [p3, p2, p1, p0, q0, q1, q2, q3].map(|x| _mm_unpacklo_epi8(x, zero));
    let wide = if k == 16 { let far = [0, 1, 2, 3].map(|i| _mm_max_epu8(gap(v[i], p0), gap(v[15 - i], q0))); let far = _mm_max_epu8(_mm_max_epu8(far[0], far[1]), _mm_max_epu8(far[2], far[3])); _mm_and_si128(flat, most(far, one)) } else { zero };
    let old = *v;
    if low(wide) != 255 {
        range = (5, 11);
        let t = |i: i32| s[i.clamp(0, 7) as usize];
        let mut sum = (-2..=4).fold(_mm_set1_epi16(4), |a, i| _mm_add_epi16(a, t(i)));
        for j in 1..7 {
            let r = _mm_srli_epi16::<3>(_mm_add_epi16(sum, t(j)));
            v[j as usize + 4] = pick(flat, _mm_packus_epi16(r, r), old[j as usize + 4]);
            sum = _mm_add_epi16(_mm_sub_epi16(sum, t(j - 3)), t(j + 4));
        }
    }
    if low(wide) != 0 {
        range = (1, 15);
        let u: [__m128i; 16] = std::array::from_fn(|i| if (4..12).contains(&i) { s[i - 4] } else { _mm_unpacklo_epi8(old[i], zero) });
        let t = |i: i32| u[i.clamp(0, 15) as usize];
        let mut sum = (-6..=8).fold(_mm_set1_epi16(8), |a, i| _mm_add_epi16(a, t(i)));
        for j in 1..15 {
            let r = _mm_srli_epi16::<4>(_mm_add_epi16(sum, t(j)));
            v[j as usize] = pick(wide, _mm_packus_epi16(r, r), v[j as usize]);
            sum = _mm_add_epi16(_mm_sub_epi16(sum, t(j - 7)), t(j + 8));
        }
    }
    Some(range)
}
