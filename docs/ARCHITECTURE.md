# Architecture

`tessera-core` is a single crate. It holds everything about LDraw data that does not need a GPU or a user interface.

## Data flow

```text
text ──parse──> LDrawFile ──┬── model ────> ModelData      placed parts, steps, sub-models
                            └── geometry ─> PartGeometry   triangles, edges, studs of one part
        ▲
   FileResolver <── Source (folder, memory, your own)

text ──edit::Document──> edit ──to_text──> text            untouched lines are kept as they were
```

Two views of a file exist on purpose:

- `ModelData` is what is **drawn**: everything expanded and grouped for instanced rendering.
- `edit::Document` is what is **edited**: the lines of the file, so that saving changes only what was edited.

## Modules

| Area | Modules | Role |
|---|---|---|
| LDraw files | `parse`, `types`, `colors` | Lines, MPD sections, embedded data, the colour table |
| Library | `resolver`, `memsource` | Finding and caching sub-files and textures |
| Shapes | `geometry`, `normals`, `solid`, `connect` | Part meshes, the room a part takes, Technic connectors |
| Models | `model`, `notice`, `bom` | Instances, building steps and pages, bills of materials |
| Editing | `edit`, `partedit`, `history` | Model and part editors, checks, undo/redo |
| Placing | `math`, `transform`, `anchor`, `align`, `pick` | Matrices, rotations, snapping, alignment, ray picking |
| Catalogues | `catalog`, `elements`, `stock`, `stock_import` | Numbers across catalogues, part stocks |
| Export | `gltf`, `obj` | 3D files |

`edit` is split by topic (`document`, `files`, `groups`, `steps`, `world`, `bounds`, `place`, `header`, `lint`, `fit`, `technic`) and re-exports its public items, so callers use `tessera_core::edit::…`.

## Rules

- **No GPU, no UI, no network.** Files come in through a [`Source`](LOADING.md); the crate downloads nothing.
- **Builds for the browser.** Nothing may require threads or a file system outside `DirSource`.
- **Never lose what was not edited.** Unknown lines, comments, line endings (LF or CRLF) and embedded data survive a save.
- **Bad input is not fatal.** A line that cannot be read is left out; a sub-model that places itself is not walked twice.
- **LDraw coordinates everywhere** unless a [frame](COORDINATES.md) says otherwise.
