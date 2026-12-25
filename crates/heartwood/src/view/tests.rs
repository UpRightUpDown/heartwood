use super::*;
use crate::boolean::subtract;
use crate::primitives::*;
use std::f64::consts::PI;

fn lines(b: crate::Body, v: &View) -> Drawing {
    draw(&[b.into()], v, &Options::default()).unwrap()
}

/// Numbers of visible and hidden lines.
fn count(d: &Drawing) -> (usize, usize) {
    let v = d.lines.iter().filter(|l| l.visible).count();
    (v, d.lines.len() - v)
}

const SIDES: [View; 6] =
    [View::FRONT, View::BACK, View::LEFT, View::RIGHT, View::TOP, View::BOTTOM];

#[test]
fn a_block_has_nine_visible_and_three_hidden_edges() {
    let b = || block(&Frame::WORLD, vec3(3.0, 4.0, 5.0));
    assert_eq!(count(&lines(b(), &View::ISO)), (9, 3));
    for v in SIDES {
        assert_eq!(count(&lines(b(), &v)), (4, 0));
        // Nearly along an axis there are walls in the picture, but thinner than anything.
        let turned = View { direction: v.direction + vec3(3e-10, 2e-10, 1e-10), ..v };
        assert_eq!(count(&lines(b(), &turned)), (4, 0));
    }
}

#[test]
fn pictures_lie_where_the_points_of_space_do() {
    let d = lines(block(&Frame::WORLD, vec3(3.0, 4.0, 5.0)), &View::FRONT);
    let (lo, hi) = d.bounds().unwrap();
    assert!((lo - vec2(0.0, 0.0)).norm() < 1e-12 && (hi - vec2(3.0, 5.0)).norm() < 1e-12);
    for v in SIDES.into_iter().chain([View::ISO]) {
        let d = lines(cone(&Frame::WORLD.at(vec3(7.0, 8.0, 9.0)), 3.0, 1.0, 2.0), &v);
        for l in &d.lines {
            for x in [0.0, 0.3, 1.0] {
                // A shape is run through evenly in its own way, so only the ends agree.
                if x == 0.3 && !matches!(l.shape, Shape::Arc { .. }) {
                    continue;
                }
                let (p, q) = (d.project(d.point(l, x)), l.shape.at(x));
                assert!((p - q).norm() < 1e-9, "{v:?} {:?} {p:?} {q:?}", l.shape);
            }
        }
    }
}

/// A rod seen from its side is a rectangle, and from its end a circle.
#[test]
fn a_cylinder_has_two_outlines() {
    let b = || cylinder(&Frame::WORLD, 2.0, 5.0);
    let d = lines(b(), &View::FRONT);
    assert_eq!(count(&d), (4, 0));
    let outlines: Vec<&Line> = d.lines.iter().filter(|l| l.kind == Kind::Outline).collect();
    assert_eq!(outlines.len(), 2);
    for l in outlines {
        assert!((l.shape.at(0.5).x.abs() - 2.0).abs() < 1e-9);
    }
    let d = lines(b(), &View::TOP);
    assert_eq!(count(&d), (1, 0));
    assert!(matches!(d.lines[0].shape, Shape::Arc { radius, .. } if (radius - 2.0).abs() < 1e-12));
    // Seen at a slant, the lower edge is hidden on one half.
    let d = lines(b(), &View::ISO);
    assert_eq!(count(&d), (4, 1));
    let hidden = d.lines.iter().find(|l| !l.visible).unwrap();
    assert!((hidden.t1 - hidden.t0 - PI).abs() < 1e-6);
}

/// The outline of a cone is where a plane through the direction of view touches it.
#[test]
fn a_cone_shows_two_outlines_from_the_side_and_none_from_above_its_slope() {
    let b = || cone(&Frame::WORLD, 3.0, 0.0, 4.0);
    assert_eq!(count(&lines(b(), &View::FRONT)), (3, 0));
    // The slope is 3 to 4, so a view steeper than that sees all of the side.
    let steep = View::along(vec3(0.0, 0.7, -1.0));
    assert_eq!(count(&lines(b(), &steep)), (1, 0));
    let flat = View::along(vec3(0.0, 0.8, -1.0));
    assert_eq!(count(&lines(b(), &flat)), (3, 1));
}

#[test]
fn a_ball_is_a_circle_from_everywhere() {
    for v in SIDES.into_iter().chain([View::ISO, View::along(vec3(0.3, -0.2, 0.7))]) {
        let d = lines(sphere(&Frame::WORLD.at(vec3(1.0, 2.0, 3.0)), 3.0), &v);
        assert_eq!(count(&d), (1, 0));
        let Shape::Arc { radius, a0, a1, .. } = d.lines[0].shape else { panic!("not an arc") };
        assert!((radius - 3.0).abs() < 1e-9 && ((a1 - a0).abs() - 2.0 * PI).abs() < 1e-9);
    }
}

