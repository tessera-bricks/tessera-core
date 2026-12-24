#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Winding {
    Ccw,
    Cw,
}

/// `0 BFC ...` meta. Several keywords can appear on one line (e.g. `CERTIFY CCW`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BfcMeta {
    /// CERTIFY => Some(true), NOCERTIFY => Some(false), None if not stated on this line.
    pub certified: Option<bool>,
    pub winding: Option<Winding>,
    pub clip: Option<bool>,
    /// `0 BFC INVERTNEXT`: flips the winding of the next sub-file reference.
    pub invert_next: bool,
}

impl BfcMeta {
    pub fn is_empty(&self) -> bool {
        *self == BfcMeta::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Type 1. `matrix` is x y z then a..i (row-major 3x3), as written in the file.
    SubFile { color: i32, matrix: [f32; 12], file: String },
    /// Type 2.
    Line { color: i32, points: [f32; 6] },
    /// Type 3.
    Triangle { color: i32, points: [f32; 9] },
    /// Type 4.
    Quad { color: i32, points: [f32; 12] },
    /// Type 5: 2 end points then 2 control points.
    Conditional { color: i32, points: [f32; 12] },
    Step,
    Bfc(BfcMeta),
    /// `0 !TEXMAP START` (or `NEXT`: for the next command only) with a PLANAR mapping.
    Texmap { next: bool, map: Texmap },
    /// `0 !TEXMAP FALLBACK`: what follows replaces the textured geometry when the image cannot be shown.
    TexmapFallback,
    /// `0 !TEXMAP END`.
    TexmapEnd,
    /// A `0 !:` line: geometry only drawn when the texture is.
    Textured(Box<Command>),
}

/// A planar texture mapping: the places of the image's top-left, top-right and bottom-left corners.
#[derive(Debug, Clone, PartialEq)]
pub struct Texmap {
    pub points: [f32; 9],
    /// Image name, normalised like a file name.
    pub image: String,
}

/// One logical file: a whole .ldr/.dat, or a `0 FILE` section of an .mpd.
#[derive(Debug, Clone, PartialEq)]
pub struct LDrawFile {
    /// Name as written in the `0 FILE` line ("main" when the text has none).
    pub name: String,
    pub commands: Vec<Command>,
}
