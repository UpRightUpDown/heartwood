use std::time::Instant;
fn main() {
    for p in std::env::args().skip(1) {
        let t = std::fs::read(&p).unwrap();
        let mut best = f64::INFINITY;
        for _ in 0..60 {
            let s = Instant::now();
            std::hint::black_box(heartwood_step::read(&t).unwrap());
            best = best.min(s.elapsed().as_secs_f64());
        }
        println!("{:.3} ms {}", best * 1e3, p.rsplit(['/', '\\']).next().unwrap());
    }
}