/// The picture of the inner outline of a ring has four cusps when the sine of the angle
/// between the view and the plane of the ring is below the root of the thin radius over the
/// wide one.
#[test]
fn a_ring_has_cusps_when_it_is_seen_from_low_enough() {
    let (major, minor) = (4.0, 1.0);
    let limit = 0.5;
    for (sine, cusps) in [(limit - 0.01, 4), (limit + 0.01, 0), (0.1, 4), (0.9, 0)] {
        let up = -sine;
        let v = View::along(vec3(0.0, (1.0f64 - sine * sine).sqrt(), up));
        let d = lines(torus(&Frame::WORLD, major, minor), &v);
        // A cusp is where a line of the drawing ends and the outline turns back.
        let w = d.frame.z;
        let mut found = 0;
        for l in &d.lines {
            for x in [0.0, 1.0] {
                let t = if x == 0.0 { l.t0 } else { l.t1 };
                let along = l.path.d1(t).1.unit();
                found += (along.cross(w).norm() < 1e-3) as usize;
            }
        }
        assert_eq!(found, 2 * cusps, "at {sine}");
        // The outer outline is visible all around.
        assert!(d.lines.iter().any(|l| l.visible && (l.t1 - l.t0 - 2.0 * PI).abs() < 1e-9));
    }
}

/// From above a ring is two circles. From the side it is a slot with two hidden halves of
/// circles where the hole is.
#[test]
fn a_ring_along_the_axes() {
    let b = || torus(&Frame::WORLD, 4.0, 1.0);
    let d = lines(b(), &View::TOP);
    assert_eq!(count(&d), (2, 0));
    let d = lines(b(), &View::FRONT);
    assert_eq!(count(&d), (4, 2));
    for l in d.lines.iter().filter(|l| !l.visible) {
        assert!(matches!(l.shape, Shape::Arc { radius, .. } if (radius - 1.0).abs() < 1e-9));
    }
}

/// Through a hole in a plate one sees a part of its lower edge, if the plate is not too
/// thick for the slant. The two circles are of equal size, so they cross at two places that
/// follow from how far one is moved against the other.
#[test]
fn the_far_edge_of_a_hole_is_seen_through_it() {
    let (r, h, slant) = (3.0, 2.0, 1.0);
    let b = block(&Frame::WORLD, vec3(10.0, 10.0, h));
    let b = subtract(&b, &cylinder(&Frame::WORLD.at(vec3(5.0, 5.0, -1.0)), r, h + 2.0)).unwrap();
    let d = lines(b, &View::along(vec3(slant, 0.0, -1.0)));
    let low = d.lines.iter().filter(|l| {
        l.visible && matches!(l.path, Path::Curve(Curve::Circle { f, .. }) if f.o.z.abs() < 1e-9)
    });
    let low: Vec<&Line> = low.collect();
    assert_eq!(low.len(), 1);
    // Looking down along (1, 0, -1), a point of the lower circle is seen where it lies in the
    // upper one after moving back by the thickness.
    let half = crate::math::acos(0.5 * h * slant / r);
    assert!((low[0].t1 - low[0].t0 - 2.0 * half).abs() < 1e-7);
}

#[test]
fn bodies_hide_each_other_and_copies_need_no_body_of_their_own() {
    let small = std::sync::Arc::new(block(&Frame::WORLD, vec3(1.0, 1.0, 1.0)));
    let at = |y: f64| Placed::new(small.clone(), Transform::translate(vec3(0.0, y, 0.0)));
    // One behind the other: all edges fall together.
    let d = draw(&[at(0.0), at(5.0), at(9.0)], &View::FRONT, &Options::default()).unwrap();
    assert_eq!(count(&d), (4, 0));
    assert!(d.lines.iter().all(|l| l.body == 0));
    // A larger one in front hides the small one, wherever they are in the list.
    let wall = Placed::from(block(&Frame::WORLD.at(vec3(-1.0, -3.0, -1.0)), vec3(3.0, 1.0, 3.0)));
    let d = draw(&[at(0.0), wall.clone()], &View::FRONT, &Options::default()).unwrap();
    assert_eq!(count(&d), (4, 4));
    assert!(d.lines.iter().all(|l| l.visible == (l.body == 1)));
    let d = draw(&[at(0.0), wall], &View::BACK, &Options::default()).unwrap();
    assert_eq!(count(&d), (8, 0));
}

