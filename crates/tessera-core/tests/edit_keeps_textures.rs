//! The model editor writes back every line it does not change: the `!TEXMAP` blocks, the lines hidden
//! behind `0 !:` and the images of `!DATA`.

use tessera_core::{Document, Editor};

const TEXT: &str = "0 FILE main.ldr
0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 0 1 sticker.png
1 16 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat
0 !: 3 16 0 0 0 1 0 0 1 0 1
0 !TEXMAP END
1 4 40 0 0 1 0 0 0 1 0 0 0 1 3001.dat
0 STEP
0 FILE sub.ldr
1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat
0 !DATA sticker.png
0 !: iVBORw0KGgo=
";

#[test]
fn an_edit_leaves_the_other_lines_as_they_were() {
    assert_eq!(Document::from_text(TEXT).to_text(), TEXT);
    let mut ed = Editor::new(Document::from_text(TEXT));
    let second = ed.doc.parts().nth(1).unwrap().id;
    ed.edit(|d| d.set_color(second, 14));
    assert_eq!(ed.doc.to_text(), TEXT.replace("1 4 40 0 0", "1 14 40 0 0"));
}
