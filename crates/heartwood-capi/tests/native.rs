//! Damaged files in Heartwood's own format.
//!
//! `HEARTWOOD_FUZZ=100000 cargo test -p heartwood-capi --test native` tries more.

use heartwood::audit::Rng;
use heartwood::boolean::subtract;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives;
use heartwood::save::Writer;
use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{file::*, measure::*};
use heartwood_capi::{hw_free, hw_last_error};
use std::ffi::CStr;
use std::mem::MaybeUninit;

fn last_error() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
}

/// Files of Heartwood with some damage give an error or a body that can be asked about.
#[test]
fn damaged_files_of_heartwood_never_crash() {
    fn number<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> (HwStatus, Handle<T>) {
        let mut slot = Handle::<T>::NULL;
        // SAFETY: the place outlives the call.
        (make(unsafe { OutHandle::new(&mut slot) }), slot)
    }
    let at = |x: f64| Frame::from_zx(vec3(x, 0.4, -1.0), vec3(0.1, 0.2, 1.0), Vec3::X);
    let plate = primitives::block(&Frame::WORLD, vec3(4.0, 3.0, 2.0));
    let drilled = subtract(&plate, &primitives::cylinder(&at(1.0), 0.5, 9.0)).unwrap();
    let ball = subtract(&drilled, &primitives::sphere(&at(3.0), 1.7)).unwrap();
    let free = heartwood::convert::to_nurbs(&drilled).unwrap();
    let mut writer = Writer::new();
    let mut file = writer.add(&drilled, "drilled");
    file.extend(writer.add_all([(&ball, "ball"), (&free, "free")]));
    // Where each part starts, to give it the right check value again.
    let first = 26 + u64::from_le_bytes(file[10..18].try_into().unwrap()) as usize;
    let rounds = std::env::var("HEARTWOOD_FUZZ").map_or(4000, |n| n.parse().unwrap());
    let mut rng = Rng::new(5);
    let (mut good, mut bad) = (0, 0);
    for _ in 0..rounds {
        let mut data = file.clone();
        let mut below = |n: usize| (rng.next_u64() % n as u64) as usize;
        for _ in 0..1 + below(3) {
            let i = 26 + below(data.len() - 26);
            data[i] =
                [below(256) as u8, data[i] ^ 1 << below(8), data[i].wrapping_add(1)][below(3)];
        }
        if below(9) > 0 {
            for start in [10, first] {
                let len = u64::from_le_bytes(data[start..start + 8].try_into().unwrap()) as usize;
                let end = (start + 16).saturating_add(len).min(data.len());
                let sum = data[start + 16..end].iter().fold(0xCBF2_9CE4_8422_2325, |h: u64, &b| {
                    (h ^ b as u64).wrapping_mul(0x100_0000_01B3)
                });
                data[start + 8..start + 16].copy_from_slice(&sum.to_le_bytes());
            }
        }
        // SAFETY: the bytes stay until the call is over.
        let list = unsafe { List::new(data.as_ptr()) };
        let (status, import) = number::<HwImport>(|o| hw_import_read(list, data.len(), o));
        if status != HW_OK {
            assert!(
                [HW_ERROR_DAMAGED, HW_ERROR_NOT_FOUND].contains(&status),
                "{status}: {}",
                last_error()
            );
            bad += 1;
            continue;
        }
        good += 1;
        let (mut bodies, mut warnings) = (0, 0);
        // SAFETY: places on the stack.
        let places = unsafe { (Out::new(&mut bodies), Out::new(&mut warnings)) };
        assert_eq!(hw_import_counts(import, places.0, places.1), HW_OK);
        for i in 0..bodies {
            // SAFETY: a null pointer.
            let no_name = unsafe { Out::new(std::ptr::null_mut()) };
            let (status, body) = number::<HwBody>(|o| hw_import_body(import, i, o, no_name));
            assert_eq!(status, HW_OK);
            let mut b = MaybeUninit::uninit();
            // SAFETY: a place on the stack.
            assert_eq!(hw_bounds(body, unsafe { Out::new(b.as_mut_ptr()) }), HW_OK);
            hw_free(Handle::from_number(body.number()));
        }
        hw_free(Handle::from_number(import.number()));
    }
    println!("{good} could be read, {bad} could not");
    assert!(good > rounds / 50 && bad > rounds / 4, "{good} {bad}");
}
