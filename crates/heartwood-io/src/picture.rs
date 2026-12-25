//! A picture of bodies, for a page or a notebook.
//!
//! It is drawn from triangles with a buffer of depths, without a graphics card, and saved
//! as PNG. The background is transparent.

use crate::{MeshError, check_edge, mesh_all};
use heartwood::Placed;
use heartwood::math::{Aabb, Vec3, vec::vec3};
use heartwood::mesh::{MeshOptions, edge_line};

/// What the picture looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// In pixels.
    pub width: u32,
    pub height: u32,
    /// The direction from the bodies to the eye. It may have any length.
    pub from: Vec3,
    /// What points up in the picture.
    pub up: Vec3,
}

impl Default for View {
    fn default() -> View {
        View { width: 640, height: 480, from: vec3(1.0, -1.6, 1.1), up: Vec3::Z }
    }
}

/// The most pixels along a side.
pub const LARGEST: u32 = 4096;

/// Every pixel is drawn as this many in each direction, so that edges are smooth.
const FINE: usize = 2;

/// Bodies after the first one get another colour, so that they can be told apart.
const COLOURS: [[f32; 3]; 6] = [
    [0.55, 0.67, 0.80],
    [0.87, 0.68, 0.42],
    [0.56, 0.75, 0.56],
    [0.82, 0.56, 0.54],
    [0.68, 0.61, 0.80],
    [0.72, 0.72, 0.68],
];
const INK: [f32; 3] = [0.12, 0.17, 0.23];

/// The bodies as an orthographic picture in the format PNG. `None` for a view that has no
/// direction, or no pixels, or too many.
pub fn picture(bodies: &[Placed], view: &View) -> Result<Option<Vec<u8>>, MeshError> {
    let sizes = [view.width, view.height];
    let (Some(eye), Some(right)) = (view.from.try_unit(), view.up.cross(view.from).try_unit())
    else {
        return Ok(None);
    };
    if sizes.iter().any(|s| !(1..=LARGEST).contains(s)) || !(eye.is_finite() && right.is_finite()) {
        return Ok(None);
    }
    let around = bodies.iter().fold(Aabb::EMPTY, |b, x| b.union(x.around()));
    let axes = [right, eye.cross(right), eye];
    let mut canvas = Canvas::new(view.width as usize * FINE, view.height as usize * FINE);
    if !around.is_empty() {
        draw(&mut canvas, bodies, &around, axes)?;
    }
    Ok(Some(png(view.width, view.height, &canvas.shrink())))
}

fn draw(
    canvas: &mut Canvas,
    bodies: &[Placed],
    around: &Aabb,
    [right, up, eye]: [Vec3; 3],
) -> Result<(), MeshError> {
    // No pixel is as large as this in a picture of the usual size.
    let chord = (around.diagonal() / 2000.0).max(1e-6);
    let opt = MeshOptions { chord, angle: 0.3 };
    let meshes = mesh_all(bodies, &opt)?;
    let place = |p: Vec3| [p.dot(right), p.dot(up), p.dot(eye)];
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in meshes.iter().flat_map(|m| &m.positions) {
        let q = place(vec3(p[0], p[1], p[2]));
        for i in 0..2 {
            (low[i], high[i]) = (low[i].min(q[i]), high[i].max(q[i]));
        }
    }
    let (w, h) = (canvas.width as f64, canvas.height as f64);
    let size = [high[0] - low[0], high[1] - low[1]];
    let scale = 0.92 * (w / size[0].max(1e-9)).min(h / size[1].max(1e-9));
    let depth = place(around.center())[2];
    let middle = [0.5 * (low[0] + high[0]), 0.5 * (low[1] + high[1])];
    let pixel = |p: Vec3| {
        let q = place(p);
        let x = 0.5 * w + (q[0] - middle[0]) * scale;
        let y = 0.5 * h - (q[1] - middle[1]) * scale;
        [x as f32, y as f32, ((q[2] - depth) * scale) as f32]
    };
    // From the upper left, a little in front of the bodies.
    let light = (eye * 0.8 + up * 0.55 - right * 0.35).unit();
    for (i, m) in meshes.iter().enumerate() {
        let colour = COLOURS[i % COLOURS.len()];
        for (t, n) in m.triangles.iter().zip(&m.triangle_normals) {
            let corners = t.map(|k| {
                let p = m.positions[k as usize];
                pixel(vec3(p[0], p[1], p[2]))
            });
            let bright = n.map(|k| {
                let n = m.normals[k as usize];
                let lit = vec3(n[0] as f64, n[1] as f64, n[2] as f64).dot(light);
                (0.42 + 0.62 * lit.max(0.0)) as f32
            });
            canvas.triangle(corners, bright, colour);
        }
    }
    for b in bodies {
        for (_, e) in b.edges() {
            check_edge(&e.geom, &opt)?;
            let line = edge_line(&e.geom, &opt);
            line.windows(2).for_each(|s| canvas.line(pixel(s[0]), pixel(s[1])));
        }
    }
    Ok(())
}

