# Catalogues and part stocks

Each catalogue numbers parts and colours its own way. `Catalog` converts between them using [Rebrickable's database files](https://rebrickable.com/downloads/). The crate reads their text; **it downloads nothing**, and you must follow Rebrickable's terms when you fetch them.

| File | Gives |
|---|---|
| `elements.csv` | LEGO element number ↔ part and colour; official colours of a part |
| `color_mappings.csv` | Colour numbers: Rebrickable, LDraw, BrickLink |
| `part_mappings.csv` | Part numbers: Rebrickable, LDraw, BrickLink |
| `part_relationships.csv` | Mould variants of a part |

```rust
use tessera_core::Catalog;

let parts = "part_num,ext_system,ext_id,is_export_id,is_import_id\n3068bpr0489,LD,3068bp1g,True,True\n";
let catalog = Catalog::from_texts(None, None, Some(parts));

assert_eq!(catalog.ldraw_part("3068bpr0489"), "3068bp1g");
assert_eq!(catalog.rebrickable_part("3068bp1g"), "3068bpr0489");
assert_eq!(catalog.ldraw_part("3001"), "3001"); // no row: the number stays
```

Any file may be missing. When several lines match, the one Rebrickable marks as preferred wins, then the one that keeps the number.

## Importing and exporting lists

`stock_import::detect` recognises a list, `convert` turns it into the stock CSV, and `export` writes one.

| Format | Import | Export | Needs |
|---|---|---|---|
| Stock CSV | yes | | |
| Rebrickable CSV | yes | yes | |
| LDCad parts bin | yes | yes | |
| LEGO Pick-a-Brick CSV | yes | yes | `elements.csv` |
| BrickStore `.bsx` | yes | yes | `color_mappings.csv` |
| BrickLink XML | not yet | yes | `color_mappings.csv` |
| HTML table | | yes | |

```rust
use tessera_core::parse_stock;
use tessera_core::stock_import::{convert, detect, Format, Maps};

let list = "Part,Color,Quantity,Is Spare\n3001,4,2,False\n";
assert_eq!(detect("parts.csv", list), Format::Rebrickable);
let converted = convert(Format::Rebrickable, list, &Maps::default())?;
assert!(converted.colors_unconverted); // no colour table was given
assert_eq!(parse_stock(&converted.csv).unwrap()[0].part, "3001.dat");
# Ok::<(), tessera_core::stock_import::ImportError>(())
```

## Using a stock

- `piece_counts(&document)` and `stock_used` say how much of a stock a model uses.
- `Substitute` records, inside the model, that a part stands for another one.
- `base_parts` suggests the plain part a printed or assembled one is made on.
- `ElementColors` lists the colours a part was ever made in, which `check` can use.
