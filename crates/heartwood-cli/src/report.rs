//! What `info` tells about a body, as text and as JSON.

use heartwood::geom::{Curve, Surface};
use heartwood::math::Vec3;
use heartwood::relate::{Clash, Distance, Section};
use heartwood::{Body, Placed, mass, topo};
use heartwood_io::effect;
use std::fmt::Write;

/// How much there is of something.
#[derive(Clone, Copy, Default)]
pub struct Amount {
    pub volume: f64,
    pub area: f64,
}

impl Amount {
    /// Adds the same shape, `k` times as large.
    pub fn add(&mut self, other: Amount, k: f64) {
        self.volume += other.volume * k * k * k;
        self.area += other.area * k * k;
    }

    /// Lines, with the mass for a density in kilograms per cubic metre.
    pub fn text(&self, density: Option<f64>, out: &mut String) {
        line(out, "volume", format!("{} mm3", short(self.volume)));
        line(out, "area", format!("{} mm2", short(self.area)));
        if let Some(mass) = self.mass(density) {
            line(out, "mass", format!("{} kg", short(mass)));
        }
    }

    pub fn json(&self, density: Option<f64>) -> String {
        format!(
            "\"volume\":{},\"area\":{},\"mass\":{}",
            number(self.volume),
            number(self.area),
            self.mass(density).map_or("null".into(), number),
        )
    }

    fn mass(&self, density: Option<f64>) -> Option<f64> {
        density.map(|d| self.volume * d * 1e-9)
    }
}

pub struct Report {
    name: String,
    /// How often the solid is placed.
    places: usize,
    pub amount: Amount,
    density: Option<f64>,
    /// With the names for many and for one.
    counts: [(&'static str, &'static str, usize); 4],
    /// Number of faces of each kind.
    surfaces: Vec<(Kind, usize)>,
    bounds: Option<[Vec3; 2]>,
    mass: mass::Mass,
    tolerance: f64,
    fault: Option<String>,
}

