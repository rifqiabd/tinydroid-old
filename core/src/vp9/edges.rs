//! Blocks leave edges, and those are made smooth afterwards. What is to be done is noted while the
//! blocks are decoded, for every square of 64x64. It is done when the squares below are there: they
//! are guessed from samples as they were before.
use super::pixels::{smooth, Limit};
use crate::video::Frame;

/// One bit for every 8x8 samples, line after line. Of edges: by the size of the transform there, up to 4 << k
#[derive(Clone, Copy)]
pub struct Masks { up: [u64; 4], left: [u64; 4], /* in the middle of it too */ inner: u64, cup: [u16; 4], cleft: [u16; 4], cinner: u16, level: [u8; 64] }
impl Default for Masks { fn default() -> Masks { Masks { up: [0; 4], left: [0; 4], inner: 0, cup: [0; 4], cleft: [0; 4], cinner: 0, level: [0; 64] } } }

const COL: u64 = 0x0101_0101_0101_0101;
impl Masks {
    /// A block at line `r` and column `c`. `quiet`: nothing was coded, so it has no edges inside.
    pub fn block(&mut self, r: usize, c: usize, (w, h): (usize, usize), t: usize, ct: usize, level: u8, quiet: bool) {
        for y in r..r + h { self.level[y * 8 + c..][..w].fill(level); }
        let at = r * 8 + c;
        let line = (1u64 << w) - 1;
        let all = (0..h).fold(0u64, |a, y| a | line << (8 * y));
        self.up[t] |= line << at;
        self.left[t] |= (all & COL) << at;
        // two blocks side by side can share the colours: the first one counts
        let colours = r % 2 == 0 && c % 2 == 0;
        let at2 = r / 2 * 4 + c / 2;
        let line2 = (1u16 << w.div_ceil(2)) - 1;
        let all2 = (0..h.div_ceil(2)).fold(0u16, |a, y| a | line2 << (4 * y));
        if colours { self.cup[ct] |= line2 << at2; self.cleft[ct] |= (all2 & 0x1111) << at2; }
        if quiet { return; }
        self.up[t] |= (all & [!0, !0, 0x00ff_00ff_00ff_00ff, 0x0000_00ff_0000_00ff][t]) << at;
        self.left[t] |= (all & [!0, !0, COL * 0x55, COL * 0x11][t]) << at;
        if t == 0 { self.inner |= all << at; }
        if !colours { return; }
        self.cup[ct] |= (all2 & [!0, !0, 0x0f0f, 0x000f][ct]) << at2;
        self.cleft[ct] |= (all2 & [!0, !0, 0x5555, 0x1111][ct]) << at2;
        if ct == 0 { self.cinner |= all2 << at2; }
    }
    /// The edge of the picture is none, and nothing behind it counts.
    fn cut(&mut self, r: usize, c: usize, rows: usize, cols: usize) {
        self.up[2] |= self.up[3]; self.left[2] |= self.left[3]; self.cup[2] |= self.cup[3]; self.cleft[2] |= self.cleft[3];
        // between bigger squares small transforms get the middle filter
        fn lift<T: Copy + std::ops::BitAnd<Output = T> + std::ops::BitOr<Output = T> + std::ops::Not<Output = T>>(m: &mut [T; 4], at: T) { m[1] = m[1] | m[0] & at; m[0] = m[0] & !at; }
        lift(&mut self.left, COL * 0x11); lift(&mut self.up, 0x0000_00ff_0000_00ff); lift(&mut self.cleft, 0x1111); lift(&mut self.cup, 0x000f);
        let mut keep = |y: u64, uv: u16, inner: u16| { for m in self.up.iter_mut().chain(&mut self.left) { *m &= y; } for m in self.cup.iter_mut().chain(&mut self.cleft) { *m &= uv; } self.inner &= y; self.cinner &= inner; };
        if rows < 8 { let m = ((1u32 << (rows.div_ceil(2) * 4)) - 1) as u16; keep((1 << (rows * 8)) - 1, m, m); }
        if cols < 8 { let m = |n: usize| ((1u16 << n) - 1) * 0x1111; keep(((1 << cols) - 1) * COL, m(cols.div_ceil(2)), m(cols / 2)); }
        // where only four lines or columns of the colours are left, the longest filter has no room
        let small = |m: &mut [u16; 4], at: u16| { m[1] |= m[2] & at; m[2] &= !at; };
        if rows == 1 { small(&mut self.cup, !0); } else if rows == 5 { small(&mut self.cup, 0xff00); }
        if cols == 1 { small(&mut self.cleft, !0); } else if cols == 5 { small(&mut self.cleft, 0xcccc); }
        if c == 0 { for m in &mut self.left { *m &= !COL; } for m in &mut self.cleft { *m &= !0x1111; } }
        if r == 0 { for m in &mut self.up { *m &= !0xff; } for m in &mut self.cup { *m &= !0xf; } }
    }
    /// Smooth all edges of the square at line `r` and column `c` (in 8x8). `rows` and `cols`: how many there are from there on
    pub fn smooth(&mut self, f: &mut Frame, r: usize, c: usize, rows: usize, cols: usize, limits: &[Limit; 64]) {
        self.cut(r, c, rows, cols);
        for p in 0..3 {
            let k = (p > 0) as usize;
            let (o, st) = f.plane(p);
            let o = o + (r * st + c) * (8 >> k);
            let side = 8 >> k;
            let wide = |m: &[u16; 4]| std::array::from_fn::<u64, 3, _>(|i| m[i] as u64);
            let (left, up, inner) = if p == 0 { ([self.left[0], self.left[1], self.left[2]], [self.up[0], self.up[1], self.up[2]], self.inner) } else { (wide(&self.cleft), wide(&self.cup), self.cinner as u64) };
            for across in [true, false] {
                let m = if across { &left } else { &up };
                let (s, n) = if across { (1, st) } else { (st, 1) };
                for y in 0..side {
                    // where the picture ends in the middle of a block there is no line inside of it
                    let inside = if !across && p > 0 && y * 2 + 1 == rows { 0 } else { inner >> (y * side) };
                    let (a, b, c) = (m[0] >> (y * side), m[1] >> (y * side), m[2] >> (y * side));
                    let any = (a | b | c | inside) & ((1 << side) - 1);
                    if any == 0 { continue; }
                    for x in 0..side {
                        if any >> x & 1 == 0 { continue; }
                        let l = limits[self.level[(y << k) * 8 + (x << k)] as usize & 63];
                        let o = o + y * 8 * st + x * 8;
                        let size = if c >> x & 1 != 0 { 16 } else if b >> x & 1 != 0 { 8 } else if a >> x & 1 != 0 { 4 } else { 0 };
                        if size > 0 { smooth(&mut f.px, o, s, n, size, l); }
                        if inside >> x & 1 != 0 { smooth(&mut f.px, o + 4 * s, s, n, 4, l); }
                    }
                }
            }
        }
    }
}
/// How smooth a level makes an edge. `sharp`: the picture is to stay sharp, 0 to 7.
pub fn limits(sharp: i32) -> [Limit; 64] {
    std::array::from_fn(|l| {
        let l = l as i32;
        let mut side = l >> ((sharp > 0) as i32 + (sharp > 4) as i32);
        if sharp > 0 { side = side.min(9 - sharp); }
        let side = side.max(1);
        Limit { both: (2 * (l + 2) + side) as u8, side: side as u8, sharp: (l >> 4) as u8 }
    })
}
