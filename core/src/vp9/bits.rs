//! How the numbers of a picture are packed: the arithmetic decoder, the likelihoods it works with,
//! how they follow what was seen, and the two headers of a picture.
use super::tables::*;

/// The arithmetic decoder. It knows its place in the data but not the data: there is one for every tile, and they take turns.
#[derive(Clone, Copy, Default)]
pub struct Bool { v: u64, /* bits in `v` beyond the eight that are needed */ n: i32, r: u32, at: usize, end: usize }
impl Bool {
    pub fn new(d: &[u8], at: usize, end: usize) -> Option<Bool> {
        if at >= end || end > d.len() { return None; }
        let mut b = Bool { v: 0, n: -8, r: 255, at, end };
        b.fill(d);
        // the first bit is always 0
        if b.bit(d, 128) { return None; }
        Some(b)
    }
    #[cold] #[inline(never)] fn fill(&mut self, d: &[u8]) {
        while self.n < 48 {
            // behind the end there are zeros for ever
            if self.at >= self.end { self.n += 1 << 24; return; }
            self.n += 8;
            self.v |= (d[self.at] as u64) << (56 - self.n);
            self.at += 1;
        }
    }
    #[inline(always)] pub fn bit(&mut self, d: &[u8], p: u8) -> bool {
        let s = 1 + ((self.r - 1) * p as u32 >> 8);
        if self.n < 0 { self.fill(d); }
        let b = (s as u64) << 56;
        let hit = self.v >= b;
        if hit { self.r -= s; self.v -= b; } else { self.r = s; }
        let k = self.r.leading_zeros() - 24;
        self.r <<= k;
        self.v <<= k;
        self.n -= k as i32;
        hit
    }
    pub fn lit(&mut self, d: &[u8], n: u32) -> u32 { (0..n).fold(0, |a, _| a << 1 | self.bit(d, 128) as u32) }
    /// Walk down a tree: a leaf is written as its number, negative, and 0 is one too.
    #[inline(always)] pub fn tree(&mut self, d: &[u8], t: &[i8], p: &[u8]) -> usize {
        let mut i = 0;
        loop { i = t[i + self.bit(d, p[i >> 1]) as usize] as usize; if i as isize <= 0 { return (i as isize).unsigned_abs(); } }
    }
    /// A likelihood that the header may change
    fn diff(&mut self, d: &[u8], p: &mut u8) {
        if !self.bit(d, 252) { return; }
        let v = if self.lit(d, 1) == 0 { self.lit(d, 4) } else if self.lit(d, 1) == 0 { self.lit(d, 4) + 16 } else if self.lit(d, 1) == 0 { self.lit(d, 5) + 32 } else {
            let v = self.lit(d, 7);
            64 + if v < 65 { v } else { (v << 1) - 65 + self.lit(d, 1) }
        } as i32;
        // twenty big steps first, then the small ones between them
        let v = if v < 20 { 7 + 13 * v } else { let k = v - 20; (k + 1 + (k + 6) / 12).min(253) };
        let near = |v: i32, m: i32| if v > 2 * m { v } else if v & 1 != 0 { m - (v + 1 >> 1) } else { m + (v >> 1) };
        let m = *p as i32 - 1;
        *p = if m * 2 <= 255 { 1 + near(v, m) } else { 255 - near(v, 254 - m) } as u8;
    }
    fn motion(&mut self, d: &[u8], p: &mut [u8]) { for p in p { if self.bit(d, 252) { *p = (self.lit(d, 7) << 1 | 1) as u8; } } }
}

pub const INTRA: [i8; 18] = [0, 2, -9, 4, -1, 6, 8, 12, -2, 10, -4, -5, -3, 14, -8, 16, -6, -7];
/// nearest, near, still, new
pub const INTER: [i8; 6] = [-2, 2, 0, 4, -1, -3];
pub const PARTS: [i8; 6] = [0, 2, -1, 4, -2, -3];
pub const TASTE: [i8; 4] = [0, 2, -1, -2];
pub const SEGS: [i8; 14] = [2, 4, 6, 8, 10, 12, 0, -1, -2, -3, -4, -5, -6, -7];
const JOINTS: [i8; 6] = [0, 2, -1, 4, -2, -3];
const CLASSES: [i8; 20] = [0, 2, -1, 4, 6, 8, -2, -3, 10, 12, -4, -5, -6, 14, 16, 18, -7, -8, -9, -10];
const FP: [i8; 6] = [0, 2, -1, 4, -2, -3];

