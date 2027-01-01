//! The blocks of a picture: what the stream says about each of them, and how the samples come out of that.
use super::bits::{self, Bool, Head, Probs, Seen, Segs};
use super::edges::Masks;
use super::pixels::{self, Edge, From};
use super::tables::*;
use crate::video::Frame;
use std::rc::Rc;

/// Motion in eighths of a sample: lines down, columns right
#[derive(Clone, Copy, Default, PartialEq)] pub struct Mv { pub y: i16, pub x: i16 }
/// What later blocks want to know of this one, for every 8x8 samples of it
#[derive(Clone, Copy, Default)]
pub struct Cell {
    size: u8, skip: bool, tx: u8, taste: u8, /* its part of the picture was the expected one */ same: bool,
    /// 0 to 9 from its edge, 10 to 13 by motion: of all four quarters
    mode: [u8; 4],
    /// 0: none, from its edge; 1 to 3: the last, the golden, the other one; -1: no second one
    refs: [i8; 2],
    mv: [[Mv; 2]; 4],
}
impl Cell {
    fn moved(&self) -> bool { self.refs[0] > 0 }
    fn two(&self) -> bool { self.refs[1] > 0 }
}
/// What the next picture wants to know of this one
#[derive(Clone, Copy, Default)] pub struct Old { refs: [i8; 2], mv: [Mv; 2] }
/// A picture that others are made from, and how its size compares
pub struct Source { pub f: Rc<Frame>, /* size that counts */ pub w: usize, pub h: usize, /* ratio in 1/16384, step in sixteenths; 0: the same size */ pub by: [usize; 2], pub step: [usize; 2] }
pub const ROWS: usize = 16;

/// A picture that is being decoded
#[derive(Default)]
pub struct Pic {
    pub d: Vec<u8>, pub h: Head, pub p: Probs, pub seen: Seen, pub segs: Segs, /* biggest transform, 4: each its own */ pub tx: usize, pub both: u8, /* the reference that all pairs have, and the other two */ pub fixed: i8, pub var: [i8; 2],
    pub to: Rc<Frame>, pub cur: Frame, pub refs: [Option<Rc<Source>>; 3],
    /// size in cells of 8x8, and the length of a line of them in memory
    pub cols: usize, pub rows: usize, pub line: usize,
    pub cell: Vec<Cell>,
    /// contexts: what is above, and what is to the left
    pub up: [Vec<u8>; 3], pub left: [[u8; 16]; 3], pub cut_up: Vec<u8>, pub cut_left: [u8; 8],
    pub seg: Vec<u8>, pub seg_old: Vec<u8>, pub mvs: Vec<Old>, pub mvs_old: Vec<Old>, pub follow: bool,
    pub b: Bool, /* columns of this tile */ pub from: usize, pub end: usize,
    /// for every part: factors for the first number and the others, brightness and colours; and how smooth edges become, by reference and motion
    pub q: [[[i32; 2]; 2]; 8], pub level: [[[u8; 2]; 4]; 8],
    pub masks: Vec<Masks>,
    /// numbers of a transform, samples beyond an edge, and the mode of the colours of this block
    pub c: Vec<i16>, pub far: Vec<u8>, uv: u8,
    pub order: Order,
}
/// Where a block is, in cells
#[derive(Clone, Copy)] struct At { r: usize, c: usize, size: usize, w: usize, h: usize }

const WIDE: [u8; 13] = [1, 1, 1, 1, 1, 2, 2, 2, 4, 4, 4, 8, 8];
const HIGH: [u8; 13] = [1, 1, 1, 1, 2, 1, 2, 4, 2, 4, 8, 4, 8];
const NEW: u8 = 13;
/// Which waves a guess leaves over
const WAY: [u8; 10] = [0, 1, 2, 0, 3, 1, 2, 2, 1, 3];

impl Pic {
    #[inline(always)] fn bit(&mut self, p: u8) -> bool { self.b.bit(&self.d, p) }
    #[inline(always)] fn cell(&self, r: usize, c: usize) -> &Cell { &self.cell[r % ROWS * self.line + c] }
    fn above(&self, a: At) -> Option<&Cell> { if a.r > 0 { Some(self.cell(a.r - 1, a.c)) } else { None } }
    fn before(&self, a: At) -> Option<&Cell> { if a.c > self.from { Some(self.cell(a.r, a.c - 1)) } else { None } }

