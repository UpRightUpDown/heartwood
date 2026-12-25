//! A solid that a file gives as a closed set of triangles, such as a `TESSELLATED_SOLID`.
//! It becomes a solid with flat faces: the triangles in one plane make one face, and a
//! row of short edges in one line makes one edge.

use super::{CHECK_TOL, NONE, RawFace, Solid};
use crate::error::ErrorKind;
use crate::geometry::SurfaceIn;
use crate::part21::{Cursor, Entity, Result};
use heartwood::TOL;
use heartwood::geom::Surface;
use heartwood::math::{Aabb, Frame, Point, Vec3};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// The points of triangles often had single precision once, so that they are up to this
/// part of the largest coordinate away from their plane.
const SINGLE: f64 = f32::EPSILON as f64;

struct Triangle {
    v: [u32; 3],
    /// The instance that it comes from.
    id: u64,
}

/// Finds the vertex at a point. Each face of a file may have points of its own, so those
/// closer than `TOL` are one vertex.
#[derive(Default)]
struct Places(HashMap<[i64; 3], Vec<u32>>);

impl Places {
    fn vertex(&mut self, solid: &mut Solid, p: Point) -> u32 {
        const CELL: f64 = 10.0 * TOL;
        let cell = |p: Point| [p.x, p.y, p.z].map(|x| (x / CELL).floor() as i64);
        let (lo, hi) = (cell(p - Vec3::splat(TOL)), cell(p + Vec3::splat(TOL)));
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    let near = self.0.get(&[x, y, z]).into_iter().flatten();
                    let mut near = near.filter(|&&v| solid.vertices[v as usize].p.dist(p) < TOL);
                    if let Some(&v) = near.next() {
                        return v;
                    }
                }
            }
        }
        let v = solid.add_vertex(p);
        self.0.entry(cell(p)).or_default().push(v);
        v
    }
}

/// How often the plane of a face is worked out anew from the triangles found so far, each
/// time in the hope of finding more.
const ROUNDS: usize = 16;

/// Sides of triangles have the number `3 * triangle + corner`, where the corner is the
/// one that they start at.
struct Net {
    triangles: Vec<Triangle>,
    /// For each side the one that runs along it in the other direction. `NONE` where
    /// not just two triangles meet, or where they do not agree about the outside.
    twin: Vec<u32>,
    /// The face that each triangle belongs to.
    face: Vec<u32>,
}

impl Net {
    fn new(triangles: Vec<Triangle>) -> Net {
        let mut net = Net {
            twin: vec![NONE; 3 * triangles.len()],
            face: vec![NONE; triangles.len()],
            triangles,
        };
        let key = |&h: &u32| {
            let (a, b) = net.ends(h);
            (a.min(b), a.max(b), a > b, h)
        };
        let mut sides: Vec<_> = (0..net.twin.len() as u32).map(|h| key(&h)).collect();
        sides.sort_unstable();
        for s in sides.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
            if let &[(.., false, a), (.., true, b)] = s {
                net.twin[a as usize] = b;
                net.twin[b as usize] = a;
            }
        }
        net
    }

    fn next(h: u32) -> u32 {
        h - h % 3 + (h + 1) % 3
    }

    fn start(&self, h: u32) -> u32 {
        self.triangles[h as usize / 3].v[h as usize % 3]
    }

    fn ends(&self, h: u32) -> (u32, u32) {
        (self.start(h), self.start(Net::next(h)))
    }

    /// Whether a side lies on the boundary of its face.
    fn bounds(&self, h: u32) -> bool {
        let twin = self.twin[h as usize];
        twin == NONE || self.face[twin as usize / 3] != self.face[h as usize / 3]
    }

    /// The loops around the triangles of a face.
    fn loops(&self, members: &[u32]) -> Vec<Vec<u32>> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for first in members.iter().flat_map(|&i| 3 * i..3 * i + 3) {
            if !self.bounds(first) || seen.contains(&first) {
                continue;
            }
            let (mut l, mut h) = (Vec::new(), first);
            while seen.insert(h) {
                l.push(self.start(h));
                // The next side of the boundary, turning about the end of this one through
                // the triangles of the face, so that loops touch at a point but never cross.
                h = Net::next(h);
                while !self.bounds(h) {
                    h = Net::next(self.twin[h as usize]);
                }
            }
            out.push(l);
        }
        out
    }
}

