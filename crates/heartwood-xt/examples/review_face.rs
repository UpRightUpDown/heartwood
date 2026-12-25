//! Prints the nodes that a node leads to, some levels deep, without the lists around it.
use heartwood_xt::file::{File, Node};
fn show(n: Node, depth: usize, most: usize) {
    let v: Vec<String> = n
        .fields()
        .filter(|(k, v)| {
            !matches!(
                *k,
                "node_id"
                    | "attributes"
                    | "owner"
                    | "previous"
                    | "geometric_owner"
                    | "next_on_surface"
                    | "previous_on_surface"
                    | "next_on_curve"
                    | "previous_on_curve"
                    | "next_front"
                    | "previous_front"
                    | "next_at_vx"
            ) && !v.iter().all(|x| x.is_nan() || *x == 0.0)
        })
        .map(|(k, v)| {
            let v: Vec<String> = v
                .iter()
                .take(12)
                .map(
                    |x| if k == "sense" { format!("{}", *x as u8 as char) } else { format!("{x}") },
                )
                .collect();
            format!("{k}={}", v.join(","))
        })
        .collect();
    println!("{}{} {}", "  ".repeat(depth), n.label(), v.join(" "));
    if depth >= most {
        return;
    }
    for k in [
        "surface",
        "curve",
        "basis_curve",
        "b_curve",
        "spine",
        "chart",
        "start",
        "end",
        "nurbs",
        "section",
        "profile",
        "point",
    ] {
        for i in n.list(k) {
            if let Some(x) = n.file().get(*i as u32).filter(|_| n.kind() != 12) {
                show(x, depth + 1, most);
            }
        }
    }
    if n.kind() == 14 {
        let mut l = n.follow("loop");
        while let Some(x) = l {
            show(x, depth + 1, 0);
            let first = x.follow("fin").unwrap();
            let mut f = first;
            loop {
                show(f, depth + 2, most);
                if let Some(e) = f.follow("edge") {
                    show(e, depth + 3, most)
                }
                if let Some(e) = f.follow("vertex") {
                    show(e, depth + 3, most)
                }
                f = f.follow("forward").unwrap();
                if f.index() == first.index() {
                    break;
                }
            }
            l = x.follow("next");
        }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let data = std::fs::read(&a[0]).unwrap();
    let f = File::parse(&data).unwrap();
    let most = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(9);
    match a[1].parse() {
        Ok(i) => show(f.get(i).unwrap(), 0, most),
        Err(_) => {
            for n in f.nodes().filter(|n| n.name() == a[1]).take(most) {
                show(n, 0, 0);
            }
        }
    }
}
