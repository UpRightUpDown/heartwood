use crate::crossings::*; use crate::shape::*; use crate::big::*;
use heartwood::math::poly::*;
fn h(s:&str)->f64{ let (n,s)=if let Some(x)=s.strip_prefix('-'){(-1.0,x)}else{(1.0,s)}; let s=&s[2..]; let (m,e)=s.split_once('p').unwrap(); let (i,f)=m.split_once('.').unwrap_or((m,"")); let mut x=i.parse::<f64>().unwrap(); let mut k=1.0/16.0; for c in f.chars(){x+=k*c.to_digit(16).unwrap() as f64;k/=16.0;} n*x*2f64.powi(e.parse().unwrap()) }
pub fn sect(){
 let g:Vec<f64>=std::env::args().nth(4).unwrap().split(", ").map(h).collect();
 let (ka,kb):(usize,usize)=(std::env::args().nth(5).unwrap().parse().unwrap(),std::env::args().nth(6).unwrap().parse().unwrap());
 let (a,b)=(surface(ka,&g[..11]).unwrap(),surface(kb,&g[11..22]).unwrap());
 println!("{a:?}\n{b:?}\nregion {:?} half {}",&g[22..25],g[25]);
 let r=heartwood::math::Aabb{min:crate::maths::p3(&g[22..])-heartwood::math::Vec3::splat(g[25]),max:crate::maths::p3(&g[22..])+heartwood::math::Vec3::splat(g[25])};
 let x=heartwood::intersect::intersect_surfaces(&a,&b,&r,1e-7);
 match x { heartwood::intersect::SurfacePair::Meets{curves,singular}=>{ println!("singular {singular:?}"); for c in curves { match &c.curve { heartwood::geom::Curve::Section(s)=>{println!("section {} closed {} t {} {}",s.nodes.len(),s.closed,c.t0,c.t1); for n in s.nodes.iter().take(60){println!("   {:.6} {:?} d {:?} sin {:.2e} off {:.1e} {:.1e}",n.t,n.p,n.d,a.normal(n.p).cross(b.normal(n.p)).norm(),a.dist(n.p),b.dist(n.p));}}, o=>println!("{o:?} {} {}",c.t0,c.t1)}}}, o=>println!("{o:?}") }
 println!("{:?}", crate::sections::judge(ka,kb,&g));
 use heartwood::intersect::{surfaces as q, branches as br}; use br::Sweep;
 let (a,b)= if ka>kb {(b,a)} else {(a,b)};
 let c=r.center();
 for (a,b) in [(&a,&b),(&b,&a)] { 
   if !matches!(a,heartwood::geom::Surface::Cylinder{..}|heartwood::geom::Surface::Cone{..}) {continue}
   let Some(qq)=q::quadric(b) else {continue};
   let limit = 1e3 * (r.diagonal() + c.dist(a.frame().o) + 1.0);
   let o = match a { heartwood::geom::Surface::Cylinder { f, .. } => f.o + f.z * (c - f.o).dot(f.z), _ => a.apex().unwrap() };
   let ru=q::Rulings{a,b,o,q:qq,limit};
   println!("sweep of {}", if matches!(a,heartwood::geom::Surface::Cylinder{..}){"cylinder"}else{"cone"});
   let n = 11; let start=(0..n).map(|i| std::f64::consts::TAU * (i as f64 + 0.137) / n as f64).min_by(|a, b| ru.reach(*a).total_cmp(&ru.reach(*b))).unwrap();
   let mut t=Params::new(); heartwood::geom::curve::trig_turning_params(|u| ru.poly(u), 2, start, start+6.283185307179586, 0.0, &mut t);
   println!("  start {start} reach {:e} poles {:?}",ru.reach(start),ru.poles());
   for x in &t { let (aa,bb,cc)=ru.coeffs(*x); println!("   turn {x} reach {:e} poly {:e} abc {aa:e} {bb:e} {cc:e} roots {:?} {:?}",ru.reach(*x),ru.poly(*x),ru.root(*x,1),ru.root(*x,-1)); }
   println!("  zeros {:?}", zeros(|u|ru.reach(u),start,start+6.283185307179586,&t,1e-7));
   let bs=br::stretches(&ru,&r,1e-7); for k in &bs.curves { println!("  stretch {} points closed {} from {:?} to {:?}",k.points.len(),k.closed,k.points[0],k.points.last().unwrap()); }
 }
}
pub fn run(){
 let g:Vec<f64>=std::env::args().nth(4).unwrap().split(", ").map(h).collect();
 let (sf,cv)=(std::env::args().nth(5).unwrap().parse().unwrap(),std::env::args().nth(6).unwrap().parse().unwrap());
 let (s,c,t0,t1)=pair(sf,cv,&g).unwrap();
 println!("{s:?}\n{c:?}\n{t0} {t1}");
 let e=Exact::new(&s);
 for (t,z) in events(&e,&c,t0,t1){ println!("  {z} {} g={:e} kernel {:e}",t.f(),e.dist(&curve_at(&c,&t)).f(), s.dist(c.eval(t.f()))); }
 let tp=c.turning_params(|p|s.implicit(p),s.implicit_degree(),t0,t1,1e-13);
 println!("turn {tp:?}");
 let mut n=0; 
 let f=|t:f64| s.dist(c.eval(t));
 if tp.len()>0 { let (a,b)=(tp[0],t1); let cnt=std::cell::RefCell::new(vec![]); let x=find_root(|t|{let y=f(t);cnt.borrow_mut().push((t,y));y},a,f(a),b,f(b)); println!("root {x} g {:e}",f(x)); for k in cnt.borrow().iter(){n+=1;println!("   {n} {} {:e}",k.0,k.1);} }
}
