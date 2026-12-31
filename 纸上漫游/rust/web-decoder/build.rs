//! Share the native decoder's geometry without linking Skia, audio or file I/O.
//! The source boundaries use named items, never line numbers. A moved boundary
//! must fail the rebuild rather than silently freeze the old animation math.
use std::{env, fs, path::PathBuf};

fn source(name: &str) -> String {
    let path = format!("../src/{name}.rs");
    println!("cargo:rerun-if-changed={path}");
    fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn between<'a>(src: &'a str, start: &str, stop: &str) -> &'a str {
    let start_at = src.find(start).unwrap_or_else(|| panic!("Missing {start}"));
    src[start_at..]
        .split_once(stop)
        .unwrap_or_else(|| panic!("Missing {stop} after {start}"))
        .0
}

fn main() {
    let lib = source("lib");
    let archive = source("archive");
    let render = source("render");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let helpers = between(&lib, "pub fn arr(", "pub fn get(");
    let tracks = between(&lib, "pub fn merge(", "pub fn root(");
    let labels = between(&archive, "pub fn safe(", "pub fn exists(");
    let card = between(&render, "#[derive(Clone)]\nstruct Card", "struct Weld {");
    fs::write(
        out.join("shared.rs"),
        format!("{helpers}\n{tracks}\nmod archive {{ use super::*; {labels} }}\n{card}"),
    )
    .unwrap();

    // Select the three purely mathematical blocks of Renderer::spread and
    // cards(). Skia backgrounds, weld painting and page strips stay in JS.
    let spread = between(&render, "    fn spread(", "    fn trail(");
    let camera = between(spread, "let shots =", "let plane =");
    let layers = between(spread, "let incoming =", "cards(c, &mut list");
    let cards = between(&render, "fn cards(", "fn tint(");
    let sort = between(cards, "let mut faces = vec![];", "let mut seen =");
    fs::write(
        out.join("spread.rs"),
        format!(
            r#"
            impl Movie {{
                fn spread(&self, i: usize, t: f64) -> Result<Frame<'_>> {{
                    let (w, h) = (WIDTH, HEIGHT);
                    {camera}
                    {layers}
                    {sort}
                    let cam = Camera {{
                        x: cx, y: cy, z: cz, distance: d,
                        angle: param("angle", 0.), pitch: param("pitch", 19.),
                        span: param("span", 6.65).max(0.01),
                    }};
                    Frame::project(cam, list, phase, project)
                }}
            }}
            "#
        ),
    )
    .unwrap();
}
