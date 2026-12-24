//! Bodies with free-form faces.

use super::*;
use heartwood::boolean::{subtract, union as unite};
use heartwood::convert::to_nurbs;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::sweep::extrude_surface;

/// A bicubic patch with five spans each way and heights that look random.
pub fn grid(seed: u64, shift: Vec3) -> NurbsSurface {
    let mut rng = Rng(seed + 1);
    let knots = [
        0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0,
    ];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let points = (0..64)
        .map(|k| vec3(at[k % 8], at[k / 8], 10.0 + 6.0 * (rng.unit() - 0.5)) + shift)
        .collect();
    NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points, None).unwrap()
}

/// The patch made into a slab. Its volume is 32000.
pub fn slab(seed: u64, shift: Vec3) -> Body {
    extrude_surface(&grid(seed, shift), vec3(0.0, 0.0, -20.0)).unwrap()
}

/// Solids with every kind of analytic face, also with poles, an apex, holes and
/// faces that go all the way round.
pub fn parts() -> Vec<(&'static str, Body)> {
    let f = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.2, -0.4, 0.9), Vec3::X);
    let at = |x: f64, y: f64, z: f64| f.at(f.to_world(vec3(x, y, z)));
    let cut = |a: &Body, b: &Body| subtract(a, b).unwrap();
    let block = block(&f, vec3(4.0, 3.0, 2.0));
    let ball = sphere(&f, 1.5);
    let ring = torus(&f, 3.0, 1.0);
    let rod = cylinder(&Frame::from_zx(f.o - f.x * 2.0, f.x, f.z), 0.8, 4.0);
    vec![
        ("sphere", ball.clone()),
        ("torus", ring.clone()),
        ("cylinder", cylinder(&f, 1.2, 2.5)),
        ("cone", cone(&f, 1.5, 0.0, 2.0)),
        ("frustum", cone(&f, 1.5, 0.7, 2.0)),
        (
            "drilled block",
            cut(&block, &cylinder(&at(2.0, 1.5, -1.0), 0.6, 4.0)),
        ),
        (
            "block with a dent",
            cut(&block, &sphere(&at(1.0, 1.0, 2.0), 0.7)),
        ),
        ("notched sphere", cut(&ball, &block)),
        (
            "drilled sphere",
            cut(&ball, &cylinder(&at(0.2, 0.1, -3.0), 0.5, 6.0)),
        ),
        ("cut torus", cut(&ring, &block)),
        (
            "drilled torus",
            cut(&ring, &cylinder(&at(3.0, 0.0, -3.0), 0.5, 6.0)),
        ),
        (
            "crossing rods",
            unite(&cylinder(&at(0.0, 0.0, -2.0), 1.0, 4.0), &rod).unwrap(),
        ),
        ("notched cone", cut(&cone(&f, 1.5, 0.0, 2.0), &block)),
    ]
}

/// The same solids with nothing but NURBS surfaces.
pub fn nurbs_parts() -> Vec<(&'static str, Body)> {
    let list = parts().into_iter();
    list.map(|(name, b)| (name, to_nurbs(&b).unwrap()))
        .collect()
}

