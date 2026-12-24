# Loading models and parts

## Sources

A `Source` reads library files by their path in the library (`parts/3001.dat`, `p/stud.dat`).

| Source | Use |
|---|---|
| `DirSource` | A library folder on disk. Paths cannot leave it. |
| `MemSource` | Files held in memory; reports what it is missing (browser). |
| Your own | Implement `Source::read`, and `read_bytes` if you have texture images. |

A `FileResolver` sits on top: sections of the model itself win over the library, which is searched in `parts`, `p`, then `models`. Results are cached, misses included.

## A model

```rust
use tessera_core::{build_model_from_text, FileResolver, MemSource};

let mut resolver = FileResolver::new(MemSource::new());
let text = "0 FILE main.ldr\n\
1 4 0 0 0 1 0 0 0 1 0 0 0 1 wheel.ldr\n\
1 4 40 0 0 1 0 0 0 1 0 0 0 1 wheel.ldr\n\
0 FILE wheel.ldr\n\
1 16 0 0 0 1 0 0 0 1 0 0 0 1 3641.dat\n";
let model = build_model_from_text(&mut resolver, text, Default::default())?;

assert_eq!(model.instances.len(), 2);
assert_eq!(model.nodes.len(), 3); // the main file and two placements of the sub-model
assert_eq!(model.instances[0].color, 4); // colour 16 takes the colour of the reference
# Ok::<(), String>(())
```

A reference to a `.dat` is a part; anything else is a sub-model and is expanded. `model.groups` gathers instances by (part, colour, mirrored) for instanced drawing.

## Geometry

```rust
use tessera_core::{FileResolver, GeometryBuilder, MemSource};

let library = MemSource::new();
library.add("parts/tile.dat", "0 BFC CERTIFY CCW\n4 16 -10 0 -10 10 0 -10 10 0 10 -10 0 10\n");
let mut builder = GeometryBuilder::new(FileResolver::new(library), Default::default());
let part = builder.build("tile.dat")?;

assert_eq!(part.faces[0].positions.len(), 2 * 9); // a quad is two triangles
assert!(!part.faces[0].double_sided);
# Ok::<(), String>(())
```

`PartGeometry` is in LDraw space, in LDU. Colour 16 means "the colour of the instance" and 24 its edge colour. Studs and underside tubes are reported with their positions. Planar `!TEXMAP` textures give image coordinates, with images from the model (`!DATA`) or from the library (`parts/textures`).

`compute_smooth_normals` (module `normals`) rounds curved surfaces while keeping hard edges.

## In the browser

Files cannot be read synchronously there. `try_load` returns the names it needs; fetch them, add them, and try again.

```rust
use tessera_core::{try_load, MemSource};

let library = MemSource::new();
let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
let needed = try_load(&library, &Default::default(), text).err().unwrap();
assert_eq!(needed, ["3001.dat"]);

// fetch it from parts/, p/ or models/ (or `mark_absent` it), then:
library.add("parts/3001.dat", "3 16 0 0 0 20 0 0 0 0 20\n");
assert!(try_load(&library, &Default::default(), text).is_ok());
```

Library textures are not fetched this way yet: in memory, a textured part is drawn with its fallback polygons.

## Limits

- Cylindrical and spherical `!TEXMAP` are not supported.
- BFC certification is judged file by file, not inherited from the caller.
- `!COLOUR` lines inside a model are ignored; colours come from `LDConfig.ldr` (`parse_ldconfig`).
- Library files that are not UTF-8 lose their accented characters.