/// A rod that is stuck through a plate goes behind its face in the middle of its outline.
#[test]
fn a_line_that_goes_into_another_body_is_hidden_from_there_on() {
    let plate = block(&Frame::WORLD.at(vec3(-5.0, -5.0, 0.0)), vec3(10.0, 10.0, 1.0));
    let rod = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -2.0)), 1.0, 5.0);
    let v = View::along(vec3(0.0, 1.0, -1.0));
    let d = draw(&[plate.into(), rod.into()], &v, &Options::default()).unwrap();
    let seen = d.lines.iter().filter(|l| l.body == 1 && l.kind == Kind::Outline && l.visible);
    let ends: Vec<f64> = seen.map(|l| d.point(l, 0.0).z).collect();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|z| (z - 1.0).abs() < 1e-6), "{ends:?}");
}

#[test]
fn a_mirrored_and_scaled_copy_is_drawn_like_a_body() {
    let b = subtract(
        &block(&Frame::WORLD, vec3(4.0, 3.0, 2.0)),
        &cylinder(&Frame::WORLD.at(vec3(1.0, 1.0, 1.0)), 0.5, 2.0),
    )
    .unwrap();
    let t = Transform::mirror(vec3(1.0, 0.0, 0.0), vec3(1.0, 2.0, 0.5))
        .after(&Transform::scale(vec3(0.0, 1.0, 0.0), 2.0));
    let v = View::along(vec3(0.4, 1.0, -0.7));
    let copy = draw(&[Placed::new(b.clone(), t)], &v, &Options::default()).unwrap();
    let own = lines(b.transformed(&t), &v);
    assert_eq!(count(&copy), count(&own));
    let sum = |d: &Drawing| d.lines.iter().map(|l| d.project(d.point(l, 0.0)).norm()).sum::<f64>();
    assert!((sum(&copy) - sum(&own)).abs() < 1e-6);
}

#[test]
fn smooth_edges_are_drawn_if_wanted() {
    // Half a pipe bend is smooth where two rings meet. A stadium has straight and round walls.
    let p = {
        let mut d = crate::sweep::Profile::on(Frame::WORLD);
        d.slot((0.0, 0.0), (4.0, 0.0), 1.0);
        d.build().unwrap()
    };
    let b = crate::sweep::extrude(&p, vec3(0.0, 0.0, 2.0)).unwrap();
    let all = lines(b.clone(), &View::ISO);
    assert!(all.lines.iter().any(|l| l.kind == Kind::Smooth));
    let some = Options { smooth: false, hidden: false, ..Options::default() };
    let some = draw(&[b.into()], &View::ISO, &some).unwrap();
    assert!(some.lines.iter().all(|l| l.kind != Kind::Smooth && l.visible));
}

#[test]
fn bad_questions_are_refused() {
    let b = || Placed::from(block(&Frame::WORLD, vec3(1.0, 1.0, 1.0)));
    let nowhere = View { direction: Vec3::ZERO, up: Vec3::Z };
    let opt = Options::default();
    assert_eq!(draw(&[b()], &nowhere, &opt).unwrap_err(), DrawError::Direction);
    let nan = View { direction: vec3(f64::NAN, 0.0, 1.0), up: Vec3::Z };
    assert_eq!(draw(&[b()], &nan, &opt).unwrap_err(), DrawError::Direction);
    let bad = Options { tolerance: 0.0, ..opt };
    assert_eq!(draw(&[b()], &View::TOP, &bad).unwrap_err(), DrawError::Tolerance);
    // A box without a lid.
    let mut open = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
    open.remove_face(FaceId(1));
    let got = draw(&[open.into()], &View::ISO, &opt);
    assert!(matches!(got, Err(DrawError::Open { body: 0, .. })));
    // Nothing is no mistake, and `up` along the view is a question of taste.
    assert!(draw(&[], &View::TOP, &opt).unwrap().lines.is_empty());
    let up = View { direction: -Vec3::Z, up: Vec3::Z };
    assert_eq!(draw(&[b()], &up, &opt).unwrap().lines.len(), 4);
}

#[test]
fn files_hold_every_line() {
    let b = torus(&Frame::WORLD, 4.0, 1.0);
    let d = draw(
        &[b.into(), cylinder(&Frame::WORLD, 2.0, 5.0).into()],
        &View::ISO,
        &Options::default(),
    )
    .unwrap();
    let page = svg(&d);
    assert_eq!(page.matches('M').count(), d.lines.len());
    assert!(page.contains("visible-outline") && page.contains("stroke-dasharray"));
    let text = dxf(&d, 0.01);
    let count = ["LINE\n8", "ARC\n8", "CIRCLE\n8"].map(|x| text.matches(&format!("\n{x}")).count());
    let curves =
        d.lines.iter().filter(|l| !matches!(l.shape, Shape::Segment { .. } | Shape::Arc { .. }));
    assert_eq!(count.iter().sum::<usize>() + text.matches("\nPOLYLINE\n").count(), d.lines.len());
    assert_eq!(text.matches("\nPOLYLINE\n").count(), curves.count());
    assert!(!page.contains("NaN") && !text.contains("NaN"));
}

