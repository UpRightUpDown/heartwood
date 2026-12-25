//! Measures the numerical functions of the kernel against 256-bit numbers.
//!
//!     accuracy GROUP [SECONDS [NAME [parts]]]
//!
//! runs one group. Every function gets the given number of seconds, 8 if none is
//! given, and only functions whose name holds NAME are run. With `parts` the sizes stay those
//! of ordinary parts.

mod big;
mod crossings;
mod debug;
mod maths;
mod meshes;
mod search;
mod sections;
mod shape;
mod solids;
mod splines;
mod study;
mod surfaces;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let Some(s) = a.get(1) {
        *search::SECONDS.lock().unwrap() = s.parse().expect("seconds");
    }
    if let Some(s) = a.get(2) {
        *search::ONLY.lock().unwrap() = s.clone();
    }
    let parts = a.get(3).is_some_and(|s| s == "parts");
    search::PARTS.store(parts, std::sync::atomic::Ordering::Relaxed);
    // Panics are counted, not printed.
    std::panic::set_hook(Box::new(|_| {}));
    let groups: [(&str, fn()); 27] = [
        ("elementary", maths::elementary),
        ("vectors", maths::vectors),
        ("polynomials", maths::polynomials),
        ("surfaces", surfaces::run),
        ("crossings", crossings::run),
        ("quadrics", crossings::quadrics),
        ("curves", crossings::curves),
        ("sections", sections::run),
        ("boxes", sections::boxes),
        ("splines", splines::run),
        ("solids", solids::run),
        ("masses", solids::masses),
        ("trees", meshes::trees),
        ("meshes", meshes::meshes),
        ("sheets", meshes::sheets),
        ("debug", debug::run),
        ("dsect", debug::sect),
        ("dspl", debug::spl),
        ("dcase", debug::cas),
        ("wrong", debug::wrong),
        ("boxed", debug::boxed),
        ("slit", study::slit),
        ("nearly", study::nearly),
        ("refused", study::refused),
        ("pinched", study::pinched),
        ("touching", study::touching),
        ("parallel", study::parallel),
    ];
    let name = a.first().map_or("", |s| s.as_str());
    match groups.iter().find(|g| g.0 == name) {
        Some(g) => g.1(),
        None => println!("groups: {}", groups.map(|g| g.0).join(", ")),
    }
}
