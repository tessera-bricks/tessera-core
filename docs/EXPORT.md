# Export

## glTF and OBJ

```rust
use tessera_core::{build_model_from_text, export_glb, export_obj, FileResolver, GeometryBuilder, MemSource};

let library = MemSource::new();
library.add("parts/tri.dat", "3 16 0 0 0 20 0 0 0 0 20\n");
let mut resolver = FileResolver::new(library);
let model = build_model_from_text(&mut resolver, "1 4 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat\n", Default::default())?;
let mut builder = GeometryBuilder::new(resolver, Default::default());

let glb = export_glb(&mut builder, &Default::default(), &model)?;
assert_eq!(&glb[..4], b"glTF");

let (obj, mtl) = export_obj(&mut builder, &Default::default(), &model, "model.mtl")?;
assert!(obj.contains("mtllib model.mtl") && mtl.contains("newmtl"));
# Ok::<(), String>(())
```

Both write **metres, Y up**.

| | glTF (`.glb`) | OBJ + MTL |
|---|---|---|
| Structure | One node per part, grouped by sub-model; `extras` carry part, colour, step, id | One object per part |
| Geometry | Shared between instances | Written for each part |
| Materials | PBR following the LDraw finish | Colour and opacity |
| Normals | Flat | Left to the viewer |

An `.mtl` file is the material library that goes with an `.obj`: the OBJ names a material per face, the MTL says what it looks like.

Edge lines and texture images are not exported. A part with an image from the library is written with the polygons it provides for programs without textures. A sheared or flattened placement gets a mesh of its own in glTF, which only allows translation, rotation and scale on a node.

## Bills of materials

```rust
use tessera_core::{bom, bom_csv, build_model_from_text, FileResolver, MemSource};

let mut resolver = FileResolver::new(MemSource::new());
let line = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
let model = build_model_from_text(&mut resolver, &line.repeat(3), Default::default())?;

assert!(bom_csv(&bom(&model), &Default::default()).contains("3001.dat,4,"));
# Ok::<(), String>(())
```

`bom_csv_with` also lists substituted parts. The `notice` module gives the same per building step, with sub-assemblies, chapters and page layout data.

For lists in the format of other tools, see [Catalogues](CATALOG.md).
