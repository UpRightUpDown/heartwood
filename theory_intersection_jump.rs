//! Does a section curve stay on its branch? A plane cuts the top of a ring in a
//! long thin crescent. Its two sides run beside each other, much closer than
//! the cubic between two nodes is to the curve. Counts how often neighbouring
//! points of the curve lie on different sides.
use heartwood::geom::Surface;
use heartwood::intersect::{SurfacePair, intersect_surfaces};
use heartwood::math::vec::vec3;
use heartwood::math::{Aabb, Frame};

fn main() {
    println!("{:>8} {:>6} {:>8} {:>9} | curves nodes  jumps  longest jump  off", "major", "minor", "depth", "width");
    for (major, minor) in [(10.0, 1.0), (100.0, 5.0), (1000.0, 10.0), (1000.0, 1.0), (1e4, 10.0), (1e5, 100.0)] {
        for depth in [1e-6, 1e-5, 1e-4, 1e-3, 1e-2] {
            let o = vec3(0.0, 0.0, 0.0);
            let ring = Surface::Torus { f: Frame::from_z(o, vec3(0.0, 0.0, 1.0)), major, minor };
            // The plane passes the top circle at the height `minor` at y = 0,
            // and at x = major it is `depth` below it.
            let tilt = depth / major;
            let plane = Surface::plane(vec3(0.0, 0.0, minor), vec3(tilt, 0.0, 1.0).unit());
            let h = 1.2 * (major + minor);
            let region = Aabb { min: vec3(-h, -h, -h), max: vec3(h, h, h) };
            let width = 2.0 * (2.0f64 * minor * depth).sqrt();
            let head = format!("{major:>8} {minor:>6} {depth:>8.0e} {width:>9.1e} |");
            let SurfacePair::Meets { curves, .. } = intersect_surfaces(&ring, &plane, &region, 1e-7) else {
                println!("{head} no answer");
                continue;
            };
            let (mut nodes, mut jumps, mut longest, mut off) = (0, 0, 0.0f64, 0.0f64);
            for c in &curves {
                if let heartwood::geom::Curve::Section(s) = &c.curve {
                    nodes += s.nodes.len();
                }
                let n = 40_000;
                let step = (c.t1 - c.t0) / n as f64;
                let mut last = c.curve.eval(c.t0);
                for i in 1..=n {
                    let p = c.curve.eval(c.t0 + step * i as f64);
                    off = off.max(ring.dist(p).abs().max(plane.dist(p).abs()));
                    let side = |p: heartwood::math::Point| (p.x * p.x + p.y * p.y).sqrt() - major;
                    let (a, b) = (side(last), side(p));
                    // Away from the tips the sides are half a width apart.
                    if a * b < 0.0 && a.abs().min(b.abs()) > 0.1 * width {
                        jumps += 1;
                        longest = longest.max((a - b).abs());
                    }
                    last = p;
                }
            }
            println!("{head} {:>6} {nodes:>5} {jumps:>6} {longest:>13.1e} {off:>9.0e}", curves.len());
        }
    }
}