/// Likelihoods of one direction of motion
#[derive(Clone, Default)]
pub struct Comp { sign: u8, class: [u8; 10], class0: u8, bits: [u8; 10], fp0: [[u8; 3]; 2], fp: [u8; 3], hp0: u8, hp: u8 }
pub type Coefs = [[[u8; 3]; 6]; 6];
#[derive(Clone, Default)]
pub struct Probs {
    pub y: [[u8; 9]; 4], pub uv: [[u8; 9]; 10], pub part: [[u8; 3]; 16], /* [size][plane][inter] */ pub coef: [[[Coefs; 2]; 2]; 4], pub taste: [[u8; 2]; 4], pub mode: [[u8; 3]; 7],
    pub inter: [u8; 4], pub comp: [u8; 5], pub single: [[u8; 2]; 5], pub both: [u8; 5], pub tx: [[[u8; 3]; 2]; 4], pub skip: [u8; 3], joints: [u8; 3], mv: [Comp; 2],
}
#[derive(Clone, Default)]
pub struct CompSeen { sign: [u32; 2], class: [u32; 11], class0: [u32; 2], bits: [[u32; 2]; 10], fp0: [[u32; 4]; 2], fp: [u32; 4], hp0: [u32; 2], hp: [u32; 2] }
pub type CoefsSeen = [[[u32; 4]; 6]; 6];
/// How often each of them came
#[derive(Clone, Default)]
pub struct Seen {
    pub y: [[u32; 10]; 4], pub uv: [[u32; 10]; 10], pub part: [[u32; 4]; 16], pub coef: [[[CoefsSeen; 2]; 2]; 4], /* questions if there is more */ pub more: [[[[[u32; 6]; 6]; 2]; 2]; 4],
    pub taste: [[u32; 3]; 4], pub mode: [[u32; 4]; 7], pub inter: [[u32; 2]; 4], pub comp: [[u32; 2]; 5], pub single: [[[u32; 2]; 2]; 5], pub both: [[u32; 2]; 5], pub tx: [[[u32; 4]; 2]; 4],
    pub skip: [[u32; 2]; 3], joints: [u32; 4], mv: [CompSeen; 2],
}
impl Probs {
    pub fn first() -> Probs {
        let mut tx = [[[0; 3]; 2]; 4];
        for i in 0..2 { tx[1][i][..1].copy_from_slice(&TX8[i]); tx[2][i][..2].copy_from_slice(&TX16[i]); tx[3][i] = TX32[i]; }
        let c = |sign, class, class0| Comp { sign, class, class0, bits: [136, 140, 148, 160, 176, 192, 224, 234, 234, 240], fp0: [[128, 128, 64], [96, 112, 64]], fp: [64, 96, 64], hp0: 160, hp: 128 };
        Probs {
            y: IF_Y, uv: IF_UV, part: PART, coef: [COEF4, COEF8, COEF16, COEF32], taste: INTERP, mode: INTER_MODE, inter: [9, 102, 187, 225], comp: [239, 183, 119, 96, 41], single: SINGLE_REF,
            both: [50, 126, 123, 221, 226], tx, skip: [192, 128, 64], joints: [32, 64, 96],
            mv: [c(128, [224, 144, 192, 168, 192, 176, 192, 198, 198, 245], 216), c(128, [216, 128, 176, 160, 176, 176, 192, 198, 198, 208], 208)],
        }
    }
    /// A difference of motion: lines and columns, in eighths
    pub fn motion(&self, b: &mut Bool, d: &[u8], seen: &mut Seen, fine: bool) -> (i16, i16) {
        let j = b.tree(d, &JOINTS, &self.joints);
        seen.joints[j] += 1;
        let mut one = |k: usize| {
            let (p, s) = (&self.mv[k], &mut seen.mv[k]);
            let sign = b.bit(d, p.sign);
            s.sign[sign as usize] += 1;
            let c = b.tree(d, &CLASSES, &p.class);
            s.class[c] += 1;
            let mut v = 0;
            if c == 0 { v = b.bit(d, p.class0) as usize; s.class0[v] += 1; } else { for i in 0..c { let x = b.bit(d, p.bits[i]) as usize; s.bits[i][x] += 1; v |= x << i; } }
            let f = b.tree(d, &FP, if c == 0 { &p.fp0[v] } else { &p.fp });
            let h = !fine || b.bit(d, if c == 0 { p.hp0 } else { p.hp });
            if c == 0 { s.fp0[v][f] += 1; s.hp0[h as usize] += 1; } else { s.fp[f] += 1; s.hp[h as usize] += 1; }
            let m = (if c == 0 { 0 } else { 2 << (c + 2) }) + (v << 3 | f << 1 | h as usize) as i32 + 1;
            (if sign { -m } else { m }) as i16
        };
        let y = if j >= 2 { one(0) } else { 0 };
        (y, if j & 1 != 0 { one(1) } else { 0 })
    }
    /// What the likelihoods are for the next picture: `self` is what this one was read with, `old` what it started from.
    pub fn adapt(&mut self, old: &Probs, s: &Seen, h: &Head, after_key: bool, pick: bool) {
        let most = if !h.still() && after_key { 128 } else { 112 };
        for t in 0..4 { for p in 0..2 { for r in 0..2 { for b in 0..6 { for c in 0..if b == 0 { 3 } else { 6 } {
            let [zero, one, two, end] = s.coef[t][p][r][b][c];
            let (to, from) = (&mut self.coef[t][p][r][b][c], &old.coef[t][p][r][b][c]);
            for (m, (a, z)) in [(end, s.more[t][p][r][b][c].wrapping_sub(end)), (zero, one + two), (one, two)].into_iter().enumerate() { to[m] = blend(from[m], a, z, 24, |n| most * n / 24); }
        } } } } }
        if h.still() { return; }
        fn two(to: &mut u8, from: u8, s: &[u32; 2]) { *to = merge(from, s[0], s[1]); }
        for i in 0..4 { two(&mut self.inter[i], old.inter[i], &s.inter[i]); }
        for i in 0..5 { two(&mut self.comp[i], old.comp[i], &s.comp[i]); two(&mut self.both[i], old.both[i], &s.both[i]); for j in 0..2 { two(&mut self.single[i][j], old.single[i][j], &s.single[i][j]); } }
        for i in 0..7 { grow(&INTER, &old.mode[i], &s.mode[i], &mut self.mode[i]); }
        for i in 0..4 { grow(&INTRA, &old.y[i], &s.y[i], &mut self.y[i]); }
        for i in 0..10 { grow(&INTRA, &old.uv[i], &s.uv[i], &mut self.uv[i]); }
        for i in 0..16 { grow(&PARTS, &old.part[i], &s.part[i], &mut self.part[i]); }
        if h.taste == 4 { for i in 0..4 { grow(&TASTE, &old.taste[i], &s.taste[i], &mut self.taste[i]); } }
        if pick { for t in 1..4 { for i in 0..2 { for j in 0..t { let c = &s.tx[t][i]; self.tx[t][i][j] = merge(old.tx[t][i][j], c[j], c[j + 1..=t].iter().sum()); } } } }
        for i in 0..3 { two(&mut self.skip[i], old.skip[i], &s.skip[i]); }
        grow(&JOINTS, &old.joints, &s.joints, &mut self.joints);
        for i in 0..2 {
            let (to, from, s) = (&mut self.mv[i], &old.mv[i], &s.mv[i]);
            two(&mut to.sign, from.sign, &s.sign);
            grow(&CLASSES, &from.class, &s.class, &mut to.class);
            two(&mut to.class0, from.class0, &s.class0);
            for j in 0..10 { two(&mut to.bits[j], from.bits[j], &s.bits[j]); }
            for j in 0..2 { grow(&FP, &from.fp0[j], &s.fp0[j], &mut to.fp0[j]); }
            grow(&FP, &from.fp, &s.fp, &mut to.fp);
            if h.fine { two(&mut to.hp0, from.hp0, &s.hp0); two(&mut to.hp, from.hp, &s.hp); }
        }
    }
}
/// Move a likelihood towards what was seen: the more there was, the further.
fn blend(p: u8, a: u32, z: u32, full: u32, by: impl Fn(u32) -> u32) -> u8 {
    let n = a + z;
    if n == 0 { return p; }
    let q = ((a as u64 * 256 + (n as u64 >> 1)) / n as u64).clamp(1, 255) as u32;
    let f = by(n.min(full));
    (p as u32 * (256 - f) + q * f + 128 >> 8) as u8
}
fn merge(p: u8, a: u32, z: u32) -> u8 { blend(p, a, z, 20, |n| [0, 6, 12, 19, 25, 32, 38, 44, 51, 57, 64, 70, 76, 83, 89, 96, 102, 108, 115, 121, 128][n as usize]) }
fn grow(t: &[i8], from: &[u8], s: &[u32], to: &mut [u8]) {
    fn sum(i: usize, t: &[i8], from: &[u8], s: &[u32], to: &mut [u8]) -> u32 {
        let [a, z] = [t[i], t[i + 1]].map(|l| if l <= 0 { s[-l as usize] } else { sum(l as usize, t, from, s, to) });
        to[i >> 1] = merge(from[i >> 1], a, z);
        a + z
    }
    sum(0, t, from, s, to);
}