/// A kind of surface in JSON, and in words for one and for many.
type Kind = [&'static str; 3];

fn kind(s: &Surface) -> Kind {
    match s {
        Surface::Plane(_) => ["plane", "plane", "planes"],
        Surface::Cylinder { .. } => ["cylinder", "cylinder", "cylinders"],
        Surface::Cone { .. } => ["cone", "cone", "cones"],
        Surface::Sphere { .. } => ["sphere", "sphere", "spheres"],
        Surface::Torus { .. } => ["torus", "torus", "tori"],
        Surface::Nurbs(_) => ["nurbs", "free-form surface", "free-form surfaces"],
    }
}

/// What is wrong with a body. Edges say themselves how far they are off their faces,
/// but here the user says how much of that is fine.
pub fn fault(body: &Body, tolerance: f64) -> Option<String> {
    let wide = body.edges().find(|(_, e)| e.geom.gap > tolerance);
    let wide = wide.map(|(id, e)| format!("edge {} is {:.1e} off its faces", id.0, e.geom.gap));
    topo::check(body, tolerance).err().map(|e| effect::fault(body, &e, tolerance)).or(wide)
}

/// Adds one to the number of things of a kind.
fn tally(list: &mut Vec<(Kind, usize)>, kind: Kind) {
    match list.iter_mut().find(|s| s.0 == kind) {
        Some(s) => s.1 += 1,
        None => list.push((kind, 1)),
    }
}

fn some(one: &str, many: &str, n: usize) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Such as "6 planes, 1 cylinder".
fn tallied(list: &[(Kind, usize)]) -> String {
    list.iter().map(|&([_, one, many], n)| some(one, many, n)).collect::<Vec<_>>().join(", ")
}

/// What a plane cuts out of a solid.
pub fn section(s: &Section, out: &mut String) {
    let mut curves = Vec::new();
    for (l, c) in s.outlines.iter().flat_map(|l| l.curves.iter().map(move |c| (l, c))) {
        let kind = match c.geom.curve {
            Curve::Line { .. } => ["", "line", "lines"],
            Curve::Circle { .. } if l.curves.len() == 1 => ["", "circle", "circles"],
            Curve::Circle { .. } => ["", "arc", "arcs"],
            Curve::Ellipse { .. } => ["", "ellipse", "ellipses"],
            Curve::Parabola { .. } => ["", "parabola", "parabolas"],
            Curve::Hyperbola { .. } => ["", "hyperbola", "hyperbolas"],
            Curve::Section(_) | Curve::Nurbs(_) => ["", "free-form curve", "free-form curves"],
        };
        tally(&mut curves, kind);
    }
    let holes = s.outlines.iter().filter(|l| l.hole).count();
    line(out, "area", format!("{} mm2", short(s.area())));
    let outer = some("outline", "outlines", s.outlines.len() - holes);
    line(out, "outlines", format!("{outer}, {}", some("hole", "holes", holes)));
    line(out, "curves", tallied(&curves));
}

/// How two solids lie to each other.
pub fn relation(d: &Distance) -> String {
    match d.clash {
        Clash::Overlap => "overlap".into(),
        Clash::Touch => format!("touch at {}", short3(d.p[0])),
        Clash::Apart => {
            let [a, b] = d.p.map(short3);
            format!("{} mm apart, from {a} to {b}", short(d.dist))
        }
    }
}

fn line(out: &mut String, name: &str, value: String) {
    writeln!(out, "    {name:<10}{value}").unwrap();
}

/// Says how exact a solid is, if that is less than usual.
pub fn within(tolerance: f64) -> String {
    if tolerance > CHECK { format!(" within {} mm", short(tolerance)) } else { String::new() }
}

/// The tolerance for the checker unless a file or a user asks for another.
pub const CHECK: f64 = 1e-6;

impl Report {
    pub fn new(
        name: &str,
        body: &Placed,
        places: usize,
        tolerance: f64,
        density: Option<f64>,
    ) -> Report {
        let mut surfaces: Vec<(Kind, usize)> = Vec::new();
        body.faces().for_each(|(_, f)| tally(&mut surfaces, kind(&f.surface)));
        let (b, mass) = (body.bbox(), body.mass());
        Report {
            name: name.to_owned(),
            places,
            amount: Amount { volume: mass.volume, area: mass.area },
            density,
            counts: [
                ("faces", "face", body.face_count()),
                ("edges", "edge", body.edge_count()),
                ("vertices", "vertex", body.vertex_count()),
                ("shells", "shell", body.shells().len()),
            ],
            surfaces,
            bounds: (!body.is_empty()).then_some([b.min, b.max]),
            mass,
            tolerance,
            fault: fault(body, tolerance),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.fault.is_none()
    }

    pub fn text(&self, out: &mut String) {
        if self.places > 1 {
            line(out, "places", format!("{}, and this is the first", self.places));
        }
        let counts = self.counts.map(|(many, one, n)| some(one, many, n));
        line(out, "counts", counts.join(", "));
        line(out, "surfaces", tallied(&self.surfaces));
        if let Some([min, max]) = self.bounds {
            line(out, "box", format!("{} to {}", short3(min), short3(max)));
            line(out, "size", format!("{} mm", short3(max - min)));
        }
        self.amount.text(self.density, out);
        let m = &self.mass;
        if m.volume != 0.0 {
            line(out, "centroid", short3(m.centroid));
            // Rounding leaves tiny numbers beside the diagonal.
            let noise = 1e-12 * m.inertia.iter().flatten().fold(0.0, |a: f64, x| a.max(x.abs()));
            for (i, row) in m.inertia.iter().enumerate() {
                let row = row.map(|x| if x.abs() < noise { 0.0 } else { x });
                let name = if i == 0 { "inertia" } else { "" };
                let unit = if i == 0 { " mm5, about the centroid" } else { "" };
                line(out, name, format!("{}{unit}", row.map(short).join(" ")));
            }
        }
        let valid = match &self.fault {
            None => format!("yes{}", within(self.tolerance)),
            Some(f) => format!("no: {f}"),
        };
        line(out, "valid", valid);
    }

    pub fn json(&self) -> String {
        let counts = self.counts.map(|(name, _, n)| format!("\"{name}\":{n}")).join(",");
        let surfaces = self.surfaces.iter().map(|(kind, n)| format!("\"{}\":{n}", kind[0]));
        let surfaces: Vec<_> = surfaces.collect();
        let bounds = self.bounds.map_or("null".into(), |[min, max]| {
            format!("{{\"min\":{},\"max\":{}}}", vector(min), vector(max))
        });
        let m = &self.mass;
        let inertia = m.inertia.map(|row| format!("[{}]", row.map(number).join(","))).join(",");
        format!(
            "{{\"name\":{},\"places\":{},{counts},\"surfaces\":{{{}}},\"box\":{bounds},{},\
             \"centroid\":{},\"inertia\":[{inertia}],\"valid\":{},\"tolerance\":{},\
             \"fault\":{}}}",
            quoted(&self.name),
            self.places,
            surfaces.join(","),
            self.amount.json(self.density),
            // A solid without a volume has no centre.
            if m.volume == 0.0 { "null".into() } else { vector(m.centroid) },
            self.fault.is_none(),
            number(self.tolerance),
            self.fault.as_ref().map_or("null".into(), |f| quoted(f)),
        )
    }
}

/// Such as "1 solid" or "2 solids".
pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Nine digits, which is more than a reader wants and less than the kernel knows.
pub fn short(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return format!("{}", x.abs());
    }
    let places = 8 - x.abs().log10().floor() as i32;
    if !(-6..=20).contains(&places) {
        return format!("{x:.8e}");
    }
    let text = format!("{x:.*}", places.max(0) as usize);
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').into() } else { text }
}

/// A place. Lengths far below the tolerance of the kernel are rounding.
fn short3(v: Vec3) -> String {
    [v.x, v.y, v.z].map(|x| short(if x.abs() < 1e-10 { 0.0 } else { x })).join(" ")
}

/// A number for JSON, which has no infinity.
fn number(x: f64) -> String {
    if x.is_finite() { format!("{x:?}") } else { "null".into() }
}

fn vector(v: Vec3) -> String {
    format!("[{}]", [v.x, v.y, v.z].map(number).join(","))
}

/// A string for JSON.
pub fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_but_right() {
        for (x, want) in [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-2.5, "-2.5"),
            (23830.35399670615, "23830.354"),
            (1.0 / 3.0, "0.333333333"),
            (99999999.99, "100000000"),
            (1234567891.0, "1234567891"),
            (1.5e-13, "1.50000000e-13"),
            (1.5e30, "1.50000000e30"),
        ] {
            assert_eq!(short(x), want);
        }
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(quoted("a\"b\\c\nü"), "\"a\\\"b\\\\c\\u000aü\"");
    }
}
