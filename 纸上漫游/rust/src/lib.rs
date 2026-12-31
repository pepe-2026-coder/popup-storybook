pub use anyhow::{anyhow, bail, ensure, Context, Result};
pub use serde_json::{json, Value as V};
pub use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
pub mod archive;
#[cfg(not(target_os="android"))]
pub mod meter;
mod compact;
pub mod audio;
pub mod decoder;
mod ffi;
pub mod render;
pub mod rig;
pub mod stage;
pub mod vector;
pub use decoder::Decoder;
/// The editor and all decoders must agree on the maximum playback time.
pub const MAX_BOOK_SECONDS: usize = 30 * 60;
pub fn arr(x: &V) -> &[V] {
    x.as_array().map(|v| v.as_slice()).unwrap_or_default()
}
pub fn many(x: &V) -> &[V] {
    if x.is_object() {
        std::slice::from_ref(x)
    } else {
        arr(x)
    }
}
pub fn txt(x: &V) -> &str {
    x.as_str().unwrap_or_default()
}
pub fn yes(x: &V) -> bool {
    x.as_bool().unwrap_or(false)
}
pub fn num(x: &V, d: f64) -> f64 {
    x.as_f64().unwrap_or(d)
}
pub fn math(x: &V, k: &str, default: f64) -> f64 {
    num(&x[k], default)
}
pub fn get(p: &Path) -> Result<V> {
    let f = fs::read_to_string(p).with_context(|| format!("未找到 {}", p.display()))?;
    Ok(serde_json::from_str(f.trim_start_matches('\u{feff}'))?)
}
pub fn merge(a: &V, b: &V) -> V {
    let mut o = if a.is_object() { a.clone() } else { json!({}) };
    if let Some(m) = b.as_object() {
        for (k, v) in m {
            o[k] = v.clone()
        }
    }
    o
}
pub fn ease(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
pub fn anchor(x: &V, d: f64, s: &V) -> f64 {
    if let Some(a) = txt(x).strip_prefix('@') {
        let (k, o) = a.split_once(':').unwrap_or((a, "0"));
        return num(&s["_anchors"][k], 0.) + o.parse::<f64>().unwrap_or_default();
    }
    num(x, d) * math(s, "_seconds", 1.)
}
pub fn val(x: &V, d: f64, t: f64, s: &V) -> f64 {
    let a = arr(x);
    if a.is_empty() {
        return num(x, d);
    }
    let mut left = num(&a[0][1], d);
    let mut start = anchor(&a[0][0], 0., s);
    for pair in &a[1..] {
        let right = num(&pair[1], d);
        let end = anchor(&pair[0], 1., s);
        if t <= end {
            return left + (right - left) * ease((t - start) / (end - start).max(1e-9));
        }
        start = end;
        left = right;
    }
    left
}
pub fn root() -> Result<PathBuf> {
    if let Some(s) = std::env::var_os("PBOOK_HOME") {
        return Ok(s.into());
    }
    let exe = std::env::current_exe()?;
    for p in exe.ancestors().skip(1).take(5) {
        if p.join("pbook.ps1").is_file() || p.join("书架").is_dir() {
            return Ok(p.into());
        }
    }
    Ok(exe.parent().unwrap().to_owned())
}
pub fn entry(f: fn() -> Result<()>) {
    if let Err(e) = f() {
        eprintln!("{}", json!({"error":format!("{e:#}")}));
        std::process::exit(1)
    }
}
