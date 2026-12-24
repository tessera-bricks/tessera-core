# LDraw rules: a reference for Tessera

A summary of the specifications published at <https://library.ldraw.org/documentation>, read on 2026-12-06. Each rule has a stable identifier (`FMT-03`, `BFC-07`…) so that code, tests and checker messages can refer to it.

**How to read this document**

- **Level**: `MUST` ("must", "required", "shall"), `SHOULD` ("should", "recommended"), `MAY`, `NOTE` (information). The words are those of the sources.
- **Tessera**: what the project does about the rule.
  - `✔ code`: the model checker (`crates/tessera-core/src/edit/lint.rs`) tests it, under that code.
  - `✔`: honoured when reading, writing or drawing.
  - `◐`: partly handled, or handled elsewhere (parser, renderer).
  - `—`: not handled today.
  - `n/a`: does not concern a model (official part rule).
- **Scope**: a rule of the official library (§ 7.1, 8, 9 and 10) is about parts submitted to the Parts Tracker, not about models. It is of use to the part editor (`partedit`), not to the model checker.
- The sources are not free of rights: their text is **paraphrased**, and only short expressions are quoted. The original pages are authoritative. Several `library.ldraw.org` URLs redirect (302) to `www.ldraw.org`.

Checker codes are listed in [§ 11](#11-the-tessera-model-checker).

---

## 1. File format — revision 1.0.2 (2012-04-29)

Source: `ldraw-file-format/ldraw-file-format-specification` (article 218).

### 1.1 File

| Id | Level | Rule | Tessera |
|---|---|---|---|
| FMT-01 | MUST | Text, encoded in **UTF-8**. Older versions required nothing: a parser should check that the text is valid UTF-8, and otherwise read it again with a suitable Windows code page or CP1252. | ◐ lenient reading |
| FMT-02 | MUST NOT | No **BOM**. Software may refuse the file. | ◐ BOM ignored when reading |
| FMT-03 | SHOULD NOT | File names longer than 255 characters (extension included); avoid `& # \| ?`. The DOS 8.3 limit no longer applies. | — |
| FMT-04 | MUST | Extension `.ldr` (default), `.dat` or `.mpd`. | — |
| FMT-05 | MUST | **CR LF** line endings. The file may (but need not) end with CR LF. Programs should also read a bare LF. | ◐ see § 12 |
| FMT-06 | NOTE | One command per line, of any length; spaces (#32) and tabs (#9) separate words; an empty or blank line has no effect. | ✔ |
| FMT-07 | MUST | On a non-empty line, the first word is a valid line type number. **A line of an unknown type is ignored.** | ◐ `bad_line` only covers a malformed type 1 |
| FMT-08 | NOTE | The trailing data of some commands (file name, text) is not split into words. | ✔ |

### 1.2 Axes and units

| Id | Level | Rule | Tessera |
|---|---|---|---|
| FMT-10 | NOTE | Right-handed system; **-Y is up**. | ✔ |
| FMT-11 | NOTE | In LDU: brick width 20; brick height 24; plate height 8; stud diameter 12; stud height 4. Approximations: 1 LDU ≈ 1/64 inch ≈ 0.4 mm. | ✔ |

### 1.3 Line types

| Id | Level | Rule | Tessera |
|---|---|---|---|
| FMT-20 | NOTE | Type 0 comment or meta-command; 1 sub-file reference; 2 line; 3 triangle; 4 quadrilateral; 5 optional line. | ✔ |
| FMT-21 | NOTE | If the **first line** is of type 0, the rest of it is the **title** of the file (and wins over any meta-command on that line). | ✔ header description |
| FMT-22 | SHOULD | Comment: `0 // text` (preferred). `0 text` is deprecated. | — |
| FMT-23 | MUST | Meta-command: `0 !<COMMAND> parameters`, the command **in capitals**. Every new official command starts with `!` (strongly advised for unofficial ones too). With no parameter, give none. | — |
| FMT-24 | SHOULD | New unofficial meta-command: prefix it with the program name (`0 !LDPARSER EXAMPLE`); avoid names close to an existing command. | ✔ `!TESSERA …` |

### 1.4 Type 1 — reference

Syntax: `1 <colour> x y z a b c d e f g h i <file>`.

| Id | Level | Rule | Tessera |
|---|---|---|---|
| FMT-30 | NOTE | `a…i` is the 3×3 part of a homogeneous transform: `x' = a·x + b·y + c·z + tx`, `y' = d·x + e·y + f·z + ty`, `z' = g·x + h·y + i·z + tz`. | ✔ |
| FMT-31 | MUST | The file name is a valid LDraw name; leading and trailing spaces are **ignored**, inner spaces are allowed. | ✔ |
| FMT-32 | SHOULD NOT | **Colour 24 on a type 1 line**: the complement is neither unique nor symmetrical, so the result is undefined. | — |
| FMT-33 | NOTE | Search order: `PARTS`, `P`, `MODELS`, the folder of the current file, a path relative to one of them, a full path. Sub-parts are `s\…`, high resolution primitives `48\…`. | ✔ resolver |
| FMT-34 | NOTE | No limit on nesting depth (each program has its own). | ✔ `cycle` |

### 1.5 Types 2 to 5

| Id | Level | Rule | Tessera |
|---|---|---|---|
| FMT-40 | MUST | Type 2 (`2 c x1 y1 z1 x2 y2 z2`) and type 5: to outline a part, use **colour 24**. Not every renderer draws types 2 and 5. | — |
| FMT-41 | NOTE | Type 3: triangle (`3 c` + 3 points). Type 4: quad (`4 c` + 4 points). | ✔ |
| FMT-42 | MUST | A quad is given in clockwise or counter-clockwise order (no hourglass or bow tie). | — |
| FMT-43 | MUST | The 4 points of a quad are **coplanar**. | — |
| FMT-44 | SHOULD NOT | A quad with three collinear points: make it a triangle. | — |
| FMT-45 | MUST NOT | **Concave** quad: use several polygons. | — |
| FMT-46 | MUST | Coplanar polygons (types 3 and 4) overlap only if they have the same colour, and as little as possible (drawing of transparent parts). Intersections are kept to a minimum. | — |
| FMT-47 | SHOULD | Neighbouring polygons share their **vertices** (otherwise gaps and "dot creep"). | — |
| FMT-48 | SHOULD NOT | Colour 24 on a polygon (renderer dependent in a main file, configurable in a sub-file). | — |
| FMT-49 | NOTE | Type 5 (`5 c x1 y1 z1 x2 y2 z2 x3 y3 z3 x4 y4 z4`): points 1-2 are the ends, 3-4 the control points (never drawn). Line 1-2 is drawn only if the screen projections of both control points are **on the same side** of it. Same colour rules as type 2. | ✔ renderer |

### 1.6 Colours

| Id | Level | Rule | Tessera |
|---|---|---|---|
| COL-01 | MUST | Official colours come from `ldconfig.ldr` (`!COLOUR`, see § 5). **16 and 24 are reserved** and must not be defined. | ◐ |
| COL-02 | NOTE | **16** (main or current colour): a sub-file takes the colour of the line that references it. | ✔ |
| COL-03 | NOTE | **24** (complement or edge): a sub-file takes the complement defined by the colour of the calling line. Strongly discouraged outside types 2 and 5. | ✔ |
| COL-04 | NOTE | **Direct colours** `0x2RRGGBB` (exact hexadecimal RGB). Letters A-F **in capitals**. A viewer must show them. Discouraged for model authors, who should prefer `LDConfig.ldr`. | ✔ (`unknown_color` does not flag these codes) |
| COL-05 | NOTE | Dithered colours (codes 256 to 511): obsolete, none in new official parts. `n1 = (nb-256)/16`, `n2 = (nb-256) mod 16`, RGB average of the two original colours. New software need not support them. | — |

### 1.7 Original meta-commands

| Id | Level | Rule | Tessera |
|---|---|---|---|
| FMT-50 | NOTE | `0 STEP`: end of a building step (in the original program: `SAVE` then `PAUSE`). Other programs interpret it in their own way. | ✔ steps, instructions |
| FMT-51 | NOTE | `0 WRITE <text>` / `0 PRINT <text>`, `0 CLEAR`, `0 PAUSE`, `0 SAVE`: original commands of the drawing program. | — |
| FMT-52 | NOTE | File type: `0 !LDRAW_ORG <type> (qualifiers) (UPDATE …)`; older forms `0 LDRAW_ORG`, `0 Official LCAD`, `0 Unofficial …`. Types `File` and `Submodel` are only used outside the library; `Element`, `Sub-part`, `Hi-Res Primitive`, `Alias`, `Cross-reference` are obsolete but exist. A parser should read this line **ignoring case**, in free form. | ◐ |

---

## 2. Back Face Culling (BFC) — 2006-11-09

Source: `ldraw-file-format/back-face-culling-bfc-language-extension` (article 415).

### 2.1 Syntax

```text
0 BFC (NOCERTIFY | CERTIFY [CW|{CCW}])
0 BFC ((CW|CCW) | CLIP [(CW|CCW)] | NOCLIP | INVERTNEXT)
```

| Id | Level | Rule | Tessera |
|---|---|---|---|
| BFC-01 | MUST | Options are **case sensitive, always in capitals**. Repeated blanks count as one. | ✔ |
| BFC-02 | MUST | At least one `0 BFC` **before the first operational line** (types 1 to 5), otherwise BFC is off for the file. | — |
| BFC-03 | MUST | A single `CERTIFY`/`NOCERTIFY` per file; if present, it comes before every other BFC and operational line. | — |
| BFC-04 | NOTE | BFC commands that act on the following lines skip empty lines. | ✔ |
| BFC-05 | NOTE | For compatibility, `CLIP` and the winding may be written in either order (`0 BFC CW CLIP`). | — |
| BFC-06 | NOTE | Allowed forms: `NOCERTIFY`; `CERTIFY` (CCW implied); `CERTIFY CW`; `CERTIFY CCW`; `CW`; `CCW`; `CLIP` (winding unchanged); `CLIP CW`; `CLIP CCW`; `NOCLIP`; `INVERTNEXT`. | ✔ |

### 2.2 Behaviour

| Id | Level | Rule | Tessera |
|---|---|---|---|
| BFC-10 | MUST | A compliant file must say so clearly (`0 BFC CERTIFY` before the first operational line, recommended; or any option but `NOCERTIFY`). With no `0 BFC` at all, `NOCERTIFY` is implied. | — |
| BFC-11 | NOTE | Apart from parts, a file is treated as compliant only if it **and all its callers** are. Parts are exempt (closed solids, never inverted). | ◐ renderer |
| BFC-12 | NOTE | The winding (`CW`/`CCW`) applies to the current file only, not to its sub-files, from the line that sets it. **CCW** by default. | ✔ |
| BFC-13 | NOTE | A polygon is culled only if all calling files are certified, the current one is too, and no caller turned culling off before referencing this sub-file. | ◐ renderer |
| BFC-14 | NOTE | `CLIP` turns culling on, `NOCLIP` off (originally "CULL"). With neither before the first operational line: **CLIP**. Changes are to be kept to a minimum. | ◐ |
| BFC-15 | NOTE | `INVERTNEXT` inverts the sub-file of the next line, and only that one; only right before a type 1 line (empty lines tolerated but discouraged); **never before a part**. Inversion accumulates and is boolean. | ◐ `mirror_no_bfc` |
| BFC-16 | NOTE | A matrix with a **negative determinant** turns the sub-file inside out: the engine must swap the expected winding. With `INVERTNEXT`, the two corrections cancel out. The engine must **not** use the determinant to guess that an inversion was meant. | ✔ `mirror_no_bfc` |
| BFC-17 | NOTE | Degenerate matrix: no culling for that sub-file. | ✔ `degenerate` |
| BFC-18 | SHOULD | A file that is not certified must not be assumed to be. | ✔ |

### 2.3 Library

| Id | Level | Rule | Tessera |
|---|---|---|---|
| BFC-20 | MUST | Official parts: explicit `0 BFC CERTIFY` in the header. New primitives: certified before release. New parts: at least one `0 BFC`. | n/a |
| BFC-21 | SHOULD | Counter-clockwise preferred; **primitives always CCW**, facing outwards or upwards unless there is an exception. | n/a |

---

## 3. MPD and `!DATA` — revision 2 (2020-05-26)

Source: `ldraw-file-format/multi-part-document-mpd-and-image-embedding-data-language-extension` (article 47).

| Id | Level | Rule | Tessera |
|---|---|---|---|
| MPD-01 | NOTE | An MPD is a series of **blocks** separated by `0 FILE` or `0 !DATA`. Each block is a file the others may reference. | ✔ |
| MPD-02 | NOTE | `FILE` block: ordinary LDraw lines (types 0 to 5). `!DATA` block: binary data in base64 spread over `0 !:` lines; nothing else is allowed in it. | ✔ `!DATA` kept |
| MPD-03 | NOTE | A block ends where the next begins or at the end of the file. `0 NOFILE` marks the end: needed only if non-LDraw content follows (signatures…), which is ignored until the next `0 FILE`/`0 !DATA`. | — |
| MPD-04 | NOTE | Text before the first `0 FILE`/`0 !DATA` is thrown away; LDraw code other than comments there is an **error**. | — |
| MPD-05 | NOTE | The **first block is the main model**. The others are drawn only if referenced. A `0 FILE` on the first line is recommended, not required. | ✔ |
| MPD-06 | NOTE | No scoping or namespaces: a name present in the MPD (`stud.dat`) **hides** the library one for the whole model. | ◐ |
| MPD-07 | NOTE | `0 FILE <name>`; `0 !DATA <name>`; `0 !: <base64>` (A-Za-z0-9+/, at most 80 characters, i.e. 60 bytes); all lines but the last have the same length, a multiple of 4; the `=` padding of the last one is optional; `0 NOFILE`. | ✔ |
| MPD-08 | NOTE | The page lists no allowed image format or size limit (its example is a PNG) and does not explain how to reference a `!DATA`: see `!TEXMAP` (§ 6). | — |

---

## 4. `!CATEGORY` and `!KEYWORDS` — revision 1.7 (2022-11-18)

Source: `ldraw-file-format/category-and-keywords-language-extension` (article 340).

| Id | Level | Rule | Tessera |
|---|---|---|---|
| CAT-01 | MUST | `0 !CATEGORY <name>` in the part header; **only one** per part; the value is a single category name (`Minifig Accessory` is a category, not "Accessory" under "Minifig"). | ◐ header |
| CAT-02 | NOTE | Without `!CATEGORY`, the category is the **first word** of the description. | — |
| CAT-03 | MUST | `!CATEGORY`: parts and sub-parts only (neither models nor primitives). `!KEYWORDS`: parts and **models** only (neither sub-parts nor primitives). | — |
| CAT-04 | MUST | `!KEYWORDS a, b, c`: separated by **commas**, blanks reduced to one space, leading and trailing spaces ignored; several lines allowed (**at most 80 characters** per line advised). Words of the part name and its number are not allowed. | ◐ the header panel joins the lines |
| CAT-05 | NOTE | There is no continuation character: `0 !KEYWORDS` is repeated. | ✔ |

Approved categories (new ones are added by the administrators): Animal, Antenna, Arch, Arm, Bar, Baseplate, Belville, Boat, Bracket, Brick, Car, Clikits, Cockpit, Cone, Constraction, Constraction Accessory, Container, Conveyor, Crane, Cylinder, Dish, Door, Duplo, Electric, Exhaust, Fence, Figure, Figure Accessory, Flag, Flexible, Freestyle, Garage, Glass, Helper, Hinge, Homemaker, Hose, Ladder, Magnet, Minifig Head, Minifig Upper, Minifig Lower, Minifig Leg, Minifig Hips, Minifig Arm, Minifig Hand, Minifig Torso, Minifig Body, Minifig Assembly, Minifig Accessory, Minifig Footwear, Minifig Headwear, Minifig Hipwear, Minifig Neckwear, Monorail, Modulex, Moved, Mursten, Obsolete, Panel, Plane, Plant, Plate, Platform, Propeller, Quatro, Rack, Roadsign, Rock, Scala, Screw, Sheet Cardboard, Sheet Fabric, Sheet Plastic, Slope, Sphere, Staircase, Sticker, Sticker Shortcut, String, Support, Tail, Tap, Technic, Tile, Tipper, Tractor, Trailer, Train, Turntable, Tyre, Vehicle, Wedge, Wheel, Winch, Window, Windscreen, Wing, Znap, Minifig, Pov-RAY, Lever, Grab, Forklift.

---

## 5. Colour definition `!COLOUR` — revision 2025-04-01

Source: `ldraw-file-format/colour-definition-colour-language-extension` (article 299).

| Id | Level | Rule | Tessera |
|---|---|---|---|
| CLR-01 | NOTE | `!COLOUR` defines a colour code; it may appear anywhere, mostly in the header. In official material it is only found in `ldconfig.ldr` (header `0 !LDRAW_ORG Configuration UPDATE YYYY-MM-DD`), never in a part or primitive. | ◐ |
| CLR-02 | NOTE | Scope: from its first appearance to the end of the file, **passed on to sub-files**, lost at the end of the file; `ldconfig.ldr` is the exception (its definitions remain). | ◐ only `LDConfig.ldr` is read |
| CLR-03 | MUST | The command fits on **one line**. Syntax: `0 !COLOUR name CODE x VALUE v EDGE e [ALPHA a] [LUMINANCE l] [CHROME \| PEARLESCENT \| RUBBER \| MATTE_METALLIC \| METAL \| MATERIAL …]`. | ✔ |
| CLR-04 | MUST | Keywords ignore case. Numbers are decimal except RGB, **hexadecimal with a `#` or `0x` prefix**. Bytes 0-255. Identifiers: `a-zA-Z0-9_`, first character alphabetic, case insensitive. | ◐ keywords in capitals and `#` only |
| CLR-05 | MUST | `name` (identifier), `CODE` (integer 0-511 for strict compatibility), `VALUE` (24-bit RGB) and `EDGE` (code or RGB) are **required**. | ✔ |
| CLR-06 | NOTE | `ALPHA` from 0 (invisible) to 255 (opaque); official transparent colours use **128**. `LUMINANCE` is a byte (glowing colours). `DITHER` is listed among the keywords but not defined. | ✔ |
| CLR-07 | MUST | **Only one finish** among `CHROME`, `PEARLESCENT`, `RUBBER`, `MATTE_METALLIC`, `METAL`, `MATERIAL`. `MATERIAL` must be the **last** tag. | — |
| CLR-08 | NOTE | `MATERIAL GLITTER VALUE v [ALPHA a] [LUMINANCE l] FRACTION f VFRACTION vf (SIZE s \| MINSIZE min MAXSIZE max)`; `MATERIAL SPECKLE VALUE v … FRACTION f (SIZE s \| MINSIZE min MAXSIZE max)`; `MATERIAL FABRIC [VELVET \| CANVAS \| STRING \| FUR]` (added in 2025). `FRACTION`/`VFRACTION` between 0 and 1, both excluded; `SIZE` > 0; `MINSIZE` and `MAXSIZE` go **together** and exclude `SIZE`. | — |

The page says nothing about codes 16/24 or direct colours (see COL-02 to COL-04).

---

## 6. Textures `!TEXMAP` — revision 2020-08-01

Source: `ldraw-file-format/texture-mapping-texmap-language-extension` (page `texmap-spec`).

```text
0 !TEXMAP (START | NEXT) <method> <parameters> <file.png> [GLOSSMAP file.png]
0 !: <geometry1> …
0 !TEXMAP FALLBACK
<geometry3>
0 !TEXMAP END
```

| Id | Level | Rule | Tessera |
|---|---|---|---|
| TEX-01 | NOTE | `START`: the texture applies until an `END` of the same file, the end of the file or a `STEP`. If another texture is active, it is stacked and restored at `END`. It stays active in included files unless they replace it. | ◐ a `STEP` does not close it |
| TEX-02 | MUST | `END` cannot be in another file than its `START`; without a `START` in the same file it has no effect. | ✔ |
| TEX-03 | MUST | `NEXT`: the texture applies to the next geometry line only; **the next non-empty line must not be of type 0** (otherwise the command is ignored and an error reported). No `FALLBACK`. | ✔ |
| TEX-04 | MUST | `0 !:`: textured geometry ignored by programs without `!TEXMAP`; it **does not nest within itself**. | ✔ |
| TEX-05 | NOTE | `FALLBACK`: with `!TEXMAP`, the geometry between `START` and `FALLBACK` is used (textured), that between `FALLBACK` and `END` is ignored; without `!TEXMAP`, everything not commented out is drawn. `FALLBACK` is optional, strongly recommended when there is no "geometry2". Take care not to put uncommented geometry between `START` and `FALLBACK`. | ✔ |
| TEX-06 | NOTE | First PNG: the texture (alpha lets the part colour show through). Optional second PNG (`GLOSSMAP`): one channel; alpha gives the gloss per texel. Names with spaces go in double quotes. | ◐ `GLOSSMAP` ignored |
| TEX-07 | NOTE | Search: with the `textures/` prefix first, then without. `\` and `/` are equivalent; a `\` in a path is doubled (`/` advised). | ✔ |
| TEX-08 | NOTE | **PLANAR** `x1 y1 z1 x2 y2 z2 x3 y3 z3`: three corners of the texture. U: distance to plane P1 (normal 1→2) divided by the length of 1→2; V: distance to plane P2 (normal 1→3) divided by the length of 1→3. | ✔ |
| TEX-09 | NOTE | **CYLINDRICAL** `x1 y1 z1 x2 y2 z2 x3 y3 z3 a`: 1 bottom centre, 2 top centre, 3 point of the bottom rim where the centre of the texture goes; `a` is the angle covered, from -a/2 to a/2 around radius 1→3. | — fallback drawn |
| TEX-10 | NOTE | **SPHERICAL** `x1 y1 z1 x2 y2 z2 x3 y3 z3 a b`: 1 centre, 2 point touched by the centre of the texture, 3 defines the plane P1 that cuts the texture horizontally; `a`/`b` are the horizontal and vertical extents. | — fallback drawn |

---

## 6a. `!AVATAR` — revision 1 (2024-06-19) and localisation — 2010-01-06

| Id | Level | Rule | Tessera |
|---|---|---|---|
| AVA-01 | NOTE | `0 !AVATAR CATEGORY "<category>" DESCRIPTION "<description>" PART <3×3 matrix> "<part>"`: a typical example of a category, defined in `LDConfig.ldr`. Rotation only (no scale or shear). Description: about 4 words, often the plural of the category. Without `!AVATAR`, the editor chooses. | — |
| LOC-01 | MUST | Translation files in **UTF-8** with CR LF endings, in `<LDRAW>\localisations\<ISO 639-1 language, lower case>[-<ISO 3166-1 COUNTRY, capitals>]\`. Fallback: `de-AT` → `de` → Australian English. English folders always carry a country (`en-AU`…). Files: `parts.txt`, `colours.txt`, `categories.txt`, `keywords.txt`. | — |
| LOC-02 | MUST | Header (`0 LDraw.org Configuration File`, `0 Name:`, `0 Author:`, `0 !LDRAW_ORG Configuration UPDATE …`, `0 !TRANSLATION <TYPE> <language>[-<COUNTRY>]`, `0 !LICENSE Redistributable under CCAL version 2.0 : see CAreadme.txt`). Entries: `"<English>" = "<translation>"`, quotes required, `"` and `\` escaped with `\`. The `~` and `_` prefixes of a description must be **kept** in the translation. A translation is for display only, never to make decisions. | — Tessera's interface translations are separate |

---

## 7. Library policy — official header

Source: `official-library-header-specification` (article 398), revision 2025-02-21.

### 7.1 Order and syntax

```text
0 <Description>
0 Name: <file.dat>
0 Author: <Real name> [<user name>]
0 !LDRAW_ORG <Type> (qualifiers) ORIGINAL|UPDATE YYYY-RR
0 !LICENSE <text>
0 !HELP <free text>…
0 BFC CERTIFY (CCW|CW) | NOCERTIFY
0 !CATEGORY <category>
0 !KEYWORDS word, word, …
0 !CMDLINE <command>
0 !PREVIEW <colour> x y z a b c d e f g h i
0 !HISTORY YYYY-MM-DD [user name] <text>
0 // comments
```

| Id | Level | Rule | Tessera |
|---|---|---|---|
| HDR-01 | MUST | The header implements the Contributor Agreement (CA): it identifies the author by LDraw.org user name and says whether the part is covered by the CA. No other meta-command is allowed in a part header. | n/a |
| HDR-02 | NOTE | Description: decimal dimensions (not fractions), **a space before one-digit numbers** (`Brick  2 x  4`), at most **2 decimals**. | — |
| HDR-03 | MUST | If the description says `(Needs Work)`, a comment right after the header says what remains to be done. | n/a |
| HDR-04 | MUST | Prefixes: **`~`** for all sub-parts and obsolete parts kept for compatibility; **`=`** for aliases; **`\|`** or **`~\|`** for third-party parts. **`_`** (physical colour parts) is deprecated. `~` on an ordinary part is up to the author. | n/a |
| HDR-05 | NOTE | `Name`: the file name with its folder (`s/`, `48/`) if it is not directly in `parts` or `p`. | ◐ `name_differs` |
| HDR-06 | NOTE | `Author`: real name + `[user name]`; the user name is optional for authors from before the Parts Tracker. | ◐ `header_incomplete` |
| HDR-07 | MUST | `!LDRAW_ORG`: `Part`, `Subpart`, `Primitive`, `8_Primitive`, `48_Primitive`, `Shortcut` (official); the same prefixed with `Unofficial_` (Parts Tracker); outside the library, `Model`, `Unofficial_Model`. `YYYY-RR`: year of the update and release number. | ◐ |
| HDR-08 | MUST | Qualifiers: `Alias` (part visually identical to another; may hold a single reference; **must not reference another alias**); `Flexible_Section` (sub-section of a flexible part, `parts` folder); `Physical_Colour` (deprecated, parts made obsolete). | n/a |
| HDR-09 | MUST | `!LICENSE`: `Licensed under CC BY 4.0 : see CAreadme.txt` (current). Other forms: `CC BY 2.0 and CC BY 4.0`, `Redistributable under CCAL version 2.0` (deprecated), `Not redistributable : see NonCAreadme.txt` (deprecated). | ◐ `header_incomplete` |
| HDR-10 | SHOULD | `!HELP`: about **50 characters** per line. | — |
| HDR-11 | NOTE | `!HISTORY YYYY-MM-DD [user name] text` or `{Real name}`; a description may go on over a line with the same date; **no 80-character limit**, long lines are preferred. | ✔ |
| HDR-12 | MUST | `0 BFC CERTIFY CCW` required for official parts; recommended otherwise. | n/a |
| HDR-13 | MUST | `!CATEGORY` required if the first word of the description is not an approved category; its value is from the list in § 4. | n/a |
| HDR-14 | NOTE | `!PREVIEW` (since 2025): same form as a type 1 line, colours of `LDConfig.ldr`; leave out if the value is `16 0 0 0 1 0 0 0 1 0 0 0 1`. Standard view: bounding box centred, camera at 30° latitude and 45° longitude. | — |
| HDR-15 | NOTE | "Moved to" file: `0 ~Moved to <new>`, `0 Name: <old>.dat`, `0 Author: [PTadmin]`, `0 !LDRAW_ORG`, `0 !LICENSE`, `0 BFC CERTIFY CCW`, `0 !HISTORY`, one `1 16 0 0 0 1 0 0 0 1 0 0 0 1 <new>.dat`, then `0`. | ✔ drawn through its reference |

### 7.2 Models (OMR)

Source: `omr-specification`, revisions 2020-12-17 and 2023-11-22.

| Id | Level | Rule | Tessera |
|---|---|---|---|
| OMR-01 | NOTE | These requirements come on top of the LDraw format and are "guidelines"; the administration may accept a model that does not comply. All files follow the current format. | ✔ |
| OMR-02 | MUST | MPD name: `<set number>[-<qualifier>] - <set name>[ - <sub-model name>]`. "-1" is added only if several sets could carry the same number; required for the later ones. Set name: the one on the box, **in English**. A sub-model name is required for alternate models (Creator). | ◐ (name written by the hub) |
| OMR-03 | MUST | A set whose instructions describe several models: one MPD per model. A playset that cannot be split: a single MPD with a master scene. | — |
| OMR-04 | MUST | Each file of the MPD is named `<set number>[-<qualifier>] - <name>`; each distinct model (vehicle, minifigure) has **its own file**; minifigures are named after the character if known. | ◐ |
| OMR-05 | MUST | Unofficial parts are allowed but **included in the MPD** as sub-files named `<set number> - <part number>` (`3345 - 33956.dat`); their header follows that of unofficial parts (`0 FILE` shows the MPD name, the rest the original name). | ◐ |
| OMR-06 | MAY | Unavailable part: a suitable stand-in (undecorated if only the decorated one is missing); a `0 //` comment saying so is wanted, not required. | ✔ `!TESSERA SUBSTITUTE` |
| OMR-07 | SHOULD NOT | Symmetry by **mirroring** is "strongly discouraged" (wrong part list, mirrored stud logo). | ◐ Tessera offers mirrored copies but counts the parts correctly |
| OMR-08 | NOTE | All meta-commands are allowed; instruction ones should allow coming close to the official instructions. | ✔ |
| OMR-09 | MUST | Header of each model file: `0 FILE <name>.ldr`, `0 <individual name>`, `0 Name: <name>.ldr`, `0 Author: <name> [<id>]`, `0 !LDRAW_ORG Model` (or `Unofficial_Model`), `0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt`, empty line, `0 !THEME <theme>`, `0 !KEYWORDS …`, empty line, `0 !HISTORY YYYY-MM-DD [id] text`. | ◐ `header_incomplete` checks neither `!THEME` nor the exact licence |

---

## 8. Part numbers — revision 2 (2024-05-08)

Source: `official-library-part-number-specification` (page `part-number-spec`).

| Id | Level | Rule | Tessera |
|---|---|---|---|
| NUM-01 | SHOULD | Use the LEGO **Design ID** if known (4 digits 2001-9999 or 5 digits). Numbers like `4-01` are mould numbers. **Element IDs (7 digits) are not in the library.** | ✔ stock |
| NUM-02 | MUST | Unknown number: `u1234.dat` (`u1` to `u9999`), requested from the administrator before submitting. Before 2010: `xNNN` during development, without the `x` on release. | — |
| NUM-03 | NOTE | Variants of one number: a lower case letter is added (`3626a`, `3626b`); if the official number is unknown, one `uNNNN` per version. Same rule for small parts on a sprue. | ✔ `base_parts` |
| NUM-04 | NOTE | Sub-parts in `parts\s`: `sNN` added to the number (`s\1234s01.dat`, `s\1234p56s01.dat`). | ✔ |
| NUM-05 | NOTE | Stud groups `stugN-XxZ.dat` (N: type; X, Z: stud counts), limited to `1xZ`, `Xx1`, and `XxZ` with X = Z. | — |
| NUM-06 | NOTE | Texture image: same number as the parent, an author suffix if there are several (`4141698a.png`, `6092p01wall1.png`). Third-party parts: `tNNNN.dat`. | ✔ |
| NUM-07 | NOTE | **Shortcuts** (assemblies): the LEGO number of the assembly, otherwise `cNN`; flexible parts: `kNN` sections; positions `-fN` (`-f1` at rest). | ✔ |
| NUM-08 | NOTE | **Printed parts**: `BBBBBpCC(C).dat` (3 to 5 base digits, `p`, decoration code); when no code is free, `pXXXX` (`0001`). The first character of the code usually gives the theme (full list in the source: `0X` misc./Town, `3X` Pirates, `4X` Castle, `5X-6X` Space, `rX-sX` Star Wars, `tX` text and logos, `yX` Racers…). Collectable minifigures: `cXY` (numbered series), `dXY` (unnumbered series). Codes from other sites are not reused. | ✔ `base_parts` (`pr`, `pat`, `pb`, `ps`, `p`) |
| NUM-09 | NOTE | Stickers: sheet number + letter (`a` = 1, `b` = 2… `aa` = 27); 4-digit sheets get two leading zeros (`004845a`); combined sheets: the 7-digit number; with no number: the next `sN`. Formed: `cNN`/`cXXXX`; sticker shortcuts: `dNN`/`dXXXX`. | — |
| NUM-10 | NOTE | Not covered by the page: the case rule (see LIB-02), the `48/` and `8/` folders, the `p/` folder. | — |

---

## 9. Library specifications — revision 2.4 (2023-02-03)

Source: `ldraworg-official-parts-library-specifications` (article 512).

### 9.1 Files

| Id | Level | Rule | Tessera |
|---|---|---|---|
| LIB-01 | MUST NOT | Names longer than **25 characters** (extension included). | n/a |
| LIB-02 | MUST | Allowed characters: `a-z`, `0-9`, `_`, `-`; no comma. Case is not significant in the format, but official parts are released in **lower case**. | ✔ names normalised |
| LIB-03 | MUST | `.dat` extension for every part; texture images in `.png`. | — |
| LIB-04 | NOTE | Compliance is not retroactive: an old file is only corrected when submitted for another reason. | n/a |

### 9.2 Numbers and geometry

| Id | Level | Rule | Tessera |
|---|---|---|---|
| LIB-10 | NOTE | **Precision**: 3 decimals are enough for parts and sub-parts that are not scaled (studs, holes, clips, hinges); **4 decimals** for high resolution primitives and those meant to be scaled; never more than **5**. | ◐ `off_grid` looks at whole units, not precision |
| LIB-11 | MUST | Writing: **trailing zeros removed** (`1.5`, not `1.500`; `1`, not `1.0`); leading zeros removed except just before the point; the zero before the point is optional (`0.5` or `.5`). | ✔ on writing |
| LIB-12 | MUST NOT | **Singular** type 1 matrix, or one with an all-zero column or row. | ✔ `degenerate` |
| LIB-13 | MUST | Every inner angle of a triangle or quad is between **0.025°** and **179.9°** (no collinear vertices, no concave quad: split it into two triangles). | — |
| LIB-14 | MUST | A quad is coplanar if both of its splits into triangles are; two triangles are if the angle between their normals is ≤ **3°**. Under **1°** required unless justified (large quads). | — |
| LIB-15 | MUST NOT | Overlapping lines (type 2); overlapping optional lines (type 5), except the complementary lines of curved primitives (tangent control points). An optional line may cover a **whole** line, not part of it. Lines may cross. | — |
| LIB-16 | MUST | Overlaps of coplanar polygons and intersections of non-coplanar ones are removed as far as possible, otherwise kept to the strict minimum. | — |
| LIB-17 | MUST NOT | **Identical** lines of types 1 to 5 (for 2 to 5 the vertex order is ignored; for type 5 the control points too). | — |
| LIB-18 | MUST | Colours: polygons (3, 4) **without** colour 24; lines (2, 5) **in** colour 24; every colour present in `LDConfig.ldr` (except patterns and stickers: direct colours allowed). Metallic colours in decorations use LDraw metallics, not chrome or pearl. | ✔ `unknown_color` |

### 9.3 Orientation and origin

| Id | Level | Rule | Tessera |
|---|---|---|---|
| LIB-20 | SHOULD | Top studs towards **-Y**, underside tubes towards +Y. Origin **centred on the highest group of studs**, the bottom of the studs at y = 0. Hinges: origin at the point of rotation. | ✔ grid and snapping |
| LIB-21 | SHOULD | Each stud turned so that its logo reads as on the real part; **do not mirror** a sub-part carrying studs (move the studs into the parent). | — |

### 9.4 Meta-commands and BFC

| Id | Level | Rule | Tessera |
|---|---|---|---|
| LIB-30 | MUST | Body of a part: only `0 //`, **BFC** commands and **`!TEXMAP`** commands. | n/a |
| LIB-31 | MUST | `0 BFC CERTIFY CCW` and a valid winding for all quads and triangles. | n/a |
| LIB-32 | MUST | `!TEXMAP`: enough "geometry2/3" for a correct drawing without `!TEXMAP`; geometry reflecting the pattern is encouraged. | n/a |
| LIB-33 | MAY | Generator meta-commands: allowed if commented out; mark the end of the generated section. | n/a |

### 9.5 Shortcuts, flexible parts, stickers, decorations

| Id | Level | Rule | Tessera |
|---|---|---|---|
| LIB-40 | NOTE | Shortcuts are normally made of the undecorated version; components of an inseparable assembly get a `~` description. Moving assembly: one shortcut per mechanical entity + one for the whole (positions `-fN`). An assembly reduced to a single part has no `~`. | ✔ |
| LIB-41 | MUST | Flexible parts are always modelled **flat or at rest**; formed versions carry a suffix. | — |
| LIB-42 | MUST | Sticker: description `Sticker …` (without "Pattern" at the end), dimensions in studs `[Z] x [X]`; at least `!KEYWORDS Set <set number>` (recommended). Geometry: a box **0.25 LDU** thick, top face at y = -0.25, **no type 2 lines**, colour 16 for the back and sides, fixed colours for the pattern. On a transparent backing: `0 BFC NOCLIP` before the pattern, `0 BFC CLIP` if other geometry follows. Optional lines around curved edges. Top of the pattern towards **+Z**, landscape (X > Z) when in doubt. | n/a |
| LIB-43 | MUST | Sticker shortcut: a single part (possibly composed), stickers placed as in the official instructions. | n/a |
| LIB-44 | MUST | Decorated part: based on a plain library part (to be created if needed); description `<part> with <decoration> Pattern`; `!KEYWORDS Set <number>` recommended (`Bricklink 973pb0042`, optional). | n/a |
| LIB-45 | NOTE | **Sticker boxes** (2025-07-22): top face 2 LDU from the edge of the part (±1 LDU: model to the standard), corners rounded by 1.5 LDU; files `stickerback<ZZZ>x<XXX>[a-z].dat` (sub-parts in `parts/s/`, X > Z); formed: `<part>bNN.dat`. The example in the source (143 LDU → `072`) does not explain the rounding. | n/a |

---

## 10. Parts Tracker checks

Sources: `parts-tracker-submit-validation-checks-and-automatic-corrections` and `common-error-check-messages` (reviewer guide).

### 10.1 File rejected ("Error")

The numbering was added for this document; the page has none.

| Id | Rule (paraphrased) |
|---|---|
| VAL-E01 | The first line is not `0 <description>`. |
| VAL-E02 | The description holds invisible or control characters, unassigned code points, U+2028 or U+2029. |
| VAL-E03 | Sub-part (`Subpart`) whose description does not start with `~`. |
| VAL-E04 | `Moved` or `Obsolete` category without a `~` description. |
| VAL-E05 | `Alias` qualifier without a `=` description. |
| VAL-E06 | `tNNNN.dat` name (third party) without a `\|` or `~\|` description. |
| VAL-E07 | Description ending with `(Obsolete)` or starting with `~Obsolete` without the `Obsolete` category (and the reverse: VAL-E24). |
| VAL-E08 | `Author` missing or invalid. |
| VAL-E09 | `Name` missing or invalid. |
| VAL-E10 | `Name` with characters outside `a-z 0-9 _ - . \`. |
| VAL-E11 | `Name` starting with `x` (old unknown number). |
| VAL-E12 | Flexible section (`Flexible_Section`) whose name does not end with `kNN` (except `Moved`/`Obsolete`). |
| VAL-E13 | `Part`/`Shortcut` type, `pNNNN` or `pXX(X)` name, and a description not ending with `Pattern (<qualifier>)`. |
| VAL-E14 | Same case without a "set" keyword (`Set <number>`). |
| VAL-E15 | Folder in `Name` inconsistent with the type (`Subpart` without `s\`). |
| VAL-E16 | Submitted file name differs from `Name`. |
| VAL-E17 | `!LDRAW_ORG` missing or invalid. |
| VAL-E18 | `Alias` on a type other than `Part`/`Shortcut`. |
| VAL-E19 | `Flexible_Section` on a type other than `Part`. |
| VAL-E20 | `!LICENSE` missing or invalid; VAL-E21: licence not approved. |
| VAL-E22 | No `0 BFC CERTIFY CCW` in the header. |
| VAL-E23 | `!CATEGORY` outside the valid list. |
| VAL-E25 | Invalid `!HISTORY`; VAL-E26: unregistered history author. |
| VAL-E27 | Body holding meta-commands other than `0 //`, `TEXMAP`, `BFC`. |
| VAL-E28 | Number with more than **5 decimals** (types 1 to 5). |
| VAL-E29 | Leading or trailing zeros (except a single zero before the point). |
| VAL-E30 | Types 2 or 5 not in colour 24. |
| VAL-E31 | Types 1, 3 or 4 in colour 24. |
| VAL-E32 | Types 2 to 5 with identical vertices. |
| VAL-E33 | Type 1 with a singular matrix. |
| VAL-E34 | Types 3, 4, 5 with collinear vertices. |
| VAL-E35 | Type 4 out of plane by more than **3°**. |
| VAL-E36 | Concave or bow-tie type 4. |

### 10.2 Warnings

| Id | Rule |
|---|---|
| VAL-W01 | Number in the description without the required leading space. |
| VAL-W02 | Precision above the recommendation for the type, within 5 decimals. |
| VAL-W03 | Invalid `!PREVIEW`. |
| VAL-W04 | CC-BY-2.0 licence used. |
| VAL-W05 | `Minifig` category (a hint to the reviewer: a more precise one may exist). |
| VAL-W06 | Sticker colour, or base part of a sticker shortcut, not in colour 16. |
| VAL-W07 | Quad out of plane by more than 1° and at most 3°. |

### 10.3 Automatic corrections

Invalid UTF-8 fixed; all horizontal blanks turned into spaces; consecutive spaces reduced to one (except in the description); consecutive empty lines reduced to one; `Unofficial_` added to the type if missing; invalid `!PREVIEW` removed; invalid non-critical header commands removed; header commands **put back in order**.

### 10.4 Common error messages (reviewer guide)

Columns of the source: number, type, cause, verdict (`HOLD` = blocks release; `WARNING`). Numbers as printed (the page skips several: 17, 18, 20, 33, 42-44, 46, 55, 62-64, 66, 68-72).

| No. | Cause | Verdict | Tessera equivalent |
|---|---|---|---|
| 1-5 | Embedded POV code; `0 WRITE`; `0 BFC CERTIFY INVERTNEXT`; `0 ROTATION`; `0 COLOR` | HOLD | — |
| 6 | A bare `0` for a comment (instead of `0 //`) | HOLD | — |
| 7 | Colour absent from `LDConfig.ldr` | HOLD | `unknown_color` |
| 8 | All-zero matrix | HOLD | `degenerate` |
| 9-13 | Identical vertices; collinear; wrong order; concave quad; coplanarity | HOLD | — |
| 14 | Wrong colour for the line type (24 for 2 and 5; 1, 3, 4 cannot have it) | HOLD | — |
| 15 | Reference loop | HOLD | `cycle` |
| 16 | Duplicate lines | HOLD | — |
| 19 | Possible leading spaces in the description | WARNING | — |
| 21 | Keywords repeating the description | HOLD | — |
| 22 | File name ≠ title | HOLD | `name_differs` |
| 23-27 | Author (real name or user name), BFC, licence or part type not defined | HOLD | `header_incomplete` (author, licence) |
| 28 | Primitives must be CCW | HOLD | — |
| 29, 35 | `!KEYWORDS` / `!CATEGORY` not allowed for this type | WARNING | — |
| 30 | Tab in the description | HOLD | — |
| 31 | Length of a `!HELP` line | WARNING | — |
| 32 | The word "new" or "old" in the description | WARNING | — |
| 34 | Invalid `!CATEGORY` entry | HOLD | — |
| 36-41 | Folders and prefixes: high resolution primitive in `48\`; primitive description without `_` or `~` (unless moved or obsolete); no `48\`, `8\`, `s\` for parts and primitives; sub-part in `s\` with a `~` description, without `_` or `=` | HOLD | — |
| 45 | Extension other than `.dat` | HOLD | — |
| 47 | Line endings other than CR LF | HOLD | — |
| 48, 60 | `!HISTORY` without brackets; wrong brackets (only `[]`) | HOLD / WARNING | — |
| 49, 50 | Non-scalable primitive scaled; scaled in a forbidden direction | HOLD | — |
| 51 | The first line after `BFC INVERTNEXT` is not of type 1 | HOLD | — |
| 52 | RGB value problem | HOLD | — |
| 53, 80 | A "~Moved to" file is used; "Moved to" number with an extension | HOLD | — drawn through its reference |
| 54 | Wrong BFC command | HOLD | — |
| 56, 57 | "Minifig Accessory" / "Figure Accessory" in the description | HOLD | — |
| 58 | Useless `INVERTNEXT` | WARNING | — |
| 59 | T-junction | WARNING | — |
| 61 | Alias description without `=` | HOLD | — |
| 65, 67 | Alias: only types 0 and 1, only colour 16 | HOLD | — |
| 73 | Mirrored studs | WARNING | — |
| 74 | Flat sub-file scaled in its flat direction | WARNING | — |
| 75 | Optional line with the same vertices as a line | HOLD | — |
| 76 | Leading or trailing zeros | HOLD | ✔ on writing |
| 77 | Overlapping triangle | WARNING | — |
| 78 | Line with the wrong number of arguments | HOLD | `bad_line` (type 1) |
| 79, 81 | End of the name ≠ declared `!LDRAW_ORG` type or qualifier | WARNING | — |

---

## 11. The Tessera model checker

| Code | Severity | Rules | Automatic fix |
|---|---|---|---|
| `missing_ref` | error | FMT-31, FMT-33, MPD-06 | — |
| `cycle` | error | FMT-34, guide no. 15 | — |
| `bad_line` | error | FMT-07, guide no. 78 | — |
| `unknown_color` | warning | COL-01, COL-04, LIB-18, guide no. 7 | — |
| `color_not_official` | warning | none (colours the part was made in) | nearest official colour |
| `degenerate` | warning | LIB-12, BFC-17, VAL-E33, guide no. 8 | — |
| `mirror_no_bfc` | warning | BFC-15, BFC-16 | adds `0 BFC INVERTNEXT` |
| `empty_step` | warning | FMT-50 | removes the empty step |
| `unplaced` | warning | MPD-05 | removes the sub-model |
| `off_grid` | info, warning when far off | LIB-10 (in spirit) | rounds to the LDU |
| `rounding_noise` | info | LIB-10 (in spirit) | cleans the matrix |
| `header_incomplete` | info | HDR-06, HDR-09, OMR-09, guide nos. 23-27 | — |
| `name_differs` | info | HDR-05, guide no. 22 | — |

The checks on how parts fit together are Tessera's own and match no LDraw rule:

| Code | Severity | Meaning | Automatic fix |
|---|---|---|---|
| `overlap` | info | two parts take the same room | moves the part, when a move is found |
| `stud_offset` | warning | studs that do not line up | moves the part, when a move is found |
| `not_seated` | info | a part resting off its studs | moves the part, when a move is found |
| `floating` | info | a part touching nothing | moves the part, when a move is found |
| `pin_in_cross` | warning | a pin in a cross hole | — |
| `axle_turned` | info | an axle turned in its cross hole | — |
| `hole_offset` | info | a pin or axle off the centre of its hole | moves the part, when a move is found |

### Checks to add (by interest for a **model** editor)

1. **BFC-02 / BFC-03**: at least one `0 BFC` before the first operational line, and a single `CERTIFY` at the top. Mostly useful for imported parts and MPD files.
2. **BFC-15**: `INVERTNEXT` before anything but a type 1 line, or before a part (guide nos. 51 and 58).
3. **FMT-32**: colour 24 on a type 1 line.
4. **MPD-04**: LDraw code before the first `0 FILE`.
5. **OMR-02 / OMR-09**: MPD name, presence of `!LDRAW_ORG Model`, exact `!LICENSE` and `!THEME` for a model meant for the OMR.
6. **OMR-07**: warn that a mirrored copy falsifies the part list in other software (Tessera counts it correctly).
7. For the **part editor** (`partedit`) only: FMT-42 to FMT-46, LIB-13 to LIB-17, VAL-E28 to VAL-E36, HDR-04, HDR-12, NUM-08.

---

## 12. Gaps, inconsistencies and open points

- **Line endings** (FMT-05, guide no. 47): the specification requires **CR LF** on writing but asks to read LF. Tessera keeps the line endings of the file it read, and writes LF in a new document: a new file meant for the OMR does not comply as it is.
- **Licence**: HDR-09 lists deprecated forms, yet the example 2622.dat in the source still uses them. The page does not reconcile the two.
- **Stickers**: the `stickerback` example (143 LDU → `072`) does not match the rounding described (143/20 = 7.15). Names cannot be computed reliably from the page alone.
- **`!COLOUR`**: `DITHER` is listed but never defined; the page has a typo ("01-Arr-2025").
- **Reference English**: the header of a translation file makes **Australian** English the neutral language.
- The reviewer's error guide is undated; some of its cells are truncated in the source (nos. 6, 37).
- Specifications marked "Draft" in the index (Introduction, General, Header META Commands, Patterned/Dual Moulded/TEXMAP Parts, Stickers) **have not been read**: they are not authoritative until ratified. Also not read: *Primitive Reference*, *Colour Definition Reference*, *Parts Library Policies and FAQ*, the statutes and legal pages.

## 13. Sources

All under `https://library.ldraw.org/documentation/` (the pages redirect to `https://www.ldraw.org/…`, article number given):

| § | Page | Revision |
|---|---|---|
| 1 | `ldraw-file-format/ldraw-file-format-specification` (218) | 1.0.2, 2012-04-29 |
| 2 | `ldraw-file-format/back-face-culling-bfc-language-extension` (415) | 2006-11-09 |
| 3 | `ldraw-file-format/multi-part-document-mpd-and-image-embedding-data-language-extension` (47) | 2, 2020-05-26 |
| 4 | `ldraw-file-format/category-and-keywords-language-extension` (340) | 1.7, 2022-11-18 |
| 5 | `ldraw-file-format/colour-definition-colour-language-extension` (299) | 2025-04-01 |
| 6 | `ldraw-file-format/texture-mapping-texmap-language-extension` (`texmap-spec`) | 2020-08-01 |
| 6a | `ldraw-file-format/avatar-language-extension` (`avatar-spec`); `ldraw-file-format/localisation-guideline` (559) | 1, 2024-06-19; 2010-01-06 |
| 7 | `ldraworg-official-parts-library-standards/official-library-header-specification` (398); `official-model-repository-omr-standards/official-model-repository-omr-specification` | 2025-02-21; 2023-11-22 |
| 8 | `ldraworg-official-parts-library-standards/official-library-part-number-specification` (`part-number-spec`) | 2, 2024-05-08 |
| 9 | `ldraworg-official-parts-library-standards/ldraworg-official-parts-library-specifications` (512); `ldraworg-library-sticker-box-standard` | 2.4, 2023-02-03; 2025-07-22 |
| 10 | `policies-and-procedures/parts-tracker-submit-validation-checks-and-automatic-corrections`; `quick-reference-guides/common-error-check-messages` | undated |