    /// A square of 64x64 or a part of it
    pub fn part(&mut self, r: usize, c: usize, size: usize) -> Option<()> {
        if r >= self.rows || c >= self.cols { return Some(()); }
        // 64: 3, 8: 0
        let n = (size - 3) / 3;
        let half = (1usize << n) >> 1;
        let cx = (self.cut_left[r & 7] >> n & 1) as usize * 2 + (self.cut_up[c] >> n & 1) as usize + n * 4;
        let p = if self.h.still() { KEY_PART[cx] } else { self.p.part[cx] };
        let k = match (r + half < self.rows, c + half < self.cols) {
            (true, true) => self.b.tree(&self.d, &bits::PARTS, &p),
            (false, true) => if self.bit(p[1]) { 3 } else { 1 },
            (true, false) => if self.bit(p[2]) { 3 } else { 2 },
            _ => 3,
        };
        self.seen.part[cx][k] += 1;
        let sub = SUBSIZE[k][size] as usize;
        if half == 0 { self.block(r, c, sub)?; } else {
            match k {
                0 => self.block(r, c, sub)?,
                1 => { self.block(r, c, sub)?; if r + half < self.rows { self.block(r + half, c, sub)?; } }
                2 => { self.block(r, c, sub)?; if c + half < self.cols { self.block(r, c + half, sub)?; } }
                _ => for i in 0..4 { self.part(r + half * (i >> 1), c + half * (i & 1), sub)?; },
            }
        }
        if half == 0 || k != 3 { let m = 1 << n; self.cut_up[c..c + m].fill(PART_CX[sub][0]); self.cut_left[r & 7..][..m].fill(PART_CX[sub][1]); }
        Some(())
    }
    fn block(&mut self, r: usize, c: usize, size: usize) -> Option<()> {
        let a = At { r, c, size, w: WIDE[size] as usize, h: HIGH[size] as usize };
        let (x, y) = (a.w.min(self.cols - c), a.h.min(self.rows - r));
        let (mut m, seg) = self.modes(a, x, y)?;
        m.size = size as u8;
        if m.skip { for p in 0..3 { let k = (p > 0) as usize; self.up[p][c * 2 >> k..][..a.w * 2 >> k].fill(0); self.left[p][(r & 7) * 2 >> k..][..a.h * 2 >> k].fill(0); } }
        // cells are written before the samples: nothing of them changes any more but `skip`
        if !m.moved() { self.still(a, &m, seg); } else {
            self.motion(a, &m)?;
            if !m.skip && self.rest(a, &m, seg) == 0 && size >= 3 { m.skip = true; }
        }
        for y in 0..y { let o = (r + y) % ROWS * self.line + c; self.cell[o..o + x].fill(m); }
        if !self.h.alone { let o = Old { refs: m.refs, mv: m.mv[3] }; for y in 0..y { let p = (r + y) * self.cols + c; self.mvs[p..p + x].fill(o); } }
        let level = self.level[seg as usize][m.refs[0].max(0) as usize][(m.moved() && m.mode[3] != 12) as usize];
        if level > 0 { self.masks[((r >> 3) & 1) * self.line / 8 + c / 8].block(r & 7, c & 7, (a.w, a.h), m.tx as usize, UV_TX[size][m.tx as usize] as usize, level, m.skip && m.moved()); }
        Some(())
    }

