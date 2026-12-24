# One file per problem

A part for each thing the part editor reports (listed in `docs/PART_CHECKS.md` in the `tessera-studio` repository). Each
file has its problem and no other; `00-all.dat` gathers those of the geometry. `partedit_checks.rs`
holds them to it.

Open one with `tessera-studio part <file.dat>`. T-junctions, what is written twice and covering
surfaces (15 to 19) need "Check all". Sub-files not found or renamed need the LDraw library.