/// A slab whose top and bottom are quilts of `n` by `n` patches with four spans
/// each way, all of them different. Its sides are flat and its volume is
/// 5 `n` times 10 `n` squared.
pub fn quilt(n: usize) -> Body {
    let mut rng = Rng(5);
    let (spans, size) = (4 * n, 10.0 * n as f64);
    let step = size / spans as f64;
    let mut knots = vec![0.0; 3];
    knots.extend((0..=spans).map(|k| k as f64 * step));
    knots.extend([size; 3]);
    let count = spans + 3;
    // Heights over these places make `x` and `y` run evenly.
    let at = |i: usize| (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0;
    let points = (0..count * count)
        .map(|k| vec3(at(k % count), at(k / count), 4.0 * (rng.unit() - 0.5)))
        .collect();
    let whole = NurbsSurface::new(3, 3, knots.clone(), knots.clone(), points, None).unwrap();
    let mut b = Body::new();
    let down = vec3(0.0, 0.0, -5.0 * n as f64);
    let place = |k: usize| k as f64 * 10.0;
    let m = n + 1;
    let mut layers = Vec::new();
    for s in [
        whole.clone(),
        whole.transformed(&Transform::translate(down)),
    ] {
        let corner = |k: usize| s.eval(place(k % m), place(k / m));
        let v: Vec<_> = (0..m * m).map(|k| b.add_vertex(corner(k))).collect();
        let edge = |c: NurbsCurve, i: usize| {
            let c = c.trimmed(place(i), place(i + 1)).unwrap();
            let g = EdgeGeom::new(Curve::Nurbs(Arc::new(c)), place(i), place(i + 1));
            Arc::new(g)
        };
        // Edges along x by row and column, then those along y.
        let mut along = [Vec::new(), Vec::new()];
        for j in 0..m {
            for i in 0..n {
                let x = edge(s.iso_v(place(j)), i);
                along[0].push(b.add_edge(x, [v[i + j * m], v[i + 1 + j * m]]));
                let y = edge(s.iso_u(place(j)), i);
                along[1].push(b.add_edge(y, [v[j + i * m], v[j + (i + 1) * m]]));
            }
        }
        layers.push((s, v, along));
    }
    let fin = |edge: EdgeId, fwd: bool| Fin { edge, fwd };
    for (s, _, along) in &layers {
        let top = s.eval(0.0, 0.0).z > 0.5 * down.z;
        for k in 0..n * n {
            let (i, j) = (k % n, k / n);
            let range = |i: usize| (place(i), place(i + 1));
            let patch = s.trimmed(range(i), range(j)).unwrap();
            let mut l = vec![
                fin(along[0][i + j * n], true),
                fin(along[1][j + (i + 1) * n], true),
                fin(along[0][i + (j + 1) * n], false),
                fin(along[1][j + i * n], false),
            ];
            if !top {
                l.reverse();
                l.iter_mut().for_each(|x| x.fwd = !x.fwd);
            }
            b.add_face(Face::new(Surface::nurbs(&patch).unwrap(), top, vec![l]));
        }
    }
    // The sides, each in one piece.
    let corners = [0, n, m * m - 1, n * m];
    let [(_, v, up), (_, w, low)] = &layers[..] else {
        unreachable!()
    };
    let posts = corners.map(|k| {
        let g = EdgeGeom::new(
            Curve::line(b.vertex(w[k]).p, b.vertex(v[k]).p),
            0.0,
            5.0 * n as f64,
        );
        b.add_edge(Arc::new(g), [w[k], v[k]])
    });
    let sides = [
        (0, 0, Vec3::Y * -1.0, true),
        (1, n, Vec3::X, true),
        (0, n, Vec3::Y, false),
        (1, 0, Vec3::X * -1.0, false),
    ];
    for (k, (way, row, normal, fwd)) in sides.into_iter().enumerate() {
        let run =
            |e: &[Vec<EdgeId>; 2]| -> Vec<EdgeId> { (0..n).map(|i| e[way][i + row * n]).collect() };
        // Along the bottom, up, back along the top and down.
        let (mut a, mut c) = (run(low), run(up));
        if fwd {
            c.reverse();
        } else {
            a.reverse();
        }
        let mut l: Vec<Fin> = a.into_iter().map(|e| fin(e, fwd)).collect();
        l.push(fin(posts[(k + 1) % 4], true));
        l.extend(c.into_iter().map(|e| fin(e, !fwd)));
        l.push(fin(posts[k], false));
        let o = b.vertex(w[corners[k]]).p;
        let plane = Surface::Plane(Frame::from_zx(o, normal, Vec3::Z));
        b.add_face(Face::new(plane, true, vec![l]));
    }
    b
}

/// Every free-form part in `poses` places of its own.
pub fn mixed(poses: usize) -> Vec<Body> {
    let mut rng = Rng(17);
    let mut out = Vec::new();
    for k in 0..poses {
        for (_, b) in nurbs_parts() {
            let spin = Transform::rotate(Vec3::ZERO, rng.vec(1.0), rng.unit() * TAU);
            let row = vec3(12.0 * k as f64, 12.0 * (out.len() % 13) as f64, 0.0);
            out.push(b.transformed(&Transform::translate(row).after(&spin)));
        }
    }
    out
}
