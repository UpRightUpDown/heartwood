//! Which of many boxes come close to each other.

use crate::TOL;
use crate::bvh::Bvh;
use crate::math::Aabb;

/// Up to this many boxes, trying all pairs beats building a tree.
const FEW: usize = 24;

/// How far two boxes are apart along one of the axes, negative when they overlap.
pub(super) fn gap(a: &Aabb, b: &Aabb) -> f64 {
    (a.min - b.max).max(b.min - a.max).max_elem()
}

/// All pairs of boxes that are no farther than [`TOL`] from each other, in order.
/// The time follows the number of boxes and of these pairs.
pub(super) fn close_pairs(boxes: &[Aabb]) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = Vec::new();
    if boxes.len() <= FEW {
        for (i, a) in boxes.iter().enumerate() {
            let later = i + 1..boxes.len();
            out.extend(later.filter(|&j| gap(a, &boxes[j]) <= TOL).map(|j| [i, j]));
        }
        return out;
    }
    let tree = Bvh::new(boxes.iter().enumerate().map(|(i, b)| (*b, i as u32)).collect());
    for (i, a) in boxes.iter().enumerate() {
        let from = out.len();
        let later = |j: u32| {
            if j as usize > i {
                out.push([i, j as usize]);
            }
        };
        tree.visit(|b| gap(a, b) <= TOL, later);
        out[from..].sort_unstable();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::Vec3;

    #[test]
    fn the_tree_finds_what_all_pairs_show() {
        let mut rng = Rng::new(17);
        let mut found = 0;
        for n in [0, 1, 5, 24, 25, 60, 300] {
            let mut any = |size: f64| Vec3::new(rng.unit(), rng.unit(), rng.unit()) * size;
            let boxes: Vec<Aabb> = (0..n)
                .map(|_| {
                    let (p, q) = (any(10.0), any(2.0));
                    Aabb { min: p, max: p + q }
                })
                .collect();
            let mut want = Vec::new();
            for i in 0..n {
                for j in i + 1..n {
                    if gap(&boxes[i], &boxes[j]) <= TOL {
                        want.push([i, j]);
                    }
                }
            }
            found += want.len();
            assert_eq!(close_pairs(&boxes), want);
        }
        assert!(found > 200, "{found}");
    }
}