    fn modes(&mut self, a: At, x: usize, y: usize) -> Option<(Cell, u8)> {
        let mut m = Cell { refs: [0, -1], taste: 3, ..Default::default() };
        let still = self.h.still();
        let (up, left) = (self.above(a).copied(), self.before(a).copied());
        let seg = self.segment(a, x, y, still, &mut m, &up, &left);
        m.skip = self.segs.get(seg, 3).is_some() || { let cx = up.map_or(0, |c| c.skip as usize) + left.map_or(0, |c| c.skip as usize); let b = self.bit(self.p.skip[cx]); self.seen.skip[cx][b as usize] += 1; b };
        let moved = !still && match self.segs.get(seg, 2) {
            Some(k) => k != 0,
            None => {
                let cx = match (up, left) { (Some(u), Some(l)) => match (u.moved(), l.moved()) { (false, false) => 3, (true, true) => 0, _ => 1 }, (Some(e), None) | (None, Some(e)) => 2 * !e.moved() as usize, _ => 0 };
                let b = self.bit(self.p.inter[cx]);
                self.seen.inter[cx][b as usize] += 1;
                b
            }
        };
        let most = MAX_TX[a.size] as usize;
        m.tx = if self.tx == 4 && a.size >= 3 && !(m.skip && moved) {
            let big = |c: &Option<Cell>| c.map(|c| if c.skip { most } else { c.tx as usize });
            let (u, l) = (big(&up), big(&left));
            let (u, l) = (u.or(l).unwrap_or(most), l.or(u).unwrap_or(most));
            let cx = (u + l > most) as usize;
            let p = self.p.tx[most][cx];
            let mut t = 0;
            while t < most && self.bit(p[t]) { t += 1; }
            self.seen.tx[most][cx][t] += 1;
            t
        } else { most.min(self.tx) } as u8;
        if moved { self.inter(a, seg, &mut m, up, left)?; return Some((m, seg)); }
        // small blocks have a mode for each half or quarter
        let (w, h) = match a.size { 0 => (1, 1), 1 => (1, 2), 2 => (2, 1), _ => (2, 2) };
        for i in (0..2).step_by(h) { for j in (0..2).step_by(w) {
            let v = if still {
                let of = |c: &Option<Cell>, k: usize| c.map_or(0, |c| if c.moved() { 0 } else { c.mode[k] }) as usize;
                let u = if i > 0 { m.mode[j] as usize } else { of(&up, 2 + j) };
                let l = if j > 0 { m.mode[i * 2] as usize } else { of(&left, i * 2 + 1) };
                self.b.tree(&self.d, &bits::INTRA, &KEY_Y[u][l])
            } else {
                let g = GROUP[a.size] as usize;
                let v = self.b.tree(&self.d, &bits::INTRA, &self.p.y[if a.size < 3 { 0 } else { g }]);
                self.seen.y[if a.size < 3 { 0 } else { g }][v] += 1;
                v
            } as u8;
            for y in i..i + h { for x in j..j + w { m.mode[y * 2 + x] = v; } }
        } }
        let y = m.mode[3] as usize;
        // of blocks without motion nobody asks for it: here is the mode of the colours
        let v = self.b.tree(&self.d, &bits::INTRA, if still { &KEY_UV[y] } else { &self.p.uv[y] });
        if !still { self.seen.uv[y][v] += 1; }
        self.uv = v as u8;
        Some((m, seg))
    }
    /// Which part of the picture a block belongs to
    fn segment(&mut self, a: At, x: usize, y: usize, still: bool, m: &mut Cell, up: &Option<Cell>, left: &Option<Cell>) -> u8 {
        if !self.segs.on { return 0; }
        let line = self.cols;
        let at = a.r * line + a.c;
        let rows = (0..y).map(|y| at + y * line);
        if !self.segs.map {
            for o in rows.clone() { self.seg[o..o + x].copy_from_slice(&self.seg_old[o..o + x]); }
            return if still { 0 } else { rows.flat_map(|o| &self.seg_old[o..o + x]).copied().min().unwrap_or(0) };
        }
        let mut v = None;
        if !still && self.segs.follow {
            let cx = up.map_or(0, |c| c.same as usize) + left.map_or(0, |c| c.same as usize);
            m.same = self.segs.same(&mut self.b, &self.d, cx);
            if m.same { v = rows.clone().flat_map(|o| &self.seg_old[o..o + x]).copied().min(); }
        }
        let v = v.unwrap_or_else(|| self.segs.read(&mut self.b, &self.d));
        for o in rows { self.seg[o..o + x].fill(v); }
        v
    }

