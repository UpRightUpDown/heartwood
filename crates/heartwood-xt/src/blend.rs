//! Surfaces that a ball leaves behind when it rolls along two others.

use crate::error::{ErrorKind, Result};
use crate::file::Node;
use crate::surface::{Fitted, Geometry};
use heartwood::geom::{Curve, SectionCurve, Surface};
use heartwood::math::{Frame, Point};
use heartwood_step::given::SurfaceIn;

/// The path of the centre of the ball.
enum Spine {
    /// The blend is a cylinder or a ring.
    Exact(Surface),
    /// The blend has no formula.
    #[allow(dead_code)]
    Section(Box<SectionCurve>),
}

pub struct Blend {
    spine: Spine,
}

/// The ring or cylinder that a ball leaves when its centre moves on a line or
/// circle.
fn simple(spine: &Curve, r: f64) -> std::result::Result<Option<Surface>, &'static str> {
    Ok(match spine {
        Curve::Line { o, d } => Some(Surface::Cylinder { f: Frame::from_z(*o, *d), r }),
        Curve::Circle { f, r: major } => {
            let r = if (r - major).abs() < 1e-9 * major { *major } else { r };
            if r > *major {
                return Err(
                    "a ball that rolls around a circle smaller than itself is not supported",
                );
            }
            Some(Surface::Torus { f: *f, major: *major, minor: r })
        }
        _ => None,
    })
}

impl<'f> Geometry<'f> {
    pub fn blend(&self, n: Node<'f>, depth: u32) -> Result<Blend> {
        let unsupported = |m: &str| n.error(ErrorKind::Unsupported, m);
        if n.letter("blend_type") != b'R' {
            return Err(unsupported("blends along an edge that stays are not supported"));
        }
        let range = n.list("range");
        let r = range.first().copied().unwrap_or(0.0).abs() * 1e3;
        let same = range.len() == 2 && (range[0].abs() - range[1].abs()).abs() * 1e3 < 1e-9;
        if !same || !n.list("thumb_weight").iter().all(|&w| w == 1.0) {
            return Err(unsupported("only blends of a ball with a fixed radius are supported"));
        }
        if !(r > 1e-9) {
            return Err(n.error(ErrorKind::Value, "the radius of this blend is missing"));
        }
        let spine = n.need("spine")?;
        let curve = self.curve(spine, depth + 1)?;
        if let Some(s) = simple(&curve, r).map_err(unsupported)? {
            return Ok(Blend { spine: Spine::Exact(s) });
        }
        let _ = self.section(spine, depth + 1);
        Err(unsupported("blends along a curve that is no line or circle are not supported"))
    }
}

impl Blend {
    /// The cylinder or ring that it is.
    pub fn surface(&self) -> Option<&Surface> {
        match &self.spine {
            Spine::Exact(s) => Some(s),
            Spine::Section(_) => None,
        }
    }

    pub fn fitted(&self, _points: &[Point]) -> std::result::Result<Fitted, String> {
        match &self.spine {
            Spine::Exact(s) => Ok(Fitted {
                surface: SurfaceIn::Exact { surface: s.clone(), same: true },
                same: true,
                off: 0.0,
            }),
            Spine::Section(_) => Err("not yet".into()),
        }
    }
}
