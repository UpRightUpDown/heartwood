//! Reading files in Heartwood's own format, with check values that fit.

use crate::findings::{note, report, watch};
use crate::step::mesh_closes;
use heartwood::audit::Rng;
use heartwood::boolean::subtract;
use heartwood::mass::volume;
use heartwood::math::vec::vec3;
use heartwood::primitives::block_between;
use heartwood::save::{MAGIC, Writer, read};
use heartwood::topo::{Body, check};

const HEAD: usize = MAGIC.len() + 2;

/// The check value of a part, as the format describes it (FNV-1a).
fn check_value(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

/// The same file with a right start, lengths and check values, so that a change
/// reaches the code behind them.
pub fn seal(data: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend(1u16.to_le_bytes());
    let mut left = data.get(HEAD..).unwrap_or(&[]);
    while left.len() > 16 {
        let len = u64::from_le_bytes(left[..8].try_into().unwrap());
        let most = left.len() - 16;
        let len = usize::try_from(len).map_or(most, |n| n.min(most));
        let part = &left[16..16 + len];
        out.extend((len as u64).to_le_bytes());
        out.extend(check_value(part).to_le_bytes());
        out.extend(part);
        left = &left[16 + len..];
    }
    out
}

pub fn run(raw: &[u8]) {
    // The file as it is reaches what is in front of the check values.
    watch(raw, "read a raw file", || read(raw).map(|s| s.end()));
    let file = seal(raw);
    let data = &file[..];
    let Some(Ok(saved)) = watch(data, "read a file", || read(data)) else { return };
    for i in 0..saved.len().min(6) {
        let Some(Ok(b)) = watch(data, "a body of a file", || saved.body(i)) else { continue };
        watch(data, "the name of a body", || saved.name(i).len());
        let Some(sound) = watch(data, "check a body of a file", || check(&b, 1e-6)) else {
            continue;
        };
        if sound.is_ok() && b.face_count() <= 60 {
            body(data, &b);
        }
    }
    // Going on with a file gives a file that can be read.
    let block = block_between(vec3(0.0, 0.0, 0.0), vec3(1.0, 1.0, 1.0));
    let longer = watch(data, "add to a file", || {
        let mut out = data[..saved.end()].to_vec();
        out.extend(saved.writer().add(&block, "more"));
        out
    });
    if let Some(longer) = longer {
        match watch(data, "read a longer file", || read(&longer)) {
            Some(Ok(s)) if s.len() == saved.len() + 1 && s.end() == longer.len() => {
                let same = s
                    .body(s.len() - 1)
                    .is_ok_and(|b| b.face_count() == 6 && check(&b, 1e-9).is_ok());
                if !same {
                    report(data, "native a body added to a file is not the same", "");
                }
            }
            Some(other) => {
                let text = format!("{:?}", other.map(|s| (s.len(), s.end(), longer.len())));
                report(data, "native a file that was added to cannot be read", &text);
            }
            None => {}
        }
    }
}

/// What a caller does with a body that passed the check.
fn body(data: &[u8], b: &Body) {
    let near = b.bbox().max_abs() <= heartwood::REACH;
    let volume_ = watch(data, "mass of a body of a file", || volume(b));
    if near {
        if let Some(false) = mesh_closes(data, "mesh a body of a file", b) {
            note(data, "native mesh is open", "");
        }
        let size = b.bbox().size();
        let tool = block_between(b.bbox().min, b.bbox().min + size * 0.5 + vec3(1.0, 1.0, 1.0));
        if let Some(Ok(c)) = watch(data, "cut a body of a file", || subtract(b, &tool))
            && let Some(Err(e)) = watch(data, "check a cut body of a file", || check(&c, 1e-6))
        {
            note(data, "native a cut body of a file is invalid", &e.to_string());
        }
    }
    // Saved and read again it is the same.
    let again = watch(data, "save a body of a file", || {
        let bytes = Writer::new().add(b, "again");
        let back = read(&bytes).ok()?.body(0).ok()?;
        Some((Writer::new().add(&back, "again") == bytes, volume(&back)))
    });
    match again {
        Some(None) => report(data, "native cannot read what it wrote", ""),
        Some(Some((same, v)))
            if !same || volume_.is_some_and(|w| w.to_bits() != v.to_bits() && !w.is_nan()) =>
        {
            report(data, "native a saved body is not the same", &format!("{volume_:?} {v}"));
        }
        _ => {}
    }
}

/// Changes a number or a few bytes behind the check values. Numbers in full are a
/// zero byte and then eight more.
pub fn mutate(data: &[u8], seed: u64) -> Option<Vec<u8>> {
    let mut r = Rng::new(seed);
    let mut below = |n: usize| (r.next_u64() % n.max(1) as u64) as usize;
    let from = HEAD + 16;
    if data.len() < from + 12 {
        return None;
    }
    let mut out = data.to_vec();
    let grow = |out: &mut Vec<u8>, by: isize| {
        // The first part gets the bytes that come or go.
        let len = u64::from_le_bytes(out[HEAD..HEAD + 8].try_into().unwrap());
        out[HEAD..HEAD + 8].copy_from_slice(&len.saturating_add_signed(by as i64).to_le_bytes());
    };
    let at = from + below(out.len() - from);
    match below(6) {
        0..=2 => {
            let plausible = |i: usize| {
                let x = f64::from_le_bytes(out[i + 1..i + 9].try_into().unwrap());
                out[i] == 0 && x.is_finite() && (1e-9..1e9).contains(&x.abs())
            };
            let i = (at..out.len() - 9).chain(from..out.len() - 9).find(|&i| plausible(i))?;
            let x = f64::from_le_bytes(out[i + 1..i + 9].try_into().unwrap());
            let all = [
                -x,
                0.0,
                1.0,
                x + 1e-7,
                x - 1e-6,
                x + 1.0,
                2.0 * x,
                0.5 * x,
                1e-7,
                1e-9,
                1e7,
                1e300,
                5e-324,
                x + 1e-3,
                1e15,
                f64::NAN,
            ];
            out[i + 1..i + 9].copy_from_slice(&all[below(all.len())].to_le_bytes());
        }
        3 => out[at] = out[at].wrapping_add([1, 2, 4, 128, 255, 254][below(6)]),
        4 => {
            out.remove(at);
            grow(&mut out, -1);
        }
        _ => {
            let n = 1 + below(12).min(out.len() - at - 1);
            let copy = out[at..at + n].to_vec();
            let to = from + below(out.len() - from);
            out.splice(to..to, copy);
            grow(&mut out, n as isize);
        }
    }
    Some(seal(&out))
}
