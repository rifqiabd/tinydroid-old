//! A decoder for VP9 (profile 0: 8 bits, colours with half the lines and columns). It follows the
//! description of the format by Google and, where that leaves something open, libvpx (see NOTICE).
//!
//! A packet is one picture, or several: some are never shown, and only serve others. All blocks are
//! packed with likelihoods that follow what came before, so nothing can be left out.
mod bits;
mod block;
mod edges;
mod pixels;
mod tables;
mod waves;
#[cfg(target_arch = "x86_64")] mod wide;
use crate::video::{self, Frame, Job, Px, Reader, Told};
use bits::{Bool, Head, Keep, Probs};
use block::{Pic, Source, ROWS};
use std::rc::Rc;

#[derive(Default)]
struct State {
    t: Told, k: Keep,
    /// pictures that the next ones may be made from, and likelihoods that they may start with
    slots: [Option<Rc<Frame>>; 8], saved: [Probs; 4],
    pic: Option<Box<Pic>>, spare: Option<Box<Pic>>,
    /// of the picture before: its size, was it shown, a key, one without motion in between
    last: (usize, usize), shown: bool, key: bool, alone: bool,
    /// where the tiles of this picture are in the data, those of the current line of tiles, and the place: line of tiles, column of tiles, line and column of 64x64
    tiles: Vec<(usize, usize)>, bools: Vec<Bool>, at: [usize; 4], over: bool,
    size: Option<(usize, usize, [usize; 4])>,
}
pub fn reader() -> Box<dyn Reader> { Box::new(State::default()) }

/// Several pictures in one packet: the list of their lengths is at the end, between two equal marks.
fn split(d: &[u8]) -> Vec<(usize, usize)> {
    let whole = vec![(0, d.len())];
    let m = match d.last() { Some(m) if m & 0xe0 == 0xc0 => *m, _ => return whole };
    let (n, size) = ((m & 7) as usize + 1, (m >> 3 & 3) as usize + 1);
    let list = 2 + n * size;
    if d.len() < list || d[d.len() - list] != m { return whole; }
    let (mut at, end) = (0, d.len() - list);
    let mut o = vec![];
    for l in d[end + 1..d.len() - 1].chunks(size) {
        let l = l.iter().rev().fold(0usize, |a, b| a << 8 | *b as usize);
        if l > end - at { break; }
        if l > 0 { o.push((at, at + l)); }
        at += l;
    }
    o
}
/// First of `n` parts of `all` squares, in cells of 8x8
fn border(i: usize, log: u32, all: usize) -> usize { let sb = all.div_ceil(8); (i * sb >> log) * 8 }