struct Canvas {
    width: usize,
    height: usize,
    /// Colour, and how near the pixel is to the eye. Nothing is infinitely far.
    pixels: Vec<([f32; 3], f32)>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Canvas {
        Canvas { width, height, pixels: vec![([0.0; 3], f32::NEG_INFINITY); width * height] }
    }

    fn triangle(&mut self, p: [[f32; 3]; 3], bright: [f32; 3], colour: [f32; 3]) {
        let [a, b, c] = p;
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        // The back of a closed body is always behind its front. In a picture y goes down,
        // so the front runs clockwise.
        if !(area < 0.0) {
            return;
        }
        let span = |i: usize, most: usize| {
            let (lo, hi) = (a[i].min(b[i]).min(c[i]), a[i].max(b[i]).max(c[i]));
            (lo.floor().max(0.0) as usize, (hi.ceil().max(0.0) as usize).min(most))
        };
        let ((x0, x1), (y0, y1)) = (span(0, self.width), span(1, self.height));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let side = |p: [f32; 3], q: [f32; 3]| {
                    ((q[0] - p[0]) * (py - p[1]) - (q[1] - p[1]) * (px - p[0])) / area
                };
                let k = [side(b, c), side(c, a), side(a, b)];
                if k.iter().any(|k| *k < 0.0) {
                    continue;
                }
                let mix = |v: [f32; 3]| k[0] * v[0] + k[1] * v[1] + k[2] * v[2];
                let z = mix([a[2], b[2], c[2]]);
                let old = &mut self.pixels[y * self.width + x];
                if z > old.1 {
                    let lit = mix(bright);
                    *old = (colour.map(|c| (c * lit).min(1.0)), z);
                }
            }
        }
    }

    /// A dark line where nothing lies in front of it.
    fn line(&mut self, a: [f32; 3], b: [f32; 3]) {
        let long = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
        let steps = (long.ceil() as usize).clamp(1, 4 * (self.width + self.height));
        for i in 0..=steps {
            let k = i as f32 / steps as f32;
            let [x, y, z] = [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * k);
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let (x, y) = ((x - 0.5 + dx).floor(), (y - 0.5 + dy).floor());
                if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
                    continue;
                }
                let old = &mut self.pixels[y as usize * self.width + x as usize];
                // A slanted face beside the edge comes up to a few pixels nearer.
                if z + 4.0 >= old.1 {
                    *old = (INK, old.1.max(z));
                }
            }
        }
    }

    /// Red, green, blue and opacity for each pixel of the finished picture.
    fn shrink(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 * self.pixels.len() / (FINE * FINE));
        for y in (0..self.height).step_by(FINE) {
            for x in (0..self.width).step_by(FINE) {
                let (mut sum, mut seen) = ([0.0f32; 3], 0.0f32);
                for (dx, dy) in (0..FINE * FINE).map(|i| (i % FINE, i / FINE)) {
                    let (colour, z) = self.pixels[(y + dy) * self.width + x + dx];
                    if z > f32::NEG_INFINITY {
                        seen += 1.0;
                        (0..3).for_each(|i| sum[i] += colour[i]);
                    }
                }
                let byte = |x: f32| (255.0 * x + 0.5) as u8;
                out.extend(sum.map(|s| byte(s / seen.max(1.0))));
                out.push(byte(seen / (FINE * FINE) as f32));
            }
        }
        out
    }
}

// ----------------------------------------------------------------------- PNG

