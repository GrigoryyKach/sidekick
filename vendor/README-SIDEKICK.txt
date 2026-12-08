egui_commonmark_backend 0.26.0 (MIT OR Apache-2.0), copied from crates.io, with one change: the copy button of code
blocks in src/elements.rs is drawn as a 28 px square with the theme's radius instead of a tiny frameless Button whose
size and place came from spacing values shared with all other markdown. Used through [patch.crates-io] in Cargo.toml.
