fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    for p in list.lines() {
        let Ok(text) = std::fs::read(p) else { continue };
        let name = p.rsplit("scratchpad/").next().unwrap();
        let t = std::time::Instant::now();
        match heartwood_step::read_assembly(&text, &Default::default()) {
            Ok((a, r)) => {
                let shells: Vec<usize> = a.solids.iter().map(|s| s.body.shells().len()).collect();
                let many = shells.iter().filter(|n| **n > 1).count();
                println!("{name} solids {} many {many} most {}", a.solids.len(), shells.iter().max().unwrap_or(&0));
                let mut w: Vec<String> = r.iter().map(|w| w.to_string()).collect();
                w.sort();
                for w in w { println!("{name}   {w}"); }
            }
            Err(e) => println!("{name} ERROR {e}"),
        }
        if std::env::var("TIME").is_ok() { println!("{name} TIME {:.0} ms", t.elapsed().as_secs_f64() * 1e3); }
    }
}