/// Parts of a picture that are treated differently
#[derive(Clone, Default)]
pub struct Segs { pub on: bool, pub map: bool, pub follow: bool, tree: [u8; 7], guess: [u8; 3], abs: bool, /* quantiser, edges, reference, nothing coded */ pub has: [[Option<i32>; 4]; 8] }
impl Segs {
    pub fn get(&self, s: u8, k: usize) -> Option<i32> { if self.on { self.has[s as usize & 7][k] } else { None } }
    pub fn read(&self, b: &mut Bool, d: &[u8]) -> u8 { b.tree(d, &SEGS, &self.tree) as u8 }
    pub fn same(&self, b: &mut Bool, d: &[u8], cx: usize) -> bool { b.bit(d, self.guess[cx]) }
    /// A level of a picture as this part sees it
    pub fn level(&self, s: u8, k: usize, all: i32, top: i32) -> i32 { self.get(s, k).map_or(all, |v| (if self.abs { v } else { all + v }).clamp(0, top)) }
}
/// What stays from picture to picture, apart from the likelihoods
#[derive(Clone, Default)]
pub struct Keep { pub segs: Segs, pub by_ref: [i32; 4], pub by_mode: [i32; 2], pub bt709: Option<bool>, pub full: bool }
/// The header that is not packed
#[derive(Clone, Default)]
pub struct Head {
    /// only show what is in this slot
    pub again: Option<usize>,
    pub key: bool, pub shown: bool, pub robust: bool, pub alone: bool, pub reset: u32, /* slots that this picture goes to */ pub fresh: u32,
    pub w: usize, pub h: usize, pub refs: [usize; 3], /* in front of this picture or behind it */ pub back: [bool; 4], /* motion in eighths */ pub fine: bool, /* filter between samples; 4: every block has its own */ pub taste: u8,
    pub save: bool, pub parallel: bool, pub cx: usize,
    pub level: i32, pub sharp: i32, pub deltas: bool, pub q: i32, pub dq: [i32; 3],
    /// logarithms of the number of tiles
    pub cols: u32, pub rows: u32,
    /// the packed header: where it starts, and its bytes
    pub at: usize, pub packed: usize,
}
impl Head {
    /// It is made from no other picture.
    pub fn still(&self) -> bool { self.key || self.alone }
    /// Everything starts anew.
    pub fn anew(&self) -> bool { self.still() || self.robust }
    pub fn exact(&self) -> bool { self.q == 0 && self.dq == [0; 3] }
}
struct Flat<'a> { d: &'a [u8], at: usize }
impl Flat<'_> {
    fn u(&mut self, n: usize) -> Option<u32> { let mut v = 0; for _ in 0..n { v = v << 1 | (*self.d.get(self.at >> 3)? >> (7 - self.at % 8) & 1) as u32; self.at += 1; } Some(v) }
    fn flag(&mut self) -> Option<bool> { Some(self.u(1)? != 0) }
    fn signed(&mut self, n: usize) -> Option<i32> { let v = self.u(n)? as i32; Some(if self.flag()? { -v } else { v }) }
    fn delta(&mut self, n: usize) -> Option<i32> { if self.flag()? { self.signed(n) } else { Some(0) } }
    fn size(&mut self) -> Option<(usize, usize)> { let w = self.u(16)? as usize + 1; Some((w, self.u(16)? as usize + 1)) }
}
impl Head {
    /// `old` has the sizes of the pictures in the slots.
    pub fn read(d: &[u8], k: &mut Keep, old: impl Fn(usize) -> Option<(usize, usize)>) -> Option<Head> {
        let mut b = Flat { d, at: 0 };
        // a fixed mark, and profile 0: 8 bits, and colours with half the lines and columns
        if b.u(2)? != 2 || b.u(2)? != 0 { return None; }
        let mut h = Head::default();
        if b.flag()? { h.again = Some(b.u(3)? as usize); h.shown = true; return Some(h); }
        h.key = !b.flag()?;
        h.shown = b.flag()?;
        h.robust = b.flag()?;
        if !h.key { h.alone = !h.shown && b.flag()?; h.reset = if h.robust { 0 } else { b.u(2)? }; }
        if h.still() {
            if b.u(24)? != 0x498342 { return None; }
            h.fresh = 255;
            if h.key { let c = b.u(3)?; if c == 7 { return None; } k.bt709 = match c { 2 => Some(true), 1 | 3 | 4 => Some(false), _ => None }; k.full = b.flag()?; } else { h.fresh = b.u(8)?; }
            (h.w, h.h) = b.size()?;
        } else {
            h.fresh = b.u(8)?;
            for i in 0..3 { h.refs[i] = b.u(3)? as usize; h.back[i + 1] = b.flag()?; }
            let mut as_ref = None;
            for i in 0..3 { if b.flag()? { as_ref = Some(old(h.refs[i])?); break; } }
            (h.w, h.h) = match as_ref { Some(s) => s, None => b.size()? };
        }
        // the size that it is meant to be shown in: players ask the file for that
        if b.flag()? { b.size()?; }
        if !h.still() { h.fine = b.flag()?; h.taste = if b.flag()? { 4 } else { [1, 0, 2, 3][b.u(2)? as usize] }; }
        (h.save, h.parallel) = if h.robust { (false, true) } else { (b.flag()?, b.flag()?) };
        h.cx = b.u(2)? as usize;
        if h.anew() { k.segs = Segs::default(); k.by_ref = [1, 0, -1, -1]; k.by_mode = [0; 2]; h.back = [false; 4]; }
        h.level = b.u(6)? as i32;
        h.sharp = b.u(3)? as i32;
        h.deltas = b.flag()?;
        if h.deltas && b.flag()? { for v in k.by_ref.iter_mut().chain(&mut k.by_mode) { if b.flag()? { *v = b.signed(6)?; } } }
        h.q = b.u(8)? as i32;
        for v in &mut h.dq { *v = b.delta(4)?; }
        let s = &mut k.segs;
        s.on = b.flag()?;
        s.map = s.on && b.flag()?;
        if s.map {
            for p in &mut s.tree { *p = if b.flag()? { b.u(8)? as u8 } else { 255 }; }
            s.follow = b.flag()?;
            for p in &mut s.guess { *p = if s.follow && b.flag()? { b.u(8)? as u8 } else { 255 }; }
        }
        if s.on && b.flag()? {
            s.abs = b.flag()?;
            for s in &mut s.has { for (k, v) in s.iter_mut().enumerate() {
                *v = None;
                if b.flag()? { let x = (b.u([8, 6, 2, 0][k])? as i32).min([255, 63, 3, 0][k]); *v = Some(if k < 2 && b.flag()? { -x } else { x }); }
            } }
        }
        let sb = h.w.div_ceil(64);
        while 64 << h.cols < sb { h.cols += 1; }
        while sb >> (h.cols + 1) >= 4 && b.flag()? { h.cols += 1; }
        if b.flag()? { h.rows = 1 + b.u(1)?; }
        h.packed = b.u(16)? as usize;
        h.at = b.at.div_ceil(8);
        if h.packed == 0 { None } else { Some(h) }
    }
}
/// The packed header: it changes likelihoods. What comes back: the biggest transform (4: every block has its own), and if blocks are made from two pictures (1: always, 2: some).
pub fn changes(d: &[u8], h: &Head, p: &mut Probs) -> Option<(usize, u8)> {
    let mut b = Bool::new(d, h.at, h.at.checked_add(h.packed)?)?;
    let b = &mut b;
    let tx = if h.exact() { 0 } else { let t = b.lit(d, 2); t + if t == 3 { b.lit(d, 1) } else { 0 } } as usize;
    if tx == 4 { for t in 1..4 { for i in 0..2 { for j in 0..t { b.diff(d, &mut p.tx[t][i][j]); } } } }
    for t in 0..=tx.min(3) { if b.lit(d, 1) != 0 { for p in p.coef[t].iter_mut().flatten() { for (k, p) in p.iter_mut().enumerate() { for p in &mut p[..if k == 0 { 3 } else { 6 }] { for p in p { b.diff(d, p); } } } } } }
    for p in &mut p.skip { b.diff(d, p); }
    if h.still() { return Some((tx, 0)); }
    for p in p.mode.iter_mut().flatten() { b.diff(d, p); }
    if h.taste == 4 { for p in p.taste.iter_mut().flatten() { b.diff(d, p); } }
    for p in &mut p.inter { b.diff(d, p); }
    let both = if h.back[2] == h.back[1] && h.back[3] == h.back[1] || b.lit(d, 1) == 0 { 0 } else { 1 + b.lit(d, 1) as u8 };
    if both == 2 { for p in &mut p.comp { b.diff(d, p); } }
    if both != 1 { for p in p.single.iter_mut().flatten() { b.diff(d, p); } }
    if both != 0 { for p in &mut p.both { b.diff(d, p); } }
    for p in p.y.iter_mut().flatten() { b.diff(d, p); }
    for p in p.part.iter_mut().flatten() { b.diff(d, p); }
    b.motion(d, &mut p.joints);
    for c in &mut p.mv { b.motion(d, std::slice::from_mut(&mut c.sign)); b.motion(d, &mut c.class); b.motion(d, std::slice::from_mut(&mut c.class0)); b.motion(d, &mut c.bits); }
    for c in &mut p.mv { for p in &mut c.fp0 { b.motion(d, p); } b.motion(d, &mut c.fp); }
    if h.fine { for c in &mut p.mv { b.motion(d, std::slice::from_mut(&mut c.hp0)); b.motion(d, std::slice::from_mut(&mut c.hp)); } }
    Some((tx, both))
}
#[cfg(test)]
mod test {
    /// The table of the specification that the rule in `diff` stands for
    #[test] fn steps() {
        let v: Vec<i32> = (0..255).map(|v: i32| if v < 20 { 7 + 13 * v } else { let k = v - 20; (k + 1 + (k + 6) / 12).min(253) }).collect();
        assert_eq!(v[..24], [7, 20, 33, 46, 59, 72, 85, 98, 111, 124, 137, 150, 163, 176, 189, 202, 215, 228, 241, 254, 1, 2, 3, 4]);
        // every number once, but for the last one
        let mut w = v[..254].to_vec();
        w.sort();
        assert_eq!(w, (1..=254).collect::<Vec<_>>());
        assert_eq!(v[254], 253);
    }
}
