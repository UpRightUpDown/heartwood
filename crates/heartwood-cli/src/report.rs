//! What `info` tells about a body, as text and as JSON.

use heartwood::geom::Surface;
use heartwood::math::Vec3;
use heartwood::{Body, mass, topo};
use std::fmt::Write;

pub struct Report {
    name: String,
    /// With the names for many and for one.
    counts: [(&'static str, &'static str, usize); 4],
    /// Number of faces of each kind.
    surfaces: Vec<(&'static str, usize)>,
    bounds: Option<[Vec3; 2]>,
    mass: mass::Mass,
    fault: Option<String>,
}

pub fn kind(s: &Surface) -> &'static str {
    match s {
        Surface::Plane(_) => "plane",
        Surface::Cylinder { .. } => "cylinder",
        Surface::Cone { .. } => "cone",
        Surface::Sphere { .. } => "sphere",
        Surface::Torus { .. } => "torus",
        Surface::Nurbs(_) => "nurbs",
    }
}

/// What is wrong with a body. Edges say themselves how far they are off their faces,
/// but here the user says how much of that is fine.
pub fn fault(body: &Body, tolerance: f64) -> Option<String> {
    let wide = body.edges().find(|(_, e)| e.geom.gap > 4.0 * tolerance);
    let wide = wide.map(|(id, e)| format!("edge {} is {:.1e} off its faces", id.0, e.geom.gap));
    topo::check(body, tolerance).err().map(|e| e.to_string()).or(wide)
}

impl Report {
    pub fn new(name: &str, body: &Body, tolerance: f64) -> Report {
        let mut surfaces: Vec<(&str, usize)> = Vec::new();
        for (_, f) in body.faces() {
            let kind = kind(&f.surface);
            match surfaces.iter_mut().find(|s| s.0 == kind) {
                Some(s) => s.1 += 1,
                None => surfaces.push((kind, 1)),
            }
        }
        let b = body.bbox();
        Report {
            name: name.to_owned(),
            counts: [
                ("faces", "face", body.face_count()),
                ("edges", "edge", body.edge_count()),
                ("vertices", "vertex", body.vertex_count()),
                ("shells", "shell", body.shells().len()),
            ],
            surfaces,
            bounds: (!body.is_empty()).then_some([b.min, b.max]),
            mass: mass::mass(body),
            fault: fault(body, tolerance),
        }
    }

    pub fn text(&self, out: &mut String) {
        let mut line = |name: &str, value: String| {
            writeln!(out, "    {name:<10}{value}").unwrap();
        };
        let counts =
            self.counts.map(|(many, one, n)| format!("{n} {}", if n == 1 { one } else { many }));
        line("counts", counts.join(", "));
        let surfaces: Vec<_> = self.surfaces.iter().map(|s| count(s.1, s.0)).collect();
        line("surfaces", surfaces.join(", "));
        if let Some([min, max]) = self.bounds {
            line("box", format!("{} to {}", short3(min), short3(max)));
            line("size", format!("{} mm", short3(max - min)));
        }
        let m = &self.mass;
        line("volume", format!("{} mm3", short(m.volume)));
        line("area", format!("{} mm2", short(m.area)));
        if m.volume != 0.0 {
            line("centroid", short3(m.centroid));
            // Rounding leaves tiny numbers beside the diagonal.
            let noise = 1e-12 * m.inertia.iter().flatten().fold(0.0, |a: f64, x| a.max(x.abs()));
            for (i, row) in m.inertia.iter().enumerate() {
                let row = row.map(|x| if x.abs() < noise { 0.0 } else { x });
                let name = if i == 0 { "inertia" } else { "" };
                let unit = if i == 0 { " mm5, about the centroid" } else { "" };
                line(name, format!("{}{unit}", row.map(short).join(" ")));
            }
        }
        line("valid", self.fault.as_ref().map_or("yes".into(), |f| format!("no: {f}")));
    }

    pub fn json(&self) -> String {
        let counts = self.counts.map(|(name, _, n)| format!("\"{name}\":{n}")).join(",");
        let surfaces: Vec<_> = self.surfaces.iter().map(|(n, k)| format!("\"{n}\":{k}")).collect();
        let bounds = self.bounds.map_or("null".into(), |[min, max]| {
            format!("{{\"min\":{},\"max\":{}}}", vector(min), vector(max))
        });
        let m = &self.mass;
        let inertia = m.inertia.map(|row| format!("[{}]", row.map(number).join(","))).join(",");
        format!(
            "{{\"name\":{},{counts},\"surfaces\":{{{}}},\"box\":{bounds},\"volume\":{},\
             \"area\":{},\"centroid\":{},\"inertia\":[{inertia}],\"valid\":{},\"fault\":{}}}",
            quoted(&self.name),
            surfaces.join(","),
            number(m.volume),
            number(m.area),
            vector(m.centroid),
            self.fault.is_none(),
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

fn short3(v: Vec3) -> String {
    [v.x, v.y, v.z].map(short).join(" ")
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
