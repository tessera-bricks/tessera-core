![Tessera Core](docs/banner.jpg)

# tessera-core

LDraw models in Rust: read, edit, measure, snap and export. No GPU, no UI.

`tessera-core` is the base of the **Tessera** suite (brick model viewer and editor). It builds natively and for `wasm32-unknown-unknown`, and depends only on `serde_json` and `glam`.

- **Read** LDraw and MPD files, with a library on disk or in memory.
- **Build** instanced models and part geometry: studs, textures, normals.
- **Edit** models and parts with undo/redo, build steps and a model checker.
- **Place** parts: rotation about any axis, constrained moves, snapping on studs, holes, corners and edges.
- **Export** glTF, OBJ, bills of materials and part lists.

## Quick start

```toml
[dependencies]
tessera-core = { path = "../tessera-core/crates/tessera-core" }
```

```rust
use tessera_core::{bom, build_model_from_text, FileResolver, MemSource};

// `DirSource::new("path/to/ldraw")` reads a library from disk instead
let mut library = FileResolver::new(MemSource::new());
let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
let model = build_model_from_text(&mut library, text, Default::default())?;

assert_eq!((model.piece_count(), model.step_count), (2, 2));
assert_eq!(bom(&model)[0].count, 2);
# Ok::<(), String>(())
```

## Documentation

The same pages are published, with the rest of the documentation, at <https://tessera-bricks.github.io/docs/developer/core/>.

| Guide | Contents |
|---|---|
| [Architecture](docs/ARCHITECTURE.md) | Modules, data flow, design rules |
| [Loading](docs/LOADING.md) | Library sources, models, geometry |
| [Coordinates](docs/COORDINATES.md) | Units, frames, rotations and moves |
| [Anchors](docs/ANCHORS.md) | Snapping, alignment, Technic connectors |
| [Editing](docs/EDITING.md) | Documents, undo/redo, steps, checks, part editing |
| [Export](docs/EXPORT.md) | glTF, OBJ, bills of materials |
| [Catalogues](docs/CATALOG.md) | Part, colour and element numbers; stock lists |
| [LDraw rules](docs/LDRAW_RULES.md) | The specification rules and what is checked |

API reference: `cargo doc --no-deps --open`.

## Development

```sh
cargo test --workspace                        # includes the examples of this file and of docs/
cargo clippy --all-targets
cargo check --target wasm32-unknown-unknown
```

| Variable | Effect |
|---|---|
| `LDRAWDIR` | LDraw library used by the tests that need real parts |
| `TESSERA_LEGO_DIR` | Folder of sample models used by some tests |
| `TESSERA_REQUIRE_LDRAW=1` | Fail instead of skipping when those are missing |

Every part of the library can be built as a stress test:

```sh
cargo test --release --test geometry -- --ignored --nocapture
```

## Place in the suite

```text
tessera-core  ←  tessera-engine  ←  tessera-studio
```

`tessera-core` depends on no other Tessera project. `scripts/check-all.sh`, at the root of the working folder, checks all three.

## License

Copyright 2026 Tessera. Licensed under the [Apache License 2.0](LICENSE). Any redistribution, of all or part of the code, must keep the copyright and the [NOTICE](NOTICE) file.

## Trademarks

LEGO® is a trademark of the LEGO Group, which does not sponsor, authorise or endorse this project. LDraw™ is a trademark owned and licensed by the Jessiman Estate. The LDraw parts library is not part of this repository.
