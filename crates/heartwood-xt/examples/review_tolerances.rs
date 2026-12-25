//! What tolerances do edges and vertices have in real files?
use heartwood_xt::file::File;
use std::collections::BTreeMap;
fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let mut n: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for path in list.lines().filter_map(|l| l.split('\t').next()) {
        let data = std::fs::read(path).unwrap_or_default();
        let Ok(f) = File::parse(&data) else { continue };
        for x in f.nodes().filter(|x| x.kind() == 40) {
            let same = x.int("chart_count") as usize * 3 == x.list("hvec").len();
            n.entry(format!("CHART with as many points as it says: {same}"))
                .or_insert((0, path.into()))
                .0 += 1;
        }
        for x in f.nodes().filter(|x| matches!(x.kind(), 14 | 16 | 18)) {
            let t = x.real("tolerance").map(|t| t * 1e3);
            let own = if x.kind() == 16 {
                if x.pointer("curve") != 0 { "with curve" } else { "without curve" }
            } else {
                ""
            };
            let t = t
                .map_or("none".into(), |t| format!("1e{:+} mm", t.abs().max(1e-12).log10().ceil()));
            let e = n.entry(format!("{} {own} {t}", x.name())).or_insert((0, path.into()));
            e.0 += 1;
        }
    }
    n.iter().for_each(|(k, n)| println!("{:9} {k}  {}", n.0, &n.1[11..]));
}
