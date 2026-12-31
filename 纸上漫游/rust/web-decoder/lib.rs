//! Browser-facing geometric decoder. All animation is evaluated at scene time
//! by Rust. The caller owns drawing, captions, audio and cross-fades.
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use serde_json::{json, Value as V};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    f64::consts::PI,
};

#[allow(dead_code)]
#[path = "../src/rig.rs"]
mod rig;
#[path = "../src/stage.rs"]
mod stage;

const WIDTH: f64 = 1920.;
const HEIGHT: f64 = 1080.;
type P = (f64, f64);

// The native Card constructor uses only the width/height ratio. Use the
// visible, cropped bounds supplied by the exporter, never the full page size.
struct Art {
    asset: String,
    ratio: f64,
}
impl Art {
    fn bounds(&self) -> &Self {
        self
    }
    fn width(&self) -> f64 {
        self.ratio
    }
    fn height(&self) -> f64 {
        1.
    }
}

struct Movie {
    b: V,
    images: HashMap<String, Art>,
}

include!(concat!(env!("OUT_DIR"), "/shared.rs"));
include!(concat!(env!("OUT_DIR"), "/spread.rs"));

impl Movie {
    fn parse(data: &[u8]) -> Result<Self> {
        let mut b: V = serde_json::from_slice(data).context("无法解析分镜 JSON")?;
        let fps = math(&b, "fps", 24.);
        ensure!((1.0..=60.).contains(&fps) && fps.fract() == 0., "无效帧率");
        let shots = arr(&b["shots"]);
        ensure!((1..=180).contains(&shots.len()), "分镜数越界");
        for (i, s) in shots.iter().enumerate() {
            let seconds = math(s, "_seconds", 0.);
            ensure!(seconds > 0. && seconds <= 1800., "第 {} 幕时长无效", i + 1);
            ensure!(
                s["layers"].is_array() || s["layers"].is_null(),
                "图层应为数组"
            );
            for layer in arr(&s["layers"]) {
                ensure!(layer.is_object(), "图层应为对象");
                let sk = &layer["skeleton"];
                ensure!(sk.is_null() || sk.is_object(), "骨骼数据异常");
                if sk.is_object() {
                    // Bound limb lengths before IK computes its clamp range.
                    for node in arr(&sk["nodes"]) {
                        ensure!(
                            arr(&node["at"])
                                .iter()
                                .all(|v| num(v, f64::INFINITY).abs() < 1e100),
                            "骨骼偏移异常"
                        );
                    }
                }
            }
        }
        let ratios = b["ratios"].take();
        let mut images = HashMap::new();
        for (id, value) in ratios.as_object().context("缺少素材宽高比")? {
            let ratio = num(value, 0.);
            ensure!(!id.is_empty() && ratio > 0., "素材 {id} 的宽高比无效");
            images.insert(
                id.clone(),
                Art {
                    asset: id.clone(),
                    ratio,
                },
            );
        }
        Ok(Self { b, images })
    }

    fn scene(&self, i: usize, t: f64) -> Result<Frame<'_>> {
        let s = arr(&self.b["shots"]).get(i).context("幕序号越界")?;
        let duration = math(s, "_seconds", 0.);
        ensure!(
            t.is_finite() && (-1e-7..=duration + 1e-7).contains(&t),
            "幕内时间越界"
        );
        self.spread(i, t.clamp(0., duration))
    }
}

#[derive(Serialize)]
struct Camera {
    x: f64,
    y: f64,
    z: f64,
    angle: f64,
    pitch: f64,
    distance: f64,
    span: f64,
}

#[derive(Serialize)]
struct Projected<'a> {
    asset: &'a str,
    q: [P; 4],
    a: f64,
    joint: bool,
    weld: Option<String>,
    shadow: f64,
    sq: [P; 4],
    floor: [f64; 4],
    front: Option<Vec<P>>,
}

#[derive(Serialize)]
struct Frame<'a> {
    cam: Camera,
    cards: Vec<Projected<'a>>,
    turn: Option<f64>,
}