fn png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(name);
        out.extend(data);
        let sum = crc(&out[from..]);
        out.extend(sum.to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    // Eight bits for each of red, green, blue and opacity.
    head.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &head);
    let row = 4 * width as usize;
    let mut lines = Vec::with_capacity(pixels.len() + height as usize);
    for (y, line) in pixels.chunks_exact(row).enumerate() {
        // Each row as its difference from the one above it, which is nearly always 0.
        lines.push(2);
        let above = if y == 0 { None } else { Some(&pixels[(y - 1) * row..y * row]) };
        lines.extend(
            line.iter().enumerate().map(|(i, b)| b.wrapping_sub(above.map_or(0, |a| a[i]))),
        );
    }
    chunk(b"IDAT", &zlib(&lines));
    chunk(b"IEND", &[]);
    out
}

fn crc(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, entry) in table.iter_mut().enumerate() {
        *entry =
            (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 });
    }
    !data.iter().fold(!0, |c, b| table[((c ^ *b as u32) & 255) as usize] ^ (c >> 8))
}

/// Bits, the lowest ones first.
struct Bits {
    out: Vec<u8>,
    held: u32,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, bits: u32) {
        self.held |= value << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.out.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }
    /// A letter or length in the fixed code of RFC 1951, section 3.2.6.
    fn letter(&mut self, n: u32) {
        let (code, bits) = match n {
            0..=143 => (0x30 + n, 8),
            144..=255 => (0x190 + n - 144, 9),
            256..=279 => (n - 256, 7),
            _ => (0xC0 + n - 280, 8),
        };
        // Codes go in with their highest bit first.
        self.put(code.reverse_bits() >> (32 - bits), bits);
    }
}

/// The base and the extra bits of the codes for lengths and distances grow in the same
/// way: `group` codes share a number of extra bits.
fn code_of(value: u32, first: u32, group: u32) -> (u32, u32, u32) {
    let (mut base, mut code, mut extra) = (first, 0, 0u32);
    loop {
        let width = 1 << extra;
        if value < base + width {
            return (code, value - base, extra);
        }
        base += width;
        code += 1;
        if code >= 2 * group && code.is_multiple_of(group) {
            extra += 1;
        }
    }
}