impl Reader for State {
    fn told(&mut self) -> &mut Told { &mut self.t }
    fn heard(&self) -> &Told { &self.t }
    fn fresh(&self, _: bool) -> Box<dyn Reader> { Box::new(State { size: self.size, ..Default::default() }) }
    fn split(&self, d: &[u8]) -> Vec<(usize, usize)> { split(d) }
    fn whole(&self) -> bool { true }
    fn first(&self, _: &[u8]) -> bool { true }
    fn now(&self) -> Option<&Rc<Frame>> { self.pic.as_ref().map(|p| &p.to) }
    fn size(&self) -> Option<(usize, usize, [usize; 4])> { self.size }
    fn nal(&mut self, d: &[u8], pts: i64) -> Option<()> {
        let slots = &self.slots;
        let h = Head::read(d, &mut self.k, |i| slots[i].as_ref().map(|f| (f.crop[2], f.crop[3])))?;
        let plan = self.t.job == Job::Plan;
        if let Some(i) = h.again {
            // one that was hidden until now. It gets its own time, so it is another picture.
            let f = self.slots[i].clone()?;
            self.t.ids += 1;
            let id = self.t.ids;
            let make = || Frame { w: f.w, h: f.h, crop: f.crop, px: Px::new(f.bytes()), pts, full: f.full, bt709: f.bt709, id, refd: true, ..Default::default() };
            self.size = Some((f.w, f.h, f.crop));
            if plan { let f = self.t.promise(make()); self.t.out.push_back(f); return Some(()); }
            let to = self.t.promised(make);
            to.px.open(&*to);
            let mut px = to.px.lend();
            if px.len() == f.px.len() { px.copy_from_slice(&f.px); }
            self.t.kept(&to);
            return Some(());
        }
        // nobody makes bigger ones: this is broken, and would only take memory
        if h.w * h.h > 8192 * 4352 || h.w > 16384 || h.h > 16384 { return None; }
        if !h.still() && h.refs.iter().any(|r| self.slots[*r].is_none()) { return None; }
        let (w, tall) = (h.w.next_multiple_of(64), h.h.next_multiple_of(64));
        self.t.ids += 1;
        let (id, full, bt709) = (self.t.ids, self.k.full, self.k.bt709.unwrap_or_else(|| video::wide(h.w, h.h)));
        let crop = [0, 0, h.w, h.h];
        let make = || Frame { w, h: tall, crop, px: Px::new(w * tall * 3 / 2), pts, full, bt709, key: h.key, id, refd: true, ..Default::default() };
        self.size = Some((w, tall, crop));
        if plan {
            let f = self.t.promise(make());
            if h.shown { self.t.out.push_back(f.clone()); }
            for (i, s) in self.slots.iter_mut().enumerate() { if h.fresh >> i & 1 != 0 { *s = Some(f.clone()); } }
            return Some(());
        }
        let mut p = self.spare.take().unwrap_or_default();
        p.to = self.t.promised(make);
        p.to.px.open(&*p.to);
        p.cur = Frame { w: p.to.w, h: p.to.h, px: p.to.px.lend(), ..Default::default() };
        p.refs = [0, 1, 2].map(|i| if h.still() { None } else { self.slots[h.refs[i]].as_ref().and_then(|f| {
            let (rw, rh) = (f.crop[2], f.crop[3]);
            if 2 * h.w < rw || 2 * h.h < rh || h.w > 16 * rw || h.h > 16 * rh { return None; }
            let by = [(rw << 14) / h.w, (rh << 14) / h.h];
            Some(Rc::new(Source { f: f.clone(), w: rw, h: rh, by, step: if (rw, rh) == (h.w, h.h) { [0; 2] } else { by.map(|b| 16 * b >> 14) } }))
        }) });
        p.d.clear();
        p.d.extend_from_slice(d);
        p.h = h;
        let good = (p.to.w, p.to.h) == (w, tall) && self.begin(&mut p).is_some();
        self.pic = Some(p);
        self.over = false;
        if !good { self.give_up(); return None; }
        Some(())
    }
    fn step(&mut self, n: &mut usize) -> bool {
        while *n > 0 {
            if self.pic.is_none() || self.over { return true; }
            *n = n.saturating_sub(16);
            if self.square().is_none() { self.t.bad += 1; self.give_up(); }
        }
        self.over || self.pic.is_none()
    }
    fn finish(&mut self) {
        let mut p = match self.pic.take() { Some(p) => p, None => return };
        if !p.h.robust && !p.h.parallel { let old = self.saved[p.h.cx].clone(); let mut q = std::mem::take(&mut p.p); q.adapt(&old, &p.seen, &p.h, self.key, p.tx == 4); p.p = q; }
        if p.h.save { self.saved[p.h.cx] = p.p.clone(); }
        { let p = &mut *p; std::mem::swap(&mut p.mvs, &mut p.mvs_old); if p.segs.on { std::mem::swap(&mut p.seg, &mut p.seg_old); } }
        (self.last, self.shown, self.key, self.alone) = ((p.h.w, p.h.h), p.h.shown, p.h.key, p.h.alone);
        let to = std::mem::take(&mut p.to);
        for (i, s) in self.slots.iter_mut().enumerate() { if p.h.fresh >> i & 1 != 0 { *s = Some(to.clone()); } }
        p.refs = Default::default();
        p.cur = Default::default();
        self.spare = Some(p);
        self.t.kept(&to);
        if self.t.job == Job::Pass { self.t.job = Job::Decode; }
    }
}
impl State {
    /// Everything that is known before the first block
    fn begin(&mut self, p: &mut Pic) -> Option<()> {
        let h = &mut p.h;
        let (cols, rows) = (h.w.div_ceil(8), h.h.div_ceil(8));
        if (cols, rows) != (p.cols, p.rows) || p.cell.is_empty() {
            (p.cols, p.rows, p.line) = (cols, rows, cols.next_multiple_of(8));
            p.cell = vec![Default::default(); p.line * ROWS];
            p.masks = vec![Default::default(); p.line / 8 * 2];
            p.up = [2, 1, 1].map(|k| vec![0; p.line * k]);
            p.cut_up = vec![0; p.line];
            p.seg = vec![0; cols * rows];
            p.seg_old = vec![0; cols * rows];
            p.mvs = vec![Default::default(); cols * rows];
            p.mvs_old = vec![Default::default(); cols * rows];
            p.c = vec![0; 1032];
            p.far = vec![0; 160 * 160];
        }
        if h.anew() {
            p.seg.fill(0);
            p.seg_old.fill(0);
            let first = Probs::first();
            if h.key || h.robust || h.reset == 3 { self.saved = [0; 4].map(|_| first.clone()); } else if h.reset == 2 { self.saved[h.cx] = first; }
            h.cx = 0;
        }
        p.p = self.saved[h.cx].clone();
        // nothing was ever saved there
        if p.p.skip[0] == 0 { return None; }
        (p.tx, p.both) = bits::changes(&p.d, h, &mut p.p)?;
        p.seen = Default::default();
        p.segs = self.k.segs.clone();
        (p.fixed, p.var) = if h.back[1] == h.back[2] { (3, [1, 2]) } else if h.back[1] == h.back[3] { (2, [1, 3]) } else { (1, [2, 3]) };
        for s in 0..8 {
            let q = p.segs.level(s, 0, h.q, 255);
            let f = |t: &[i16; 256], d: i32| t[(q + d).clamp(0, 255) as usize] as i32;
            p.q[s as usize] = [[f(&tables::DC, h.dq[0]), f(&tables::AC, 0)], [f(&tables::DC, h.dq[1]), f(&tables::AC, h.dq[2])]];
            let l = p.segs.level(s, 1, h.level, 63);
            let by = 1 << (h.level >> 5);
            for r in 0..4 { for m in 0..2 {
                p.level[s as usize][r][m] = if h.level == 0 { 0 } else if !h.deltas { l } else { (l + by * (self.k.by_ref[r] + if r > 0 { self.k.by_mode[m] } else { 0 })).clamp(0, 63) } as u8;
            } }
        }
        p.follow = !h.robust && (h.w, h.h) == self.last && !self.alone && self.shown;
        for u in &mut p.up { u.fill(0); }
        p.cut_up.fill(0);
        // where the tiles are: all but the last one tell their length
        let n = 1usize << (h.cols + h.rows);
        let mut at = h.at + h.packed;
        self.tiles.clear();
        for i in 0..n {
            let l = if i + 1 == n { p.d.len().checked_sub(at)? } else { let l = u32::from_be_bytes(p.d.get(at..at + 4)?.try_into().ok()?) as usize; at += 4; l };
            if l > p.d.len() - at { return None; }
            self.tiles.push((at, at + l));
            at += l;
        }
        self.at = [0; 4];
        self.line(p)
    }
    /// Begin a line of tiles, or go on to the next one if this one is empty. Behind the last one the picture is complete.
    fn line(&mut self, p: &mut Pic) -> Option<()> {
        let n = 1usize << p.h.cols;
        while self.at[0] < 1 << p.h.rows {
            let t = self.at[0];
            if border(t, p.h.rows, p.rows) < border(t + 1, p.h.rows, p.rows) {
                self.bools.clear();
                for (at, end) in &self.tiles[t * n..][..n] { self.bools.push(Bool::new(&p.d, *at, *end)?); }
                self.at = [t, 0, border(t, p.h.rows, p.rows) / 8, 0];
                return Some(());
            }
            self.at[0] += 1;
        }
        self.over = true;
        Some(())
    }
    /// Decode the next 64x64 samples.
    fn square(&mut self) -> Option<()> {
        let mut p = self.pic.take()?;
        let r = self.next(&mut p);
        self.pic = Some(p);
        r
    }
    fn next(&mut self, p: &mut Pic) -> Option<()> {
        let [row, t, r, mut c] = self.at;
        let (from, end) = (border(t, p.h.cols, p.cols), border(t + 1, p.h.cols, p.cols).min(p.cols));
        if t == 0 && c == 0 { let n = p.line / 8; p.masks[(r & 1) * n..][..n].fill(Default::default()); }
        if c < from / 8 || c == 0 && from == 0 || self.at[3] * 8 == from { c = from / 8; p.left = Default::default(); p.cut_left = [0; 8]; }
        if c * 8 < end {
            (p.from, p.end, p.b) = (from, end, self.bools[t]);
            p.part(r * 8, c * 8, 12)?;
            self.bools[t] = p.b;
            c += 1;
        }
        self.at[3] = c;
        if c * 8 < end { return Some(()); }
        self.at[3] = end / 8;
        self.at[1] += 1;
        if self.at[1] < 1 << p.h.cols { return Some(()); }
        // the line is complete: the edges of the one above can be made smooth now
        let all = p.rows.div_ceil(8);
        if p.h.level > 0 {
            if r > 0 { smooth(p, r - 1); }
            if r + 1 == all { smooth(p, r); }
        }
        self.at = [row, 0, r + 1, 0];
        if (r + 1) * 8 >= border(row + 1, p.h.rows, p.rows) { self.at[0] += 1; self.line(p)?; }
        Some(())
    }
    /// The data makes no sense: what is missing stays as it was in the picture before.
    fn give_up(&mut self) {
        self.over = true;
        let p = match &mut self.pic { Some(p) => p, None => return };
        let from = self.at[2] * 64;
        let old = self.slots[p.h.refs[0]].clone().filter(|f| (f.w, f.h) == (p.cur.w, p.cur.h) && !p.h.key && f.px.len() == p.cur.px.len());
        for k in 0..3 {
            let (o, st) = p.cur.plane(k);
            let end = o + st * (p.cur.h >> (k > 0) as usize);
            let a = (o + st * (from >> (k > 0) as usize)).min(end);
            match &old { Some(f) => p.cur.px[a..end].copy_from_slice(&f.px[a..end]), None => p.cur.px[a..end].fill(128) }
        }
    }
}
fn smooth(p: &mut Pic, r: usize) {
    let limits = edges::limits(p.h.sharp);
    let n = p.line / 8;
    for c in 0..n { p.masks[(r & 1) * n + c].smooth(&mut p.cur, r * 8, c * 8, p.rows - r * 8, p.cols - c * 8, &limits); }
}