impl<'a> Frame<'a> {
    fn project(
        cam: Camera,
        list: Vec<Card<'a>>,
        turn: Option<f64>,
        project: impl Fn(f64, f64, f64) -> P,
    ) -> Result<Self> {
        ensure!(
            [
                cam.x,
                cam.y,
                cam.z,
                cam.angle,
                cam.pitch,
                cam.distance,
                cam.span
            ]
            .iter()
            .all(|n| n.is_finite()),
            "镜头参数越界"
        );
        let mut cards = Vec::with_capacity(list.len());
        let mut seen = HashSet::new();
        for group in list.chunk_by(|a, b| a.weld.is_some() && a.weld == b.weld) {
            let weld = if let Some((actor, name)) = &group[0].weld {
                ensure!(seen.insert((actor, name)), "融合组 {name} 之间插有其他图层");
                Some(format!("{actor}:{name}"))
            } else {
                None
            };
            for item in group {
                let q = item.corners.map(|(x, y, z)| project(x, y, z));
                let sq = item
                    .corners
                    .map(|(x, y, z)| project(x + 0.34 * y, 0.002, z - 0.44 * y));
                let (x, y) = project(item.x, 0.002, item.z);
                let radius = (project(item.x + item.w * 0.48, 0., item.z).0 - x).abs();
                let strength = item.shadow * item.a;
                let alpha = if item.joint || strength <= 0.001 {
                    0.
                } else {
                    0.085 * strength / (1. + 4. * item.y.max(0.))
                };
                let floor = [x, y, radius, alpha];
                // Interpolate the pocket lip in 3D, then project. Interpolating
                // screen corners directly would misalign a tilted pocket.
                let front: Option<Vec<P>> = item.front.as_ref().map(|(_, lip)| {
                    lip.iter()
                        .map(|&(u, v)| {
                            let weights = [(1. - u) * v, u * v, u * (1. - v), (1. - u) * (1. - v)];
                            let (mut x, mut y, mut z) = (0., 0., 0.);
                            for ((px, py, pz), f) in item.corners.into_iter().zip(weights) {
                                x += px * f;
                                y += py * f;
                                z += pz * f;
                            }
                            project(x, y, z)
                        })
                        .collect()
                });
                ensure!(
                    item.a.is_finite()
                        && item.shadow.is_finite()
                        && floor.iter().all(|n| n.is_finite())
                        && q.iter()
                            .chain(&sq)
                            .chain(front.iter().flatten())
                            .all(|(x, y)| x.is_finite() && y.is_finite()),
                    "素材 {} 投影越界",
                    item.im.asset
                );
                cards.push(Projected {
                    asset: &item.im.asset,
                    q,
                    a: item.a,
                    joint: item.joint,
                    weld: weld.clone(),
                    shadow: item.shadow,
                    sq,
                    floor,
                    front,
                });
            }
        }
        Ok(Self { cam, cards, turn })
    }
}

// One decoder per WASM instance. The caller writes only into the last
// allocation. Keep Vec ownership in Rust and never dereference a JS pointer.
#[derive(Default)]
struct Decoder {
    input: Vec<u8>,
    output: Vec<u8>,
    movie: Option<Movie>,
}
thread_local! {
    static DECODER: RefCell<Decoder> = RefCell::default();
}

fn reply(output: &mut Vec<u8>, value: Result<impl Serialize>) -> usize {
    output.clear();
    if let Err(error) = value.and_then(|v| Ok(serde_json::to_writer(&mut *output, &v)?)) {
        output.clear();
        let _ = serde_json::to_writer(&mut *output, &json!({"error":format!("{error:#}")}));
    }
    output.as_ptr() as usize
}

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> usize {
    DECODER.with_borrow_mut(|d| {
        d.input.clear();
        if n == 0 || n > 64 * 1024 * 1024 || d.input.try_reserve_exact(n).is_err() {
            return 0;
        }
        d.input.resize(n, 0);
        d.input.as_mut_ptr() as usize
    })
}

#[no_mangle]
pub extern "C" fn init(ptr: usize, n: usize) -> usize {
    DECODER.with_borrow_mut(|d| {
        d.movie = None;
        let data = std::mem::take(&mut d.input);
        let parsed = if n == 0 || n != data.len() || ptr != data.as_ptr() as usize {
            Err(anyhow::anyhow!("输入地址或长度无效"))
        } else {
            Movie::parse(&data)
        };
        let status = parsed.map(|movie| {
            d.movie = Some(movie);
            json!({"ok":true})
        });
        reply(&mut d.output, status)
    })
}

#[no_mangle]
pub extern "C" fn scene(i: usize, t: f64) -> usize {
    DECODER.with_borrow_mut(|d| {
        let result = d
            .movie
            .as_ref()
            .context("请先初始化分镜")
            .and_then(|m| m.scene(i, t));
        reply(&mut d.output, result)
    })
}

// Optional inspector diagnostics. Never paid for during ordinary playback.
#[no_mangle]
pub extern "C" fn pose(i:usize,t:f64)->usize {
    DECODER.with_borrow_mut(|d| {
        let result=(||->Result<V>{
            let m=d.movie.as_ref().context("请先初始化分镜")?;
            let s=arr(&m.b["shots"]).get(i).context("幕序号越界")?;
            let u=t/math(s,"_seconds",1.);
            ensure!((0.0..=1.).contains(&u),"幕内时间越界");
            let rows=stage::resolve(arr(&s["layers"]),s,t)?;
            let mut out=json!({});
            for (j,row) in rows.iter().enumerate(){
                if row["skeleton"].is_object(){
                    out[j.to_string()]=rig::inspect(&row["skeleton"],u)?;
                }
            }
            Ok(out)
        })();
        reply(&mut d.output,result)
    })
}

#[no_mangle]
pub extern "C" fn len() -> usize {
    DECODER.with_borrow(|d| d.output.len())
}
