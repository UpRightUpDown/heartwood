//! Drawings as files: SVG for pages and browsers, DXF for other CAD programs.

use super::{Drawing, Kind, Shape};
use crate::math::Vec2;
use std::f64::consts::{PI, TAU};
use std::fmt::Write;

/// The groups of lines in both kinds of file, those drawn last on top.
const LAYERS: [(&str, bool, Kind); 6] = [
    ("hidden-smooth", false, Kind::Smooth),
    ("hidden-outline", false, Kind::Outline),
    ("hidden-sharp", false, Kind::Sharp),
    ("visible-smooth", true, Kind::Smooth),
    ("visible-outline", true, Kind::Outline),
    ("visible-sharp", true, Kind::Sharp),
];

/// A number with nine digits behind the point at most, and no more than it needs.
fn number(x: f64) -> String {
    let s = format!("{x:.9}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// The drawing as an SVG file in millimetres. Visible lines are drawn through and hidden
/// ones are dashed. Smooth edges are thin. Each kind is a group with a class of its own,
/// so a style sheet can change or leave out any of them.
pub fn svg(d: &Drawing) -> String {
    let (lo, hi) = d.bounds().unwrap_or_default();
    let size = (hi - lo).norm().max(1e-6);
    let margin = 0.03 * size;
    let (w, h) = (hi.x - lo.x + 2.0 * margin, hi.y - lo.y + 2.0 * margin);
    let thick = 0.003 * size;
    // The second axis of a page runs down.
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0}mm\" height=\"{1}mm\" viewBox=\"{2} {3} {0} {1}\">\n",
        number(w),
        number(h),
        number(lo.x - margin),
        number(-hi.y - margin),
    );
    out.push_str(
        "<g fill=\"none\" stroke=\"#000\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n",
    );
    for (name, visible, kind) in LAYERS {
        let mut path = String::new();
        for l in d.lines.iter().filter(|l| l.visible == visible && l.kind == kind) {
            commands(&l.shape, 1e-4 * size, &mut path);
        }
        if path.is_empty() {
            continue;
        }
        let wide = match (visible, kind) {
            (true, Kind::Smooth) => 0.35,
            (true, _) => 1.0,
            (false, Kind::Smooth) => 0.25,
            (false, _) => 0.5,
        };
        let _ = write!(out, "<path class=\"{name}\" stroke-width=\"{}\"", number(wide * thick));
        if !visible {
            let _ = write!(
                out,
                " stroke-dasharray=\"{} {}\"",
                number(4.0 * thick),
                number(2.5 * thick)
            );
        }
        let _ = writeln!(out, " d=\"{}\"/>", path.trim_end());
    }
    out.push_str("</g>\n</svg>\n");
    out
}

fn commands(s: &Shape, tol: f64, out: &mut String) {
    let at = |p: Vec2| format!("{} {}", number(p.x), number(-p.y));
    let _ = write!(out, "M{} ", at(s.at(0.0)));
    let mut arc = |a: f64, b: f64, tilt: f64, a0: f64, a1: f64| {
        // An arc of a page is given by its end, and a whole circle has none. A third of a
        // turn at a time leaves no doubt.
        let n = ((a1 - a0).abs() / (0.7 * PI)).ceil().max(1.0) as usize;
        let sweep = (a1 < a0) as u8;
        for i in 1..=n {
            let _ = write!(
                out,
                "A{} {} {} 0 {sweep} {} ",
                number(a),
                number(b),
                number(-tilt * 180.0 / PI),
                at(s.at(i as f64 / n as f64))
            );
        }
    };
    match s {
        Shape::Segment { b, .. } => {
            let _ = write!(out, "L{} ", at(*b));
        }
        Shape::Arc { radius, a0, a1, .. } => arc(*radius, *radius, 0.0, *a0, *a1),
        Shape::Ellipse { major, ratio, a0, a1, .. } => {
            let a = major.norm();
            arc(a, a * ratio, crate::math::atan2(major.y, major.x), *a0, *a1)
        }
        Shape::Spline(c) if c.degree() == 3 && !c.is_rational() => {
            for s in c.spans() {
                let p: Vec<String> =
                    s.points[1..4].iter().map(|h| at(Vec2::new(h[0], h[1]))).collect();
                let _ = write!(out, "C{} ", p.join(" "));
            }
        }
        _ => {
            let mut first = true;
            s.outline(tol, &mut |p| {
                if !std::mem::take(&mut first) {
                    let _ = write!(out, "L{} ", at(p));
                }
            });
        }
    }
}

/// The drawing as a DXF file, in the version that nearly every CAD program reads. Lines,
/// arcs and circles are exact. This version has no ellipses and splines, so those are
/// chains of straight lines within `tolerance`. Each kind of line has a layer of its own.
pub fn dxf(d: &Drawing, tolerance: f64) -> String {
    let mut out = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n",
    );
    out.push_str("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n2\n");
    out.push_str("0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\n\n72\n65\n73\n0\n40\n0\n");
    out.push_str(
        "0\nLTYPE\n2\nHIDDEN\n70\n0\n3\n_ _ _\n72\n65\n73\n2\n40\n3.75\n49\n2.5\n49\n-1.25\n",
    );
    let _ = write!(out, "0\nENDTAB\n0\nTABLE\n2\nLAYER\n70\n{}\n", LAYERS.len());
    for (name, visible, kind) in LAYERS {
        let color = if kind == Kind::Smooth { 8 } else { 7 };
        let dash = if visible { "CONTINUOUS" } else { "HIDDEN" };
        let _ =
            write!(out, "0\nLAYER\n2\n{}\n70\n0\n62\n{color}\n6\n{dash}\n", name.to_uppercase());
    }
    out.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    for (name, visible, kind) in LAYERS {
        let name = name.to_uppercase();
        for l in d.lines.iter().filter(|l| l.visible == visible && l.kind == kind) {
            entity(&l.shape, &name, tolerance, &mut out);
        }
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

fn entity(s: &Shape, layer: &str, tol: f64, out: &mut String) {
    let point =
        |c: usize, p: Vec2| format!("{}\n{}\n{}\n{}\n", 10 + c, number(p.x), 20 + c, number(p.y));
    match s {
        Shape::Segment { a, b } => {
            let _ = write!(out, "0\nLINE\n8\n{layer}\n{}{}", point(0, *a), point(1, *b));
        }
        Shape::Arc { center, radius, a0, a1 } => {
            let whole = (a1 - a0).abs() >= TAU - 1e-9;
            let kind = if whole { "CIRCLE" } else { "ARC" };
            let _ = write!(
                out,
                "0\n{kind}\n8\n{layer}\n{}40\n{}\n",
                point(0, *center),
                number(*radius)
            );
            if !whole {
                let deg = |x: f64| number(crate::math::wrap_angle(x, 0.0) * 180.0 / PI);
                let _ = write!(out, "50\n{}\n51\n{}\n", deg(a0.min(*a1)), deg(a0.max(*a1)));
            }
        }
        _ => {
            let _ = write!(out, "0\nPOLYLINE\n8\n{layer}\n66\n1\n10\n0\n20\n0\n30\n0\n");
            s.outline(tol, &mut |p| {
                let _ = write!(out, "0\nVERTEX\n8\n{layer}\n{}", point(0, p));
            });
            let _ = write!(out, "0\nSEQEND\n8\n{layer}\n");
        }
    }
}
