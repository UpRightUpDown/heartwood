use super::nurbs::NurbsCurve;
use super::{Free, SectionCurve};
use crate::math::Transform;
use std::collections::HashMap;
use std::sync::Arc;

/// Moves the curves and surfaces of one model.
///
/// The faces of a free-form surface and all the curves on it share the surface.
/// Whatever goes through one mover shares it afterwards as well, instead of each
/// getting a copy of its own.
pub(crate) struct Mover<'a> {
    pub t: &'a Transform,
    pub free: Shared<Free>,
    pub sections: Shared<SectionCurve>,
    pub curves: Shared<NurbsCurve>,
}

impl<'a> Mover<'a> {
    pub fn new(t: &'a Transform) -> Mover<'a> {
        Mover { t, free: Shared::new(), sections: Shared::new(), curves: Shared::new() }
    }
}

/// The new version of each shared part, by where the old one lives. It holds on
/// to the old ones, so no address is used twice.
pub(crate) struct Shared<T>(HashMap<*const T, [Arc<T>; 2]>);

impl<T> Shared<T> {
    fn new() -> Shared<T> {
        Shared(HashMap::new())
    }
    pub fn find(&self, old: &Arc<T>) -> Option<Arc<T>> {
        self.0.get(&Arc::as_ptr(old)).map(|x| x[1].clone())
    }
    pub fn keep(&mut self, old: &Arc<T>, new: T) -> Arc<T> {
        let new = Arc::new(new);
        self.0.insert(Arc::as_ptr(old), [old.clone(), new.clone()]);
        new
    }
}
