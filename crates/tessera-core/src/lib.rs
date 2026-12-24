//! tessera-core: LDraw parsing, model data and editing. No GPU and no UI. Files are read through the
//! [`Source`] the caller passes in ([`DirSource`] for a folder, [`MemSource`] for memory).
//!
//! ```
//! use tessera_core::{bom, build_model_from_text, FileResolver, MemSource};
//!
//! // `DirSource::new("path/to/ldraw")` reads a library from disk instead
//! let mut library = FileResolver::new(MemSource::new());
//! let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
//! let model = build_model_from_text(&mut library, text, Default::default())?;
//! assert_eq!((model.piece_count(), model.step_count), (2, 2));
//! assert_eq!((bom(&model)[0].part.as_str(), bom(&model)[0].count), ("3001.dat", 2));
//! # Ok::<(), String>(())
//! ```

pub mod align;
pub mod anchor;
pub mod bom;
pub mod catalog;
pub mod colors;
pub mod compare;
pub mod connect;
pub mod edit;
pub mod elements;
pub mod geometry;
pub mod gltf;
pub mod history;
pub mod limits;
pub mod math;
pub mod memsource;
pub mod model;
pub mod normals;
pub mod notice;
pub mod obj;
pub mod parse;
pub mod pick;
pub mod partedit;
pub mod primgen;
pub mod resolver;
pub mod solid;
pub mod stock;
pub mod stock_import;
mod text;
pub mod transform;
pub mod types;

pub use history::History;
pub use catalog::Catalog;
pub use colors::{parse_color, parse_ldconfig, resolve_color, ColorDef, ColorTable, Finish, ResolvedColor};
pub use edit::{check, CheckEnv, Fix, Header, Issue, LineView, Severity, Aabb, Document, Editor, PartInfo, Placed, WorldPart};
pub use parse::{normalize_file_name, parse_data, parse_ldraw, parse_mpd};
pub use types::{BfcMeta, Command, LDrawFile, Texmap, Winding};
pub use geometry::{stud_kind, GeometryBuilder, GeometryGroup, PartGeometry, StudKind};
pub use resolver::{DirSource, FileResolver, PartOrigin, Source, Texture};
pub use model::{build_model, build_model_from_text, build_model_with_refs_from_text, BuildModelOptions, InstanceGroup, ModelData, PartInstance, SubmodelNode};
pub use stock::{base_parts, extract_part, parse_stock, parse_substitutes, substituted, Substitute, piece_counts, stock_used, StockLine};
pub use bom::{bom, bom_csv, bom_csv_with, bom_total, BomLine};
pub use elements::ElementColors;
pub use obj::export_obj;
pub use gltf::{export_glb, LDU_TO_METRES};
pub use pick::{PickIndex, Selection};
pub use memsource::{try_load, MemSource};

/// The examples of the README and of `docs/` are compiled and run by `cargo test`.
#[cfg(doctest)]
mod documentation {
    #[doc = include_str!("../../../README.md")]
    struct Readme;
    #[doc = include_str!("../../../docs/ARCHITECTURE.md")]
    struct Architecture;
    #[doc = include_str!("../../../docs/LOADING.md")]
    struct Loading;
    #[doc = include_str!("../../../docs/COORDINATES.md")]
    struct Coordinates;
    #[doc = include_str!("../../../docs/ANCHORS.md")]
    struct Anchors;
    #[doc = include_str!("../../../docs/EDITING.md")]
    struct Editing;
    #[doc = include_str!("../../../docs/EXPORT.md")]
    struct Export;
    #[doc = include_str!("../../../docs/CATALOG.md")]
    struct Catalog;
}
