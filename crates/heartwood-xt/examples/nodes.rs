//! Shows the nodes of Parasolid files: how many of each type, or with `-v` every
//! node with its fields.
//!
//! `cargo run --release -p heartwood-xt --example nodes [-v] file.x_t ...`

use heartwood_xt::file::File;
use std::collections::BTreeMap;

fn main() {
    let (mut all, mut read) = (0, 0);
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let verbose = args.first().is_some_and(|a| a == "-v");
    if verbose {
        args.remove(0);
    }
    for path in &args {
        all += 1;
        let data = std::fs::read(path).unwrap_or_default();
        let file = match File::parse(&data) {
            Ok(f) => f,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        read += 1;
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for n in file.nodes() {
            *count.entry(n.name()).or_default() += 1;
            if verbose {
                println!("{} {:?}", n.label(), n.fields().collect::<Vec<_>>());
            }
        }
        if args.len() < 4 {
            println!("{path}: {} {count:?}", file.schema);
        }
    }
    println!("{read} of {all} files parsed");
}
