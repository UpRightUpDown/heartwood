//! Which senses do shapes have that others refer to, in real files?
use heartwood_xt::file::File;
use std::collections::BTreeMap;
fn main() {
    let mut n: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    for path in list.lines().filter_map(|l| l.split('\t').next()) {
        let data = std::fs::read(path).unwrap_or_default();
        let Ok(f) = File::parse(&data) else { continue };
        for x in f.nodes() {
            for k in ["basis_curve", "section", "profile", "b_curve", "spine"] {
                let Some(y) = x.follow(k).filter(|_| x.has(k)) else { continue };
                let up = match (x.real("parm_1"), x.real("parm_2")) {
                    (Some(a), Some(b)) => {
                        if a < b {
                            "rising"
                        } else {
                            "falling"
                        }
                    }
                    _ => "",
                };
                let key = format!(
                    "{} {} -> {} {} {up}",
                    x.name(),
                    x.letter("sense") as char,
                    y.name(),
                    y.letter("sense") as char
                );
                let e = n.entry(key).or_insert((0, String::new()));
                e.0 += 1;
                if e.1.is_empty() {
                    e.1 = format!("{} {}", x.label(), &path[path.len().saturating_sub(50)..]);
                }
            }
            if x.kind() == 126 && (x.logical("u_periodic") || x.logical("v_periodic"))
                || x.kind() == 136 && x.logical("periodic")
            {
                n.entry(format!("periodic {}", x.name())).or_insert((0, path.into())).0 += 1;
            }
            if x.kind() == 41 {
                let k =
                    format!("limit {}{}", x.letter("type") as char, x.letter("term_use") as char);
                n.entry(k).or_insert((0, path.into())).0 += 1;
            }
            if x.kind() == 56 {
                let k = format!(
                    "blend {} range {:?} {:?}",
                    x.letter("blend_type") as char,
                    x.list("range").iter().map(|r| r.signum()).collect::<Vec<_>>(),
                    x.need_kind()
                );
                n.entry(k).or_insert((0, path.into())).0 += 1;
            }
        }
    }
    n.iter().for_each(|(k, n)| println!("{:8} {k}   {}", n.0, n.1));
}
trait K {
    fn need_kind(&self) -> Vec<String>;
}
impl K for heartwood_xt::file::Node<'_> {
    fn need_kind(&self) -> Vec<String> {
        vec![self.follow("spine").map_or(String::new(), |s| s.name().to_string())]
    }
}
