# Editing

## Documents and history

`edit::Document` holds the lines of a model. Edited lines are rewritten; every other line is saved as it was read. `edit::Editor` is a `History<Document>` with undo and redo.

```rust
use tessera_core::edit::{identity_at, Document, Editor};

let mut editor = Editor::new(Document::from_text("0 My model\n"));
let id = editor.edit(|d| d.add("3001.dat", 4, identity_at(0.0, -24.0, 0.0)));
editor.edit(|d| d.set_color(id, 14));

assert_eq!(editor.doc.to_text(), "0 My model\n1 14 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n");
assert!(editor.undo() && editor.undo());
assert!(editor.doc.is_empty());
```

For a drag, call `checkpoint` once, change `doc` freely, and `cancel_checkpoint` if nothing moved.

| Task | Methods |
|---|---|
| Parts | `add`, `remove`, `set_matrix`, `set_color`, `set_part` |
| MPD files | `file_names`, `set_active`, `rename_file`, `remove_unused_files` |
| Sub-models | `group`, `move_into`, `add_file` (including linked mirrors) |
| Build steps | `step_count`, `step_of`, `split_step_after`, `merge_step_with_next`, `set_step` |
| Model as built | `world_parts`, `instances_of` |
| Header and lines | `header`, `set_header`, `file_lines_of`, `delete_line`, `insert_line` |

## Checking a model

`edit::check(&document, &env)` returns issues with a code, a severity, the line, and a `Fix` when there is a safe one (`Document::apply_fix`). The environment says what the checker may use; the optional entries turn on more checks.

```rust
use tessera_core::edit::{check, CheckEnv, Document};

let env = CheckEnv {
    part_exists: &|name| name == "3001.dat",
    color_known: &|code| code < 500,
    official_colors: None,
    nearest_color: None,
    part_info: None,
    part_connectors: None,
};
let model = Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 nothing.dat\n");
assert!(check(&model, &env).iter().any(|issue| issue.code == "missing_ref"));
```

| Group | Codes |
|---|---|
| Lines | `bad_line`, `missing_ref`, `cycle`, `unplaced`, `empty_step`, `degenerate`, `mirror_no_bfc`, `rounding_noise` |
| Header | `header_incomplete`, `name_differs` |
| Colours | `unknown_color`, `color_not_official` |
| Grid | `off_grid` |
| With `part_info` | `overlap`, `stud_offset`, `not_seated`, `floating` |
| With `part_connectors` | `pin_in_cross`, `axle_turned`, `hole_offset` |

The fit checks use boxes and columns, and skip parts that are not turned by quarter turns: each finding is a hint to look at, not a verdict.

## Editing a part

`partedit::PartDoc` edits a `.dat`: lines, triangles, quads, conditional lines and references. `PartEditor` adds the history.

```rust
use tessera_core::partedit::PartDoc;

let mut part = PartDoc::from_text("0 Test\n4 16 0 0 0 10 0 0 10 0 10 0 0 10\n");
let quad = part.prims().next().unwrap().0;
assert!(part.split_quad(quad).is_some());
assert_eq!(part.len(), 2);
```

`validate` and `validate_header` report degenerate or non-planar shapes and missing header lines.
