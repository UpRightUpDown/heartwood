//! Bodies whose meshes cross themselves though every face is reported good.
//! Run: t_meshing_cross
use heartwood::boolean::subtract;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::mesh::{Mesh, MeshOptions, mesh_serial};
use heartwood::primitives::*;
use heartwood::topo::Body;

/// Whether the segment `a b` passes through the inside of the triangle `t`.
fn stabs(a: Vec3, b: Vec3, t: [Vec3; 3]) -> bool {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let (x, y) = ((a - t[0]).dot(n), (b - t[0]).dot(n));
    let e = 1e-9 * n.norm();
    if !(x > e && y < -e || x < -e && y > e) { return false; }
    let p = a + (b - a) * (x / (x - y));
    let k = 1e-7 * n.norm2();
    (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(p - t[i]).dot(n) > k)
}

/// Pairs of an edge and a triangle that cross. Boxes sorted along one axis.
fn crossings(m: &Mesh) -> usize {
    let n = m.triangles.len();
    let c: Vec<[Vec3; 3]> = (0..n).map(|t| m.corners(t)).collect();
    let lo = |t: usize| [c[t][0].min(c[t][1]).min(c[t][2]), c[t][0].max(c[t][1]).max(c[t][2])];
    let bx: Vec<[Vec3; 2]> = (0..n).map(lo).collect();
    let mut o: Vec<usize> = (0..n).collect();
    o.sort_by(|a, b| bx[*a][0].x.total_cmp(&bx[*b][0].x));
    let mut out = 0;
    for i in 0..n {
        let s = o[i];
        for &t in &o[i + 1..] {
            if bx[t][0].x > bx[s][1].x { break; }
            if bx[t][0].y > bx[s][1].y || bx[s][0].y > bx[t][1].y || bx[t][0].z > bx[s][1].z || bx[s][0].z > bx[t][1].z { continue; }
            if m.triangles[s].iter().any(|v| m.triangles[t].contains(v)) { continue; }
            for k in 0..3 {
                out += stabs(c[s][k], c[s][(k + 1) % 3], c[t]) as usize;
                out += stabs(c[t][k], c[t][(k + 1) % 3], c[s]) as usize;
            }
        }
    }
    out
}

fn look(name: &str, b: &Body, chord: f64, angle: f64) {
    let m = mesh_serial(b, &MeshOptions { chord, angle });
    let v = heartwood::mass::mass(b).volume;
    println!("{name:<44} chord {chord:<6} {:>7} triangles  closed {}  bad {}  crossings {:>5}  volume {:.6} of {:.6}", m.triangles.len(), m.is_closed(), m.bad_faces.len(), crossings(&m), m.volume(), v);
}

fn main() {
    let w = Frame::WORLD;
    let at = |x: f64, y: f64, z: f64| w.at(vec3(x, y, z));
    let turned = Frame { o: vec3(0.0, 0.0, 0.0), ..Frame::from_zx(Vec3::ZERO, Vec3::Z, vec3(1.0, 0.13, 0.0)) };
    for gap in [0.05, 0.02, 0.008, 0.004, 0.002, 0.0005] {
        // A ball shaped hollow in a rod: no face touches both walls.
        if let Ok(b) = subtract(&cylinder(&w, 5.0, 20.0), &sphere(&at(0.0, 0.0, 10.0), 5.0 - gap)) {
            look(&format!("rod with a round hollow, wall {gap}"), &b, 0.01, 0.5);
        }
        // A slot between two circles that meet at its tips.
        let moon = subtract(&cylinder(&turned.at(vec3(0.0, 0.0, -1.0)), 5.0, 4.0), &cylinder(&turned.at(vec3(gap, 0.0, -2.0)), 5.0, 6.0));
        match moon.and_then(|k| subtract(&block(&at(-9.0, -9.0, 0.0), vec3(18.0, 18.0, 2.0)), &k)) {
            Ok(b) => look(&format!("plate with a moon slot, width {gap}"), &b, 0.01, 0.5),
            Err(e) => println!("moon {gap}: {e:?}"),
        }
        // The same with circles of two sizes, so that their points differ.
        let moon = subtract(&cylinder(&at(0.0, 0.0, -1.0), 5.0, 4.0), &cylinder(&at(1.0 + gap, 0.0, -2.0), 6.0, 6.0));
        match moon.and_then(|k| subtract(&block(&at(-9.0, -9.0, 0.0), vec3(18.0, 18.0, 2.0)), &k)) {
            Ok(b) => look(&format!("plate with a slot of radii 5 and 6, width {gap}"), &b, 0.01, 0.5),
            Err(e) => println!("slot {gap}: {e:?}"),
        }
        if let Ok(b) = subtract(&cylinder(&w, 5.0, 10.0), &cylinder(&turned.at(vec3(0.0, 0.0, -1.0)), 5.0 - gap, 12.0)) {
            look(&format!("pipe, wall {gap}"), &b, 0.01, 0.5);
        }
    }
}