impl Solid<'_, '_, '_> {
    /// Reads the triangles of a solid or a shell and makes faces of them.
    pub(super) fn facets(&mut self, e: Entity) -> Result<()> {
        let (_, mut c) = self.geo.file.record(e)?;
        c.skip()?;
        c.open()?;
        let (mut places, mut lists) = (Places::default(), HashMap::new());
        let (mut seen, mut triangles) = (HashSet::new(), Vec::new());
        while c.more() {
            let id = c.reference()?;
            if self.first(id, &mut seen)? {
                self.triangles(id, &mut places, &mut lists, &mut triangles)
                    .map_err(|x| x.entity(id))?;
            }
        }
        // Without an area it only shows where the points of a strip repeat.
        triangles.retain(|t| t.v[0] != t.v[1] && t.v[1] != t.v[2] && t.v[2] != t.v[0]);
        let count = triangles.len();
        self.flat_faces(e, Net::new(triangles))?;
        let m = format!(
            "the file has only triangles of this solid; its {count} triangles were read as {} flat faces",
            self.raw.len()
        );
        self.notes.push(self.error(e, ErrorKind::Accuracy, m));
        self.shells.push(self.raw.len());
        Ok(())
    }

    /// The triangles of one part of the surface.
    fn triangles(
        &mut self,
        id: u64,
        places: &mut Places,
        lists: &mut HashMap<u64, Vec<u32>>,
        out: &mut Vec<Triangle>,
    ) -> Result<()> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        let strips = match name {
            b"TRIANGULATED_FACE" => false,
            b"COMPLEX_TRIANGULATED_FACE" => true,
            // Lines and points that the triangles have as well.
            b"TESSELLATED_EDGE" | b"TESSELLATED_CONNECTING_EDGE" | b"TESSELLATED_VERTEX" => {
                return Ok(());
            }
            _ => return Err(self.geo.file.wrong(e, "a face of triangles")),
        };
        c.skip()?;
        let list = c.reference()?;
        let points = match lists.entry(list) {
            Entry::Occupied(x) => x.into_mut(),
            Entry::Vacant(x) => x.insert(self.coordinates(list, places)?),
        };
        // The number of points, the normals and the surface that the triangles stand for.
        for _ in 0..3 {
            c.skip()?;
        }
        let bad = || {
            let m = "a triangle names a point that its list does not have";
            self.geo.file.error(e, ErrorKind::Value, m)
        };
        let pick = |l: &[u32], n: i64| {
            let i = usize::try_from(n).ok().and_then(|n| n.checked_sub(1));
            i.and_then(|i| l.get(i).copied()).ok_or_else(bad)
        };
        let row = |c: &mut Cursor, from: &[u32]| {
            let mut out = Vec::new();
            c.open()?;
            while c.more() {
                out.push(pick(from, c.integer()?)?);
            }
            c.close()?;
            Ok(out)
        };
        // Without a selection the triangles count the points of the list itself.
        let own = row(&mut c, points)?;
        let points = if own.is_empty() { points } else { &own };
        for fan in [false, true] {
            if fan && !strips {
                break;
            }
            c.open()?;
            while c.more() {
                let l = row(&mut c, points)?;
                if l.len() < 3 || !strips && l.len() != 3 {
                    return Err(self.error(e, ErrorKind::Value, "a triangle needs three corners"));
                }
                out.extend((2..l.len()).map(|i| {
                    let v = match i % 2 {
                        _ if fan => [l[0], l[i - 1], l[i]],
                        0 => [l[i - 2], l[i - 1], l[i]],
                        _ => [l[i - 1], l[i - 2], l[i]],
                    };
                    Triangle { v, id }
                }));
            }
            c.close()?;
        }
        Ok(())
    }

    /// The vertices at the points of a `COORDINATES_LIST`.
    fn coordinates(&mut self, id: u64, places: &mut Places) -> Result<Vec<u32>> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        if name != b"COORDINATES_LIST" {
            return Err(self.geo.file.wrong(e, "COORDINATES_LIST"));
        }
        c.skip()?;
        c.skip()?;
        c.open()?;
        let mut out = Vec::new();
        while c.more() {
            let p = self.geo.coordinates(e, &mut c)?;
            c.close()?;
            out.push(places.vertex(self, p));
        }
        Ok(out)
    }

    /// Joins the triangles that lie in one plane into faces.
    fn flat_faces(&mut self, e: Entity, mut net: Net) -> Result<()> {
        let all = Aabb::from_points(self.vertices.iter().map(|v| v.p));
        let far = all.min.abs().max_elem().max(all.max.abs().max_elem());
        let flat = CHECK_TOL.max(SINGLE * far);
        let at = |v: u32| self.vertices[v as usize].p;
        // Twice the area of each triangle, along its normal, and its longest side.
        let measure = |(i, t): (usize, &Triangle)| {
            let [a, b, c] = t.v.map(at);
            let sides = [a.dist(b), b.dist(c), c.dist(a)];
            let k = (0..3).fold(0, |k, i| if sides[i] > sides[k] { i } else { k });
            ((b - a).cross(c - a), sides[k], (3 * i + k) as u32)
        };
        let sizes: Vec<(Vec3, f64, u32)> = net.triangles.iter().enumerate().map(measure).collect();
        // So narrow that its corners do not tell its plane.
        let narrow = |i: u32| {
            let (area, length, _) = sizes[i as usize];
            area.norm() < flat * length
        };
        // The largest triangle knows the plane of its face best.
        let mut order: Vec<u32> = (0..sizes.len() as u32).filter(|&i| !narrow(i)).collect();
        let size = |i: u32| sizes[i as usize].0.norm2();
        order.sort_by(|&a, &b| size(b).total_cmp(&size(a)).then(a.cmp(&b)));
        let mut faces: Vec<(Frame, Vec<u32>)> = Vec::new();
        for first in order {
            if net.face[first as usize] != NONE {
                continue;
            }
            let mut plane = {
                let i = first as usize;
                Frame::from_z(at(net.triangles[i].v[0]), sizes[i].0)
            };
            let off = |plane: &Frame, i: u32| {
                let off = net.triangles[i as usize].v.map(|v| (at(v) - plane.o).dot(plane.z).abs());
                off[0].max(off[1]).max(off[2])
            };
            let face = faces.len() as u32;
            net.face[first as usize] = face;
            let mut members = vec![first];
            for _ in 0..ROUNDS {
                let (known, mut done) = (members.len(), 0);
                while let Some(&i) = members.get(done) {
                    done += 1;
                    for h in 3 * i..3 * i + 3 {
                        let twin = net.twin[h as usize];
                        let j = twin / 3;
                        if twin == NONE || net.face[j as usize] != NONE {
                            continue;
                        }
                        let (area, _, longest) = sizes[j as usize];
                        let fits = off(&plane, j) <= flat;
                        // A narrow one goes with the triangle at its longest side.
                        if match narrow(j) {
                            true => fits || longest == twin,
                            false => fits && area.dot(plane.z) > 0.0,
                        } {
                            net.face[j as usize] = face;
                            members.push(j);
                        }
                    }
                }
                // A plane of exact numbers stays exact. The points of others are only near
                // one, and a small triangle does not know it well.
                if members.len() == known || members.iter().all(|&i| off(&plane, i) <= TOL) {
                    break;
                }
                let (mut n, mut o, mut whole) = (Vec3::ZERO, Vec3::ZERO, 0.0);
                for &i in &members {
                    let area = sizes[i as usize].0;
                    let [a, b, c] = net.triangles[i as usize].v.map(at);
                    n += area;
                    o += (a + b + c) * (area.norm() / 3.0);
                    whole += area.norm();
                }
                let better = Frame::from_z(o / whole, n);
                let most = |plane| members.iter().map(|&i| off(plane, i)).fold(0.0, f64::max);
                if most(&better) > most(&plane).max(flat) {
                    break;
                }
                plane = better;
            }
            faces.push((plane, members));
        }
        if let Some(i) = net.face.iter().position(|&f| f == NONE) {
            let m = "a triangle is so narrow that nothing tells its plane";
            return Err(self.error(e, ErrorKind::Value, m).entity(net.triangles[i].id));
        }
        let loops: Vec<Vec<Vec<u32>>> = faces.iter().map(|f| net.loops(&f.1)).collect();
        // At a corner more than two edges meet, and in between lie only the points of a
        // line where two planes meet.
        let mut edges = vec![0u32; self.vertices.len()];
        loops.iter().flatten().flatten().for_each(|&v| edges[v as usize] += 1);
        let corner = |v: u32| edges[v as usize] > 2;
        let loops: Vec<Vec<Vec<u32>>> = loops
            .into_iter()
            .map(|f| f.iter().map(|l| straighten(l, corner, at, flat)).collect())
            .collect();
        for ((plane, members), loops) in faces.into_iter().zip(loops) {
            let id = net.triangles[members[0] as usize].id;
            let from = self.geo.file.get(id).unwrap_or(e);
            if loops.iter().any(|l| l.len() < 3) {
                let m = "a flat face is so narrow that its edges are one line";
                return Err(self.error(from, ErrorKind::Value, m));
            }
            let mut out = Vec::with_capacity(loops.len());
            for l in loops {
                let next = l.iter().cycle().skip(1);
                let uses = l.iter().zip(next).map(|(&a, &b)| self.straight_edge(from, a, b));
                out.push(uses.collect::<Result<_>>()?);
            }
            self.raw.push(RawFace {
                id,
                surface: SurfaceIn::Exact { surface: Surface::Plane(plane), same: true },
                keep: true,
                loops: out,
                hollow: false,
            });
        }
        Ok(())
    }
}

/// A loop without the points in between two corners where they lie on the line from the
/// one to the other. The face on the other side gives the same answer.
fn straighten(
    l: &[u32],
    corner: impl Fn(u32) -> bool,
    at: impl Fn(u32) -> Point,
    flat: f64,
) -> Vec<u32> {
    let corners: Vec<usize> = (0..l.len()).filter(|&i| corner(l[i])).collect();
    let Some(&first) = corners.first() else {
        return l.to_vec();
    };
    let ends = corners.iter().skip(1).copied().chain([first + l.len()]);
    let mut out = Vec::with_capacity(l.len());
    for (&i, k) in corners.iter().zip(ends) {
        let (a, b) = (l[i], l[k % l.len()]);
        out.push(a);
        let row = (i + 1..k).map(|j| l[j % l.len()]);
        let (o, to) = (at(a.min(b)), at(a.max(b)));
        let on_line = |v: u32| {
            let (d, p) = (to - o, at(v) - o);
            let t = p.dot(d) / d.norm2();
            (0.0..=1.0).contains(&t) && (p - d * t).norm() <= flat
        };
        if a == b || !row.clone().all(on_line) {
            out.extend(row);
        }
    }
    out
}
