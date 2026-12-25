//! A section as a drawing, one unit for a millimetre.

use heartwood::math::{Frame, Vec3};
use heartwood::mesh::{MeshOptions, edge_line};
use heartwood::relate::Section;
use heartwood_io::{MeshError, check_edge};
use std::fmt::Write;

/// The directions to the right and up for somebody who looks against the normal. Up is
/// z where that is possible, and else y.
fn view(f: &Frame) -> (Vec3, Vec3) {
    let up = if f.z.z.abs() > 0.999 { Vec3::Y } else { Vec3::Z };
    let up = (up - f.z * up.dot(f.z)).unit();
    (up.cross(f.z), up)
}

/// Draws all sections in one picture. They have to be in the same plane.
pub fn svg(sections: &[Section], opt: &MeshOptions) -> Result<String, MeshError> {
    let Some((right, up)) = sections.first().map(|s| view(&s.frame)) else {
        return Ok(String::new());
    };
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let mut paths = String::new();
    for s in sections.iter().filter(|s| !s.is_empty()) {
        paths += "  <path d=\"";
        for l in &s.outlines {
            let mut start = 'M';
            for c in &l.curves {
                check_edge(&c.geom, opt)?;
                let mut line = edge_line(&c.geom, opt);
                if !c.fwd {
                    line.reverse();
                }
                // The next curve starts where this one ends.
                line.pop();
                for p in line {
                    // In a picture y goes down.
                    let at = [p.dot(right), -p.dot(up)];
                    for i in 0..2 {
                        (low[i], high[i]) = (low[i].min(at[i]), high[i].max(at[i]));
                    }
                    write!(paths, "{start}{:.4} {:.4}", at[0], at[1]).unwrap();
                    start = 'L';
                }
            }
            paths.push('Z');
        }
        paths += "\"/>\n";
    }
    let size = [0, 1].map(|i| (high[i] - low[i]).max(0.0));
    let edge = 0.02 * size[0].max(size[1]);
    let [w, h] = size.map(|s| s + 2.0 * edge);
    let at = if paths.is_empty() { [0.0; 2] } else { low.map(|x| x - edge) };
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.4}mm\" height=\"{h:.4}mm\" \
         viewBox=\"{:.4} {:.4} {w:.4} {h:.4}\">\n\
         <g fill=\"#c9d3df\" fill-rule=\"evenodd\" stroke=\"#1b2a3a\" stroke-width=\"{:.4}\">\n\
         {paths}</g>\n</svg>\n",
        at[0],
        at[1],
        0.1 * edge
    ))
}
