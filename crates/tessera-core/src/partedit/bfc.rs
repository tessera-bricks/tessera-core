//! Which way each line of a part is wound, from its `0 BFC` statements (LDPE: `getBFCorientationMap`).

use super::{Entry, PartDoc};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Winding {
    Ccw,
    Cw,
    /// No BFC certification: the winding means nothing.
    None,
}

impl PartDoc {
    /// Winding in force at each geometry line, by line id. `0 BFC CERTIFY [CCW|CW]` certifies (CCW
    /// unless said otherwise), `0 BFC CCW|CW` changes the winding from there on, `NOCERTIFY` removes
    /// the certification. Without a certification every line is [`Winding::None`].
    pub fn windings(&self) -> HashMap<u64, Winding> {
        let (mut certified, mut cw, mut out) = (false, false, HashMap::new());
        for e in &self.entries {
            match e {
                Entry::Raw(l) => {
                    let t: Vec<&str> = l.split_whitespace().collect();
                    if t.len() >= 3 && t[0] == "0" && t[1] == "BFC" {
                        for w in &t[2..] {
                            match *w {
                                "CERTIFY" => certified = true,
                                "NOCERTIFY" => certified = false,
                                "CW" => cw = true,
                                "CCW" => cw = false,
                                _ => {}
                            }
                        }
                    }
                }
                Entry::Prim(id, _, _) => {
                    out.insert(*id, if !certified { Winding::None } else if cw { Winding::Cw } else { Winding::Ccw });
                }
            }
        }
        out
    }
}
