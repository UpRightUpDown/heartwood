# heartwood-io

What the command line and the C interface of Heartwood have in common: file
formats by name, meshes with a limit on their size, and several meshes in one
file.

```rust
use heartwood::{math::Frame, mesh::MeshOptions, primitives};
use heartwood_io::{Format, mesh, write_meshes};

let ball = primitives::sphere(&Frame::WORLD, 5.0);
let ball = mesh(&ball, &MeshOptions::default()).unwrap();
let mut file = Vec::new();
write_meshes(Format::from_path("ball.stl".as_ref()).unwrap(), &[ball], &mut file).unwrap();
assert_eq!(file.len() % 50, 84 % 50);
```