/// Where the outline of a free-form surface is, the surface is seen from its edge.
#[test]
fn outlines_of_free_form_surfaces_are_exact() {
    for b in [
        torus(&Frame::WORLD, 4.0, 1.5),
        sphere(&Frame::WORLD, 2.0),
        cone(&Frame::WORLD, 3.0, 1.0, 2.0),
    ] {
        let free = crate::convert::to_nurbs(&b).unwrap();
        for v in [View::ISO, View::along(vec3(0.3, 1.0, 0.1)), View::FRONT] {
            let (d, e) = (lines(free.clone(), &v), lines(b.clone(), &v));
            let w = d.frame.z;
            for l in d.lines.iter().filter(|l| matches!(l.from, From::Face(_))) {
                let From::Face(f) = l.from else { continue };
                for x in [0.1, 0.4, 0.77] {
                    let p = d.point(l, x);
                    assert!(free.face(f).surface.normal(p).dot(w).abs() < 1e-7);
                }
            }
            // The picture is as large as that of the body with formulas.
            let ((a0, a1), (b0, b1)) = (d.bounds().unwrap(), e.bounds().unwrap());
            assert!((a0 - b0).norm() < 0.05 && (a1 - b1).norm() < 0.05, "{v:?}");
        }
    }
}

/// A small bump on a large surface has a small closed outline of its own.
#[test]
fn a_small_closed_outline_is_not_missed() {
    use crate::geom::nurbs::NurbsSurface;
    // A flat sheet with one control point lifted.
    let n = 24;
    let knots = |n: usize| {
        let mut k = vec![0.0; 3];
        k.extend((0..=n - 3).map(|i| i as f64));
        k.extend([(n - 3) as f64; 3]);
        k
    };
    let mut points = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let z = if (i, j) == (17, 6) { 1.0 } else { 0.0 };
            points.push(vec3(i as f64, j as f64, z));
        }
    }
    let s = NurbsSurface::new(3, 3, knots(n), knots(n), points, None).unwrap();
    let s = crate::geom::Surface::nurbs(&s).unwrap();
    let crate::geom::Surface::Nurbs(f) = &s else { panic!("a free-form surface") };
    // The steepest slope of the bump is 4/9, where the derivative and the value of the basis
    // function are both 2/3. The view has a horizontal part of 0.216, so nothing turns away
    // as long as its height is above 0.096.
    let above = vec3(0.21, -0.05, 0.1).unit();
    assert!(contour::trace(f, above, &f.bbox()).unwrap().is_empty());
    let w = vec3(0.21, -0.05, 0.09).unit();
    let rims = contour::trace(f, w, &f.bbox()).unwrap();
    let closed = rims.iter().filter(|r| r.closed).count();
    assert_eq!((rims.len(), closed), (1, 1));
    let long = rims[0].nodes.last().unwrap().t;
    assert!(long > 0.5 && long < 8.0, "{long}");
    for n in &rims[0].nodes {
        assert!(contour::off(f, w, n.p) < 1e-9);
    }
}

/// The curve in which a thin rod goes into a thick one lies on both. Along the axis of one
/// of them it is a circle in the picture, and beside it a straight line or a curve.
#[test]
fn curves_on_a_cylinder_are_round_along_its_axis() {
    let thick = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -3.0)), 2.0, 6.0);
    let thin = cylinder(&Frame::from_zx(Vec3::ZERO, Vec3::X, Vec3::Y), 1.0, 5.0);
    let b = crate::boolean::union(&thick, &thin).unwrap();
    for (v, r) in [(View::TOP, 2.0), (View::RIGHT, 1.0), (View::LEFT, 1.0)] {
        let opt = Options { smooth: false, ..Options::default() };
        let d = draw(&[b.clone().into()], &v, &opt).unwrap();
        let mut found = 0;
        for l in &d.lines {
            for x in [0.0, 1.0] {
                assert!((d.project(d.point(l, x)) - l.shape.at(x)).norm() < 1e-9);
            }
            if matches!(&l.path, Path::Curve(Curve::Section(_))) {
                let Shape::Arc { radius, .. } = l.shape else { panic!("{:?}", l.shape) };
                assert!((radius - r).abs() < 1e-12);
                let mid = d.project(d.point(l, 0.5));
                assert!((mid.norm() - r).abs() < 1e-9);
                found += 1;
            }
        }
        // From above and from the right a rim of a rod lies in front of it and is drawn.
        assert_eq!(found > 0, v.direction == View::LEFT.direction, "{v:?}");
    }
    let d = lines(b, &View::FRONT);
    assert!(d.lines.iter().any(|l| matches!(l.path, Path::Curve(Curve::Section(_)))));
}
