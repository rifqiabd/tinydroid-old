//! vp9 in.ivf [out.yuv]: decode a VP9 stream and time it. tests/vp9.sh compares the result with that of libvpx.
//! vp9 in.ivf --player: again as a player does it, with a queue of pictures that are not looked at
//! yet and some that are dropped; what it looks at has to be the same.
//! vp9 in.ivf --hurt: with packets missing, cut short or damaged. There is a picture for every promise, and nothing panics.
use std::collections::VecDeque;
use std::hash::Hasher;
use std::io::Write;
use std::rc::Rc;
use tinydroid_core::video::*;

fn hash(f: &Shot) -> u64 { f.look(); let mut h = std::collections::hash_map::DefaultHasher::new(); rows(f, |r| h.write(r)); h.finish() }
/// The part to show, plane by plane
fn rows(f: &Shot, mut to: impl FnMut(&[u8])) { let [_, _, w, h] = f.crop; for p in 0..3 { let k = (p > 0) as usize; let (o, st) = f.plane(p); for y in 0..h + k >> k { to(&f.px[o + y * st..][..w + k >> k]); } } }
fn packets(d: &[u8]) -> Vec<Vec<u8>> {
    let mut v = vec![];
    let mut i = 32;
    while i + 12 <= d.len() { let n = u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize; i += 12; v.push(d[i..(i + n).min(d.len())].to_vec()); i += n; }
    v
}
fn player(all: &[Vec<u8>]) {
    let mut v = Decoder::vp9();
    let mut want = vec![];
    for p in all { v.push(p, 0); while let Some(f) = v.frame() { want.push(hash(&f)); } }
    drop(v);
    let (mut bad, mut seen, mut most) = (0, 0, 0);
    for (hold, skip, close) in [(1, 0, 0), (8, 0, 0), (8, 3, 0), (3, 7, 20), (12, 5, 9)] {
        let mut v = Some(Decoder::vp9());
        let mut q: VecDeque<(usize, Rc<Shot>)> = VecDeque::new();
        let mut n = 0;
        let mut turn = |q: &mut VecDeque<(usize, Rc<Shot>)>| { let (k, f) = q.pop_front().unwrap(); if skip == 0 || k % skip != 0 { seen += 1; if hash(&f) != want[k] { bad += 1; } } most = most.max(alive().0); };
        for (i, p) in all.iter().enumerate() {
            let w = v.as_mut().unwrap();
            w.push(p, i as i64);
            while !w.work(200) {}
            while let Some(f) = w.frame() { q.push_back((n, f)); n += 1; }
            while q.len() > hold { turn(&mut q); }
            // the decoder goes before its pictures do
            if close != 0 && i == close { break; }
        }
        v = None;
        while !q.is_empty() { turn(&mut q); }
        if close == 0 && n != want.len() { println!("{n} pictures of {}", want.len()); bad += 1; }
        if alive().0 != 0 { println!("{} pictures left over", alive().0); bad += 1; }
        let _ = v;
    }
    println!("{} pictures, {seen} looked at, {bad} wrong, at most {most} at a time", want.len());
    if bad != 0 { std::process::exit(1); }
}
fn hurt(all: &[Vec<u8>]) {
    let mut x = 12345u32;
    let mut any = |n: usize| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as usize % n.max(1) };
    let (mut runs, mut seen, mut bad) = (0, 0, 0);
    while runs < 60 {
        let mut v = Decoder::vp9();
        for p in all {
            let mut p = p.clone();
            match any(12) { 0 => continue, 1 => p.truncate(any(p.len())), 2 => for _ in 0..1 + any(4) { let (i, b) = (any(p.len()), any(8)); p[i] ^= 1 << b; }, 3 => { let i = any(p.len().min(24)); p[i] = any(256) as u8; } _ => {} }
            v.push(&p, 0);
            while !v.work(300) {}
            while let Some(f) = v.frame() { f.look(); if f.px.is_empty() { println!("a picture without samples"); std::process::exit(1); } seen += 1; }
        }
        bad += v.bad();
        runs += 1;
    }
    println!("{runs} times, {seen} pictures, {bad} units that made no sense");
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let all = packets(&std::fs::read(&a[1]).unwrap());
    match a.get(2).map(|s| &s[..]) { Some("--player") => return player(&all), Some("--hurt") => return hurt(&all), _ => {} }
    let mut out = a.get(2).map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    let t = std::time::Instant::now();
    let mut v = Decoder::vp9();
    let mut n = 0;
    for p in &all { v.push(p, 0); while let Some(f) = v.frame() { f.look(); n += 1; if let Some(o) = &mut out { rows(&f, |r| o.write_all(r).unwrap()); } } }
    let s = t.elapsed().as_secs_f64();
    println!("{n} pictures, {} bad units, {:.1} ms each", v.bad(), s * 1000.0 / n.max(1) as f64);
    if v.bad() > 0 || n == 0 { std::process::exit(1); }
}