/// Packs bytes as RFC 1950 and 1951 say, with repeats found through a table of the last
/// place of every three bytes.
fn zlib(data: &[u8]) -> Vec<u8> {
    const LONGEST: usize = 258;
    let mut bits = Bits { out: vec![0x78, 0x01], held: 0, count: 0 };
    bits.put(0b011, 3);
    let mut last = vec![usize::MAX; 1 << 15];
    let mut i = 0;
    while i < data.len() {
        let mut long = 0;
        let mut far = 0;
        if i + 3 <= data.len() {
            let key = data[i] as u32 | (data[i + 1] as u32) << 8 | (data[i + 2] as u32) << 16;
            let slot = (key.wrapping_mul(0x9E37_79B1) >> 17) as usize;
            let from = std::mem::replace(&mut last[slot], i);
            if from != usize::MAX && i - from <= 32768 {
                far = i - from;
                let most = LONGEST.min(data.len() - i);
                long = (0..most).take_while(|k| data[from + k] == data[i + k]).count();
            }
        }
        if long < 3 {
            bits.letter(data[i] as u32);
            i += 1;
            continue;
        }
        if long == LONGEST {
            bits.letter(285);
        } else {
            let (code, rest, extra) = code_of(long as u32, 3, 4);
            bits.letter(257 + code);
            bits.put(rest, extra);
        }
        let (code, rest, extra) = code_of(far as u32, 1, 2);
        bits.put(code.reverse_bits() >> 27, 5);
        bits.put(rest, extra);
        i += long;
    }
    bits.letter(256);
    bits.put(0, 7);
    let mut out = bits.out;
    let (mut a, mut b) = (1u32, 0u32);
    for x in data {
        a = (a + *x as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::Frame;
    use heartwood::primitives::{block, sphere};

    /// Unpacks what `zlib` makes, straight from the text of RFC 1951.
    fn unpack(data: &[u8]) -> Vec<u8> {
        let (mut at, mut out) = (16, Vec::new());
        let bit = |at: &mut usize| {
            let b = data[*at / 8] >> (*at % 8) & 1;
            *at += 1;
            b as u32
        };
        let number = |at: &mut usize, n: u32| (0..n).map(|i| bit(at) << i).sum::<u32>();
        assert_eq!((number(&mut at, 1), number(&mut at, 2)), (1, 1));
        loop {
            let mut code = (0..7).fold(0, |c, _| c << 1 | bit(&mut at));
            let letter = if code < 24 {
                256 + code
            } else {
                code = code << 1 | bit(&mut at);
                match code {
                    0x30..=0xBF => code - 0x30,
                    0xC0..=0xC7 => code - 0xC0 + 280,
                    _ => (code << 1 | bit(&mut at)) - 0x190 + 144,
                }
            };
            match letter {
                0..=255 => out.push(letter as u8),
                256 => return out,
                _ => {
                    let lengths = [
                        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59,
                        67, 83, 99, 115, 131, 163, 195, 227, 258,
                    ];
                    let k = letter - 257;
                    let extra = if k < 8 || k == 28 { 0 } else { (k - 4) / 4 };
                    let long = lengths[k as usize] + number(&mut at, extra);
                    let code = (0..5).fold(0, |c, _| c << 1 | bit(&mut at));
                    let extra = if code < 4 { 0 } else { (code - 2) / 2 };
                    let base = if code < 4 { code + 1 } else { ((2 + code % 2) << extra) + 1 };
                    let far = (base + number(&mut at, extra)) as usize;
                    for _ in 0..long {
                        out.push(out[out.len() - far]);
                    }
                }
            }
        }
    }

    #[test]
    fn what_is_packed_comes_back() {
        let mut rng = heartwood::audit::Rng::new(4);
        for n in [0usize, 1, 2, 3, 4, 300, 5000, 100_000] {
            for letters in [1, 2, 7, 256] {
                // Runs of random length with letters from a small or a large set.
                let mut data = Vec::new();
                while data.len() < n {
                    let (x, long) = (rng.next_u64() % letters, 1 + rng.next_u64() % 700);
                    let long = if letters == 256 { 1 } else { long as usize };
                    data.extend(std::iter::repeat_n(x as u8, long.min(n - data.len())));
                }
                assert!(unpack(&zlib(&data)) == data, "{n} {letters}");
            }
        }
        assert_eq!(crc(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn a_picture_shows_the_body_in_the_middle() {
        let f = Frame::WORLD;
        let bodies = [
            Placed::from(block(&f, vec3(10.0, 10.0, 10.0))),
            Placed::from(sphere(&f.at(vec3(5.0, 5.0, 14.0)), 4.0)),
        ];
        let view = View { width: 100, height: 80, ..View::default() };
        let data = picture(&bodies, &view).unwrap().unwrap();
        assert!(data.starts_with(b"\x89PNG"));
        let size = u32::from_be_bytes(data[33..37].try_into().unwrap()) as usize;
        let lines = unpack(&data[41..41 + size]);
        assert_eq!(lines.len(), 80 * 401);
        let mut rows: Vec<Vec<u8>> = vec![vec![0; 400]];
        for line in lines.chunks(401) {
            let above = rows.last().unwrap();
            rows.push((0..400).map(|i| line[i + 1].wrapping_add(above[i])).collect());
        }
        let opaque = |x: usize, y: usize| rows[y + 1][4 * x + 3];
        assert_eq!((opaque(50, 40), opaque(0, 0), opaque(99, 79)), (255, 0, 0));
        // The block is blue and the ball above it is not.
        let blue = |x: usize, y: usize| rows[y + 1][4 * x + 2] > rows[y + 1][4 * x];
        assert!(blue(50, 60) && !blue(50, 15));
        // The same call gives the same picture.
        assert_eq!(picture(&bodies, &view).unwrap().unwrap(), data);
    }

    #[test]
    fn views_without_a_picture_are_refused() {
        let cube = [Placed::from(block(&Frame::WORLD, vec3(1.0, 1.0, 1.0)))];
        let usual = View::default();
        for view in [
            View { width: 0, ..usual },
            View { height: LARGEST + 1, ..usual },
            View { from: Vec3::ZERO, ..usual },
            View { from: Vec3::Z, ..usual },
            View { from: vec3(f64::NAN, 0.0, 1.0), ..usual },
        ] {
            assert_eq!(picture(&cube, &view).unwrap(), None);
        }
        assert!(picture(&[], &usual).unwrap().is_some());
    }
}