    fn inter(&mut self, a: At, seg: u8, m: &mut Cell, up: Option<Cell>, left: Option<Cell>) -> Option<()> {
        m.refs = self.sources(seg, &up, &left);
        let n = 1 + m.two() as usize;
        let near = &NEAR[a.size];
        // 0: both stand still, 1: one of them, 2: none and nothing new, 3: one is new, 4: both, 5: one has no motion at all, 6: both
        let cx = { let k: usize = near[..2].iter().filter_map(|p| self.near(a, *p)).map(|c| [0, 0, 3, 1].get((c.mode[3] as usize).wrapping_sub(10)).copied().unwrap_or(9)).sum(); [2, 3, 4, 1, 3, 0, 0, 0, 0, 5, 5, 0, 5, 0, 0, 0, 0, 0, 6][k] };
        let whole = if self.segs.get(seg, 3).is_some() { if a.size < 3 { return None; } 12 } else if a.size >= 3 { self.mode(cx) } else { 0 };
        m.taste = if self.h.taste < 4 { self.h.taste } else {
            let of = |c: &Option<Cell>| c.map_or(3, |c| c.taste) as usize;
            let (u, l) = (of(&up), of(&left));
            let cx = if u == l { u } else if l == 3 { u } else if u == 3 { l } else { 3 };
            let v = self.b.tree(&self.d, &bits::TASTE, &self.p.taste[cx]);
            self.seen.taste[cx][v] += 1;
            v as u8
        };
        let mut best = [Mv::default(); 2];
        if a.size >= 3 {
            let mut mv = [Mv::default(); 2];
            if whole != 12 {
                for k in 0..n { mv[k] = self.coarse(self.guesses(a, m.refs[k], None, whole == 11)[(whole == 11) as usize]); }
                if whole == NEW { mv = self.add(mv, n)?; }
            }
            *m = Cell { mode: [whole; 4], mv: [mv; 4], ..*m };
            return Some(());
        }
        for k in 0..n { best[k] = self.coarse(self.guesses(a, m.refs[k], None, false)[0]); }
        let (w, h) = (1 + (a.size == 2) as usize, 1 + (a.size == 1) as usize);
        for i in (0..2).step_by(h) { for j in (0..2).step_by(w) {
            let b = i * 2 + j;
            let v = self.mode(cx);
            let mut mv = [Mv::default(); 2];
            if v == NEW { mv = self.add(best, n)?; } else if v != 12 { for k in 0..n {
                let list = self.guesses(a, m.refs[k], Some(b), true);
                let done = |q: usize| m.mv[q][k];
                let other = |not: Mv, l: &[Mv]| l.iter().copied().find(|v| *v != not).unwrap_or_default();
                mv[k] = match (b, v) {
                    (0, _) => list[(v == 11) as usize],
                    (1 | 2, 10) => done(0),
                    (1 | 2, _) => other(done(0), &list),
                    (_, 10) => done(2),
                    _ => other(done(2), &[done(1), done(0), list[0], list[1]]),
                };
            } }
            for y in i..i + h { for x in j..j + w { m.mode[y * 2 + x] = v; m.mv[y * 2 + x] = mv; } }
        } }
        Some(())
    }
    fn mode(&mut self, cx: usize) -> u8 { let v = self.b.tree(&self.d, &bits::INTER, &self.p.mode[cx]); self.seen.mode[cx][v] += 1; 10 + v as u8 }
    /// New motion is a difference to what was guessed.
    fn add(&mut self, mut mv: [Mv; 2], n: usize) -> Option<[Mv; 2]> {
        for v in &mut mv[..n] {
            let (y, x) = self.p.motion(&mut self.b, &self.d, &mut self.seen, self.h.fine && v.y.unsigned_abs() < 64 && v.x.unsigned_abs() < 64);
            (v.y, v.x) = (v.y.wrapping_add(y), v.x.wrapping_add(x));
            if v.y.unsigned_abs() >= 1 << 14 || v.x.unsigned_abs() >= 1 << 14 { return None; }
        }
        Some(mv)
    }
    /// Without eighths, if this picture or this motion has none
    fn coarse(&self, v: Mv) -> Mv {
        if self.h.fine && v.y.unsigned_abs() < 64 && v.x.unsigned_abs() < 64 { return v; }
        let f = |x: i16| if x & 1 != 0 { x - x.signum() } else { x };
        Mv { y: f(v.y), x: f(v.x) }
    }
    fn near(&self, a: At, [y, x]: [i8; 2]) -> Option<&Cell> {
        let (r, c) = (a.r as isize + y as isize, a.c as isize + x as isize);
        if r < 0 || r >= self.rows as isize || c < self.from as isize || c >= self.end as isize { None } else { Some(self.cell(r as usize, c as usize)) }
    }
    /// Motion that the neighbours have, or that was here in the last picture: the first two that differ. `two`: is the second one wanted? `sub`: only for this quarter of the block.
    fn guesses(&self, a: At, of: i8, sub: Option<usize>, two: bool) -> [Mv; 2] {
        let mut l = [Mv::default(); 2];
        let mut n = 0;
        // true: enough
        let mut put = |v: Mv| { if n == 0 { l[0] = v; n = 1; !two } else if v != l[0] { l[1] = v; n = 2; true } else { false } };
        let turned = |v: Mv, r: i8| if self.h.back[r as usize] != self.h.back[of as usize] { Mv { y: v.y.wrapping_neg(), x: v.x.wrapping_neg() } } else { v };
        let old = if self.follow { self.mvs_old.get(a.r * self.cols + a.c) } else { None };
        let _ = 'all: {
            let mut any = false;
            for (i, p) in NEAR[a.size].iter().enumerate() {
                let c = match self.near(a, *p) { Some(c) => c, None => continue };
                any = true;
                let mv = match sub { Some(b) if i < 2 && c.size < 3 => c.mv[[[1, 2], [1, 3], [3, 2], [3, 3]][b][(p[1] == 0) as usize]], _ => c.mv[3] };
                if c.refs[0] == of { if put(mv[0]) { break 'all; } } else if c.refs[1] == of { if put(mv[1]) { break 'all; } }
            }
            if let Some(o) = old { if o.refs[0] == of { if put(o.mv[0]) { break 'all; } } else if o.refs[1] == of { if put(o.mv[1]) { break 'all; } } }
            // the same from other pictures, if that is all there is
            let mut others = |refs: [i8; 2], mv: [Mv; 2]| refs[0] > 0 && (refs[0] != of && put(turned(mv[0], refs[0])) || refs[1] > 0 && refs[1] != of && mv[1] != mv[0] && put(turned(mv[1], refs[1])));
            if any { for p in &NEAR[a.size] { if let Some(c) = self.near(a, *p) { if others(c.refs, c.mv[3]) { break 'all; } } } }
            if let Some(o) = old { others(o.refs, o.mv); }
        };
        // not further than 16 samples beyond the picture
        let side = |at: usize, n: usize, all: usize| (-(at as i32 * 64) - 128, (all as i32 - n as i32 - at as i32) * 64 + 128);
        let ((y0, y1), (x0, x1)) = (side(a.r, a.h, self.rows), side(a.c, a.w, self.cols));
        l.map(|v| Mv { y: (v.y as i32).clamp(y0, y1) as i16, x: (v.x as i32).clamp(x0, x1) as i16 })
    }

    /// Which pictures a block is made from
    fn sources(&mut self, seg: u8, up: &Option<Cell>, left: &Option<Cell>) -> [i8; 2] {
        if let Some(k) = self.segs.get(seg, 2) { return [k as i8, -1]; }
        let (fixed, var) = (self.fixed, self.var);
        let i = |b: bool| b as usize;
        // both neighbours, or the only one
        let pair = match (up, left) { (Some(u), Some(l)) => Some((*u, *l)), _ => None };
        let one = up.or(*left);
        let both = if self.both < 2 { self.both == 1 } else {
            let cx = match (pair, one) {
                (Some((u, l)), _) => match (u.two(), l.two()) { (false, false) => i((u.refs[0] == fixed) ^ (l.refs[0] == fixed)), (true, true) => 4, (false, _) => 2 + i(u.refs[0] == fixed || !u.moved()), (_, false) => 2 + i(l.refs[0] == fixed || !l.moved()) },
                (_, Some(e)) => if e.two() { 3 } else { i(e.refs[0] == fixed) },
                _ => 1,
            };
            let b = self.bit(self.p.comp[cx]);
            self.seen.comp[cx][i(b)] += 1;
            b
        };
        if both {
            let fix = i(self.h.back[fixed as usize]);
            // the one of the two that is not the fixed one
            let free = |c: &Cell| if c.two() { c.refs[1 - fix] } else { c.refs[0] };
            let cx = match (pair, one) {
                (Some((u, l)), _) => match (u.moved(), l.moved()) {
                    (false, false) => 2,
                    (true, false) => 1 + 2 * i(free(&u) != var[1]),
                    (false, true) => 1 + 2 * i(free(&l) != var[1]),
                    _ => {
                        let (a, b) = (free(&u), free(&l));
                        if a == b && a == var[1] { 0 } else {
                            match (u.two(), l.two()) {
                                (false, false) => if a == fixed && b == var[0] || b == fixed && a == var[0] { 4 } else if a == b { 3 } else { 1 },
                                (true, true) => if a == b { 4 } else { 2 },
                                (ut, _) => { let (c, s) = if ut { (a, b) } else { (b, a) }; if c == var[1] && s != var[1] { 1 } else if s == var[1] && c != var[1] { 2 } else { 4 } }
                            }
                        }
                    }
                },
                (_, Some(e)) => if !e.moved() { 2 } else if e.two() { 4 * i(free(&e) != var[1]) } else { 3 * i(e.refs[0] != var[1]) },
                _ => 2,
            };
            let b = self.bit(self.p.both[cx]);
            self.seen.both[cx][i(b)] += 1;
            let mut r = [0; 2];
            (r[fix], r[1 - fix]) = (fixed, var[i(b)]);
            return r;
        }
        let has = |c: &Cell, r: i8| c.refs[0] == r || c.refs[1] == r;
        let cx = match (pair, one) {
            (Some((u, l)), _) => match (u.moved(), l.moved()) {
                (false, false) => 2,
                (true, true) => match (u.two(), l.two()) {
                    (true, true) => 1 + i(has(&u, 1) || has(&l, 1)),
                    (false, false) => 2 * i(u.refs[0] == 1) + 2 * i(l.refs[0] == 1),
                    (ut, _) => { let (s, c) = if ut { (l, u) } else { (u, l) }; 3 * i(s.refs[0] == 1) + i(has(&c, 1)) }
                },
                (um, _) => { let e = if um { u } else { l }; if e.two() { 1 + i(has(&e, 1)) } else { 4 * i(e.refs[0] == 1) } }
            },
            (_, Some(e)) => if !e.moved() { 2 } else if e.two() { 1 + i(has(&e, 1)) } else { 4 * i(e.refs[0] == 1) },
            _ => 2,
        };
        let b = self.bit(self.p.single[cx][0]);
        self.seen.single[cx][0][i(b)] += 1;
        if !b { return [1, -1]; }
        let cx = match (pair, one) {
            (Some((u, l)), _) => match (u.moved(), l.moved()) {
                (false, false) => 2,
                (true, true) => match (u.two(), l.two()) {
                    (true, true) => if u.refs == l.refs { 3 * i(has(&u, 2)) } else { 2 },
                    (false, false) => match (u.refs[0], l.refs[0]) { (1, 1) => 3, (1, e) | (e, 1) => 4 * i(e == 2), (a, b) => 2 * i(a == 2) + 2 * i(b == 2) },
                    (ut, _) => { let (s, c) = if ut { (l, u) } else { (u, l) }; let g = i(has(&c, 2)); match s.refs[0] { 2 => 3 + g, 3 => g, _ => 1 + 2 * g } }
                },
                (um, _) => { let e = if um { u } else { l }; if e.two() { 1 + 2 * i(has(&e, 2)) } else if e.refs[0] == 1 { 3 } else { 4 * i(e.refs[0] == 2) } }
            },
            (_, Some(e)) => if !e.moved() || e.refs[0] == 1 && !e.two() { 2 } else if e.two() { 3 * i(has(&e, 2)) } else { 4 * i(e.refs[0] == 2) },
            _ => 2,
        };
        let b = self.bit(self.p.single[cx][1]);
        self.seen.single[cx][1][i(b)] += 1;
        [2 + b as i8, -1]
    }

    /// Guess from the edge, block by block, and correct each at once: the next one starts from it.
    fn still(&mut self, a: At, m: &Cell, seg: u8) {
        for p in 0..3 {
            let k = (p > 0) as usize;
            let t = if p == 0 { m.tx } else { UV_TX[a.size][m.tx as usize] } as usize;
            let (n, step) = (4 << t, 1 << t);
            let (w, x1, y1) = (a.w * 2 >> k, (a.w * 2).min((self.cols - a.c) * 2) >> k, (a.h * 2).min((self.rows - a.r) * 2) >> k);
            let (base, st) = self.cur.plane(p);
            // samples to the edge of the picture, in whole cells
            let (wide, high) = ((self.cols - a.c) * 8 >> k, (self.rows - a.r) * 8 >> k);
            let o = base + (a.r * st + a.c) * (8 >> k);
            for y in (0..y1).step_by(step) { for x in (0..x1).step_by(step) {
                let mode = if p > 0 { self.uv } else if t == 0 { m.mode[(y & 1) * 2 + (x & 1)] } else { m.mode[3] };
                let (up, left) = (y > 0 || a.r > 0, x > 0 || a.c > self.from);
                let (px, py) = (x * 4, y * 4);
                let o = o + py * st + px;
                let mut e = Edge { up: [127; 65], left: [129; 32] };
                let d = &mut self.cur.px;
                if up {
                    let right = n == 4 && x + 1 < w;
                    let has = (if right { 8 } else { n }).min(wide - px);
                    let (head, rest) = e.up[1..].split_at_mut(has);
                    head.copy_from_slice(&d[o - st..][..has]);
                    rest.fill(head[has - 1]);
                    e.up[0] = if left { d[o - st - 1] } else { 129 };
                }
                if left { let has = n.min(high - py); for i in 0..has { e.left[i] = d[o + i * st - 1]; } let v = e.left[has - 1]; e.left[has..].fill(v); }
                pixels::guess(mode, n, &e, (up, left), &mut d[o..], st);
                if !m.skip {
                    let way = if p > 0 || t == 3 || self.h.exact() { 0 } else { WAY[mode as usize] as usize };
                    self.fix(a, p, x, y, t, way, seg, false, o, st);
                }
            } }
        }
    }
    /// What motion left over. How many numbers there were
    fn rest(&mut self, a: At, m: &Cell, seg: u8) -> usize {
        let mut all = 0;
        for p in 0..3 {
            let k = (p > 0) as usize;
            let t = if p == 0 { m.tx } else { UV_TX[a.size][m.tx as usize] } as usize;
            let (x1, y1) = ((a.w * 2).min((self.cols - a.c) * 2) >> k, (a.h * 2).min((self.rows - a.r) * 2) >> k);
            let (base, st) = self.cur.plane(p);
            let o = base + (a.r * st + a.c) * (8 >> k);
            for y in (0..y1).step_by(1 << t) { for x in (0..x1).step_by(1 << t) { all += self.fix(a, p, x, y, t, 0, seg, true, o + (y * st + x) * 4, st); } }
        }
        all
    }
    /// Read the numbers of a transform and add what they stand for.
    fn fix(&mut self, a: At, p: usize, x: usize, y: usize, t: usize, way: usize, seg: u8, moved: bool, o: usize, st: usize) -> usize {
        let k = (p > 0) as usize;
        let (c, r, n) = ((a.c * 2 >> k) + x, ((a.r & 7) * 2 >> k) + y, 1 << t);
        let cx = self.up[p][c..c + n].iter().any(|v| *v != 0) as usize + self.left[p][r..r + n].iter().any(|v| *v != 0) as usize;
        let got = self.numbers(t, k, moved as usize, cx, way, self.q[seg as usize & 7][k]);
        // beyond the picture there is nothing
        let (w, h) = ((self.cols * 2 >> k).min(c + n) - c, ((self.rows - (a.r & !7)) * 2 >> k).min(r + n) - r);
        let v = (got > 0) as u8;
        self.up[p][c..c + w].fill(v);
        self.up[p][c + w..c + n].fill(0);
        self.left[p][r..r + h].fill(v);
        self.left[p][r + h..r + n].fill(0);
        if got > 0 { let d = &mut self.cur.px[o..]; if self.h.exact() { super::waves::exact(&mut self.c, d, st) } else { pixels::add(&mut self.c, t, way, got, d, st) } }
        got
    }
    fn numbers(&mut self, t: usize, plane: usize, moved: usize, cx: usize, way: usize, q: [i32; 2]) -> usize {
        let scan = &self.order[t * 3 + way % 3];
        let bands: &[u8] = if t == 0 { &[0, 1, 1, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 5, 5, 5] } else { &[0, 1, 1, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4] };
        let (probs, seen, more) = (&self.p.coef[t][plane][moved], &mut self.seen.coef[t][plane][moved], &mut self.seen.more[t][plane][moved]);
        let (d, mut b) = (&self.d[..], self.b);
        // how big the neighbours of a number are says how big it may be
        let mut size = [0u8; 1024];
        let (all, half) = (16usize << (2 * t), (t == 3) as u32);
        let (mut i, mut cx, mut q_) = (0, cx, q[0]);
        'end: while i < all {
            let mut band = *bands.get(i).unwrap_or(&5) as usize;
            let mut p = &probs[band][cx];
            more[band][cx] += 1;
            if !b.bit(d, p[0]) { seen[band][cx][3] += 1; break; }
            while !b.bit(d, p[1]) {
                seen[band][cx][0] += 1;
                q_ = q[1];
                size[scan[i].0 as usize] = 0;
                i += 1;
                if i >= all { break 'end; }
                let s = &scan[i];
                cx = (1 + size[s.1 as usize & 1023] + size[s.2 as usize & 1023] >> 1) as usize;
                band = *bands.get(i).unwrap_or(&5) as usize;
                p = &probs[band][cx];
            }
            let (v, big) = if !b.bit(d, p[2]) { seen[band][cx][1] += 1; (1, 1) } else {
                seen[band][cx][2] += 1;
                let p = &PARETO[p[2] as usize - 1];
                let mut more = |from: i32, p: &[u8]| from + p.iter().fold(0, |a, p| a << 1 | b.bit(d, *p) as i32);
                if more(0, &p[..1]) == 0 { if more(0, &p[1..2]) == 0 { (2, 2) } else { (more(3, &p[2..3]), 3) } }
                else if more(0, &p[3..4]) == 0 { if more(0, &p[4..5]) == 0 { (more(5, &[159]), 4) } else { (more(7, &[165, 145]), 4) } }
                else if more(0, &p[5..6]) == 0 { if more(0, &p[6..7]) == 0 { (more(11, &[173, 148, 140]), 5) } else { (more(19, &[176, 155, 140, 135]), 5) } }
                else if more(0, &p[7..8]) == 0 { (more(35, &[180, 157, 141, 134, 130]), 5) }
                else { (more(67, &[254, 254, 254, 252, 249, 243, 230, 196, 177, 153, 140, 133, 130, 129]), 5) }
            };
            let s = &scan[i];
            size[s.0 as usize & 1023] = big;
            let v = v * q_ >> half;
            self.c[s.3 as usize] = if b.bit(d, 128) { -v } else { v } as i16;
            q_ = q[1];
            i += 1;
            if i < all { let s = &scan[i]; cx = (1 + size[s.1 as usize & 1023] + size[s.2 as usize & 1023] >> 1) as usize; }
        }
        self.b = b;
        i
    }

    /// Fetch a block from where it was in other pictures.
    fn motion(&mut self, a: At, m: &Cell) -> Option<()> {
        for k in 0..1 + m.two() as usize {
            let s = self.refs[m.refs[k] as usize - 1].clone()?;
            for p in 0..3 {
                let c = (p > 0) as usize;
                let (x, y, w, h) = (a.c * 8 >> c, a.r * 8 >> c, a.w * 8 >> c, a.h * 8 >> c);
                if a.size >= 3 { self.fetch(&s, p, (x, y), (0, 0), (w, h), (w, h), m.mv[3][k], m.taste, k > 0)?; continue; }
                if c == 0 { for i in 0..4 { self.fetch(&s, p, (x, y), (i % 2 * 4, i / 2 * 4), (4, 4), (w, h), m.mv[i][k], m.taste, k > 0)?; } continue; }
                // four quarters of the brightness share one block of the colours
                let mean = |f: fn(&Mv) -> i16| { let s: i32 = m.mv.iter().map(|v| f(&v[k]) as i32).sum(); ((s + if s < 0 { -2 } else { 2 }) / 4) as i16 };
                self.fetch(&s, p, (x, y), (0, 0), (w, h), (w, h), Mv { y: mean(|v| v.y), x: mean(|v| v.x) }, m.taste, k > 0)?;
            }
        }
        Some(())
    }
    /// `at`: the block, `off`: a part of it, of the size (w, h)
    fn fetch(&mut self, s: &Source, p: usize, at: (usize, usize), off: (usize, usize), (w, h): (usize, usize), block: (usize, usize), mv: Mv, taste: u8, mean: bool) -> Option<()> {
        let c = (p > 0) as usize;
        let taps = &TAPS[taste as usize];
        let (fw, fh) = ((s.w + c >> c) as isize, (s.h + c >> c) as isize);
        let (base, st) = s.f.plane(p);
        let (mx, my) = ((mv.x as isize) << (1 - c), (mv.y as isize) << (1 - c));
        let (to, line) = self.cur.plane(p);
        let to = to + (at.1 + off.1) * line + at.0 + off.0;
        // `need` samples from `from` on. Beyond the edge the outermost ones go on for ever.
        let get = |from: [isize; 2], need: [usize; 2], t: &mut [u8]| {
            let ([x, y], [nw, nh]) = (from, need);
            if x >= 0 && y >= 0 && x + nw as isize <= fw && y + nh as isize <= fh { return Some(base + y as usize * st + x as usize); }
            let (l, r) = ((-x).clamp(0, nw as isize) as usize, (fw - x).clamp(0, nw as isize) as usize);
            for j in 0..nh {
                let src = &s.f.px[base + (y + j as isize).clamp(0, fh - 1) as usize * st..][..fw as usize];
                let d = &mut t[j * 160..][..nw];
                if l < r { d[l..r].copy_from_slice(&src[(x + l as isize) as usize..][..r - l]); }
                d[..l.min(nw)].fill(src[0]);
                if r < nw { d[r.max(l)..].fill(src[fw as usize - 1]); }
            }
            None
        };
        if s.step == [0; 2] {
            let (x, y) = ((at.0 + off.0) as isize + (mx >> 4), (at.1 + off.1) as isize + (my >> 4));
            let (fx, fy) = ((mx & 15) as usize, (my & 15) as usize);
            let (px, py) = (if fx > 0 { 3 } else { 0 }, if fy > 0 { 3 } else { 0 });
            let need = [w + if fx > 0 { 7 } else { 0 }, h + if fy > 0 { 7 } else { 0 }];
            let f = match get([x - px, y - py], need, &mut self.far) { Some(o) => From { s: &s.f.px, o: o + py as usize * st + px as usize, st }, None => From { s: &self.far, o: py as usize * 160 + px as usize, st: 160 } };
            pixels::fetch(f, &mut self.cur.px[to..], line, w, h, (if fx > 0 { Some(&taps[fx]) } else { None }, if fy > 0 { Some(&taps[fy]) } else { None }), mean);
            return Some(());
        }
        let by = |v: isize, k: usize| (v as i64 * s.by[k] as i64 >> 14) as isize;
        let axis = |k: usize, at: usize, off: usize, mv: isize, n: usize, block: usize, cells: usize| {
            // motion that leads too far away ends just outside
            let (lo, hi) = (-(at as isize) * 16 - (4 + block as isize) * 16, ((cells * 8 >> c) as isize - block as isize - at as isize) * 16 + (4 + block as isize) * 16 - 16);
            let mv = by(mv.clamp(lo, hi), k) + (by((((at << c) + off) * 16) as isize, k) & 15);
            let (start, exact) = (by((at + off) as isize, k), by(((at + off) * 16) as isize, k));
            let (first, last) = (start + (mv >> 4), (exact + mv + ((n - 1) * s.step[k]) as isize >> 4) + 1);
            (first - 3, (last + 4 - (first - 3) + 1) as usize, (mv & 15) as usize)
        };
        let ((x, nw, fx), (y, nh, fy)) = (axis(0, at.0, off.0, mx, w, block.0, self.cols), axis(1, at.1, off.1, my, h, block.1, self.rows));
        // what the filter may touch can be one more than what counts for the edge
        let (rw, rh) = (((w - 1) * s.step[0] + fx >> 4) + 8, ((h - 1) * s.step[1] + fy >> 4) + 8);
        let f = match get([x, y], [nw.max(rw), nh.max(rh)], &mut self.far) { Some(o) => From { s: &s.f.px, o: o + 3 * st + 3, st }, None => From { s: &self.far, o: 3 * 160 + 3, st: 160 } };
        pixels::scaled(f, &mut self.cur.px[to..], line, w, h, taps, (fx, fy), (s.step[0], s.step[1]), mean);
        Some(())
    }
}
/// A place in a transform: in lines, two neighbours that come earlier, and in columns
type Step = (i16, i16, i16, i16);
pub struct Order(Vec<Vec<Step>>);
impl std::ops::Deref for Order { type Target = [Vec<Step>]; fn deref(&self) -> &[Vec<Step>] { &self.0 } }
impl Default for Order {
    fn default() -> Order {
        let all: [&[i16]; 12] = [&SCAN4, &ROW4, &COL4, &SCAN8, &ROW8, &COL8, &SCAN16, &ROW16, &COL16, &SCAN32, &SCAN32, &SCAN32];
        Order(all.iter().enumerate().map(|(k, s)| {
            let n = 4i16 << (k / 3);
            s.iter().map(|p| {
                let (r, c) = (p / n, p % n);
                let (up, left) = (p - n, p - 1);
                let (a, b) = match (r > 0, c > 0) { (true, true) => match k % 3 { 0 => (up, left), 1 => (left, left), _ => (up, up) }, (true, _) => (up, up), (_, true) => (left, left), _ => (0, 0) };
                (*p, a, b, c * n + r)
            }).collect()
        }).collect())
    }
}
