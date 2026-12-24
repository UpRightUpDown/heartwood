use super::*;
use crate::primitives::*;

fn lines(b: crate::Body, v: &View) -> Drawing {
    draw(&[b.into()], v, &Options::default()).unwrap()
}

/// Numbers of visible and hidden lines.
fn count(d: &Drawing) -> (usize, usize) {
    let v = d.lines.iter().filter(|l| l.visible).count();
    (v, d.lines.len() - v)
}

#[test]
fn a_block_has_nine_visible_and_three_hidden_edges() {
    let b = || block(&Frame::WORLD, vec3(3.0, 4.0, 5.0));
    assert_eq!(count(&lines(b(), &View::ISO)), (9, 3));
    for v in [View::FRONT, View::TOP, View::RIGHT, View::BACK, View::LEFT, View::BOTTOM] {
        assert_eq!(count(&lines(b(), &v)), (4, 0));
    }
}
