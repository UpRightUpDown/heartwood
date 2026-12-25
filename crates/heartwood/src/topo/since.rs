//! What a later version of a body has that an earlier one never had.

use super::body::{Body, Face, FaceId};

impl Body {
    /// The faces whose handles were given out after `old` was finished. Handles are never
    /// used twice, so these are new or were cut from other faces. The time follows their
    /// number and not the size of the body.
    ///
    /// This makes sense for a body that was made from `old` by an operation that keeps the
    /// handles, such as a subtraction.
    pub fn faces_since(&self, old: &Body) -> impl Iterator<Item = (FaceId, &Face)> + '_ {
        let range = old.faces.capacity() as u32..self.faces.capacity() as u32;
        range.filter_map(|i| Some((FaceId(i), self.get_face(FaceId(i))?)))
    }
}

#[cfg(test)]
mod tests {
    use crate::boolean::subtract;
    use crate::math::{Frame, vec::vec3};
    use crate::primitives::{block, cylinder};

    #[test]
    fn new_faces_are_those_of_the_tool() {
        let at = |x| Frame::WORLD.at(vec3(x, 5.0, 0.0));
        let plate = block(&Frame::WORLD, vec3(40.0, 10.0, 5.0));
        let once = subtract(&plate, &cylinder(&at(10.0), 2.0, 5.0)).unwrap();
        let twice = subtract(&once, &cylinder(&at(20.0), 3.0, 5.0)).unwrap();
        assert_eq!(once.faces_since(&once).count(), 0);
        assert_eq!(twice.faces_since(&once).count(), 1);
        assert_eq!(twice.faces_since(&plate).count(), 2);
        for (id, f) in twice.faces_since(&plate) {
            assert!(plate.get_face(id).is_none() && !f.sense);
        }
    }
}
