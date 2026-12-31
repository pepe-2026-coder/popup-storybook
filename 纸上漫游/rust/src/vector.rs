//! Native vector assets shared by the editor, proof renderer and standalone player.
use super::*;
use skia_safe as sk;
use skia_safe::Contains;
pub const MAX_BYTES: usize = 4 << 20;
pub fn path(d: &str) -> Result<sk::Path> {
    ensure!(
        d.starts_with('M')
            && d.len() <= 256_000
            && d.bytes()
                .all(|b| b.is_ascii_digit() || b"MLQCZ E.e+-,\t\r\n".contains(&b)),
        "路径仅支持绝对坐标 M L Q C Z"
    );
    let mut p = sk::Path::from_svg(d).context("路径格式有误")?;
    ensure!(
        p.is_finite() && p.count_points() >= 2 && p.count_points() <= 16000,
        "路径为空或节点过多"
    );
    let b = p.bounds();
    ensure!(
        [b.left, b.top, b.right, b.bottom]
            .iter()
            .all(|v| v.abs() <= 100000.0),
        "路径坐标过大"
    );
    p.set_fill_type(sk::PathFillType::EvenOdd);
    Ok(p)
}

fn color(v: &V) -> Result<Option<sk::Color>> {
    if v.is_null() || v == "none" {
        return Ok(None);
    }
    let hex = txt(v).strip_prefix('#').context("颜色请用 #RRGGBB")?;
    ensure!(
        hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()),
        "颜色请用 #RRGGBB"
    );
    Ok(Some(sk::Color::new(
        0xff000000 | u32::from_str_radix(hex, 16)?,
    )))
}

fn dimension(n: &V) -> Result<i32> {
    let x = n.as_u64().unwrap_or(0);
    ensure!((16..=4096).contains(&x), "画板边长范围为 16 至 4096 像素");
    Ok(x as i32)
}

#[derive(Clone)]
pub struct Shape {
    pub path: sk::Path,
    pub fill: Option<sk::Color>,
    pub stroke: Option<sk::Color>,
    pub sw: f32,
    pub paper: bool,
    closed: bool,
}

// A single deterministic tile in drawing coordinates. Both the ordinary
// shape and every contour of a weld use the same opaque fill shader.
pub fn paper_tile() -> &'static sk::Image {
    static TILE: std::sync::OnceLock<sk::Image> = std::sync::OnceLock::new();
    TILE.get_or_init(|| {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(98261);
        let mut surface = sk::surfaces::raster_n32_premul((256, 256)).unwrap();
        let c = surface.canvas();
        c.clear(sk::Color::TRANSPARENT);
        let mut p = sk::Paint::default();
        p.set_anti_alias(true).set_stroke_cap(sk::PaintCap::Round);
        for _ in 0..31500 {
            let x = rng.gen_range(0.0f32..256.0);
            let y = rng.gen_range(0.0f32..256.0);
            let a = rng.gen_range(0.0f32..std::f32::consts::TAU);
            let len = rng.gen_range(0.6f32..4.8);
            let (dx, dy) = (len * a.cos(), len * a.sin() * 0.78);
            let light = rng.gen_bool(0.54);
            p.set_color(if light {
                sk::Color::from_argb(48, 255, 253, 230)
            } else {
                sk::Color::from_argb(22, 100, 43, 15)
            })
            .set_stroke_width(rng.gen_range(0.45..1.45));
            c.draw_line((x, y), (x + dx, y + dy), &p);
        }
        surface.image_snapshot()
    })
}
pub(crate) fn paper_paint(paint: &mut sk::Paint, color: sk::Color) {
    if let Some(shader) = paper_tile().to_shader(
        (sk::TileMode::Repeat, sk::TileMode::Repeat),
        sk::FilterMode::Linear,
        None,
    ) {
        paint.set_shader(sk::shaders::blend(
            sk::BlendMode::SrcOver,
            sk::shaders::color(color),
            shader,
        ));
    }
}
impl Shape {
    pub fn paint(&self, c: &sk::Canvas, tint: Option<u32>) {
        let mut paint = sk::Paint::default();
        paint.set_anti_alias(true);
        let tint = tint.map(|v| sk::Color::new(0xff000000 | v));
        if let Some(color) = tint.or(self.fill).filter(|_| self.fill.is_some()) {
            paint.set_color(color);
            if self.paper && tint.is_none() {
                paper_paint(&mut paint, color)
            }
            c.draw_path(&self.path, &paint);
            paint.set_shader(None);
        }
        if let Some(color) = self.stroke {
            paint
                .set_color(tint.unwrap_or(color))
                .set_style(sk::PaintStyle::Stroke)
                .set_stroke_width(self.sw)
                .set_stroke_join(sk::PaintJoin::Round)
                .set_stroke_cap(sk::PaintCap::Round);
            c.draw_path(&self.path, &paint);
        }
    }
}
pub struct Drawing {
    pub page: sk::Rect,
    pub bounds: sk::Rect,
    pub layers: Vec<Shape>,
}
impl Drawing {
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        ensure!(data.len() <= MAX_BYTES, "矢量文件过大");
        Self::new(&serde_json::from_slice(data)?)
    }
    pub fn new(doc: &V) -> Result<Self> {
        ensure!(
            doc["version"] == 1 && doc["layers"].is_array(),
            "画稿格式不正确"
        );
        let name = archive::label(txt(&doc["name"]))?;
        ensure!(
            doc["paper"].is_null() || doc["paper"].is_boolean(),
            "paper 需为布尔值"
        );
        ensure!(name.chars().count() <= 60, "画稿名最多 60 字");
        ensure!(
            arr(&doc["layers"]).len() <= 512 && serde_json::to_vec(doc)?.len() <= MAX_BYTES - 1024,
            "画稿过大，最多 512 层、约 4 MB"
        );
        let page = sk::Rect::from_wh(
            dimension(&doc["width"])? as f32,
            dimension(&doc["height"])? as f32,
        );
        let mut bounds = sk::Rect::default();
        let mut layers = vec![];
        for layer in arr(&doc["layers"]) {
            ensure!(txt(&layer["name"]).chars().count() <= 90, "图层名过长");
            let p = path(txt(&layer["d"]))?;
            let fill = color(&layer["fill"])?;
            let stroke = color(&layer["stroke"])?;
            let sw = math(layer, "sw", 2.) as f32;
            ensure!((0.0..=256.).contains(&sw), "描边宽度应在 0 到 256 之间");

            ensure!(
                layer["name"].is_string()
                    && (layer["sw"].is_null() || layer["sw"].is_number())
                    && (layer["hidden"].is_null() || layer["hidden"].is_boolean()),
                "图层字段不正确"
            );
            let stroke = stroke.filter(|_| sw > 0.);
            if yes(&layer["hidden"]) || fill.is_none() && stroke.is_none() {
                continue;
            }
            let pad = if stroke.is_some() { sw / 2. } else { 0. };
            let area = p.compute_tight_bounds().with_outset((pad, pad));
            bounds.join(area);
            let closed = txt(&layer["d"])
                .split('M')
                .skip(1)
                .all(|s| s.trim_end().ends_with('Z'));
            layers.push(Shape {
                path: p,
                fill,
                stroke,
                sw,
                paper: yes(&doc["paper"]),
                closed,
            });
        }
        if !bounds.intersect(page) {
            bounds = sk::Rect::default()
        }
        Ok(Self {
            page,
            bounds,
            layers,
        })
    }
    pub fn visible(&self) -> Result<()> {
        ensure!(!self.bounds.is_empty(), "矢量图形不可见或在画板外");
        Ok(())
    }
    pub fn skin(&self) -> Result<&Shape> {
        ensure!(
            self.layers.len() == 1,
            "同组融合的每个部件必须是一层闭合矢量图形，花纹请独立分层"
        );
        let s = &self.layers[0];
        ensure!(
            s.closed && s.fill.is_some() && self.page.contains(s.path.compute_tight_bounds()),
            "融合需要位于画板内、有填充的闭合路径"
        );
        Ok(s)
    }
    pub fn draw(&self, c: &sk::Canvas, tint: Option<u32>) {
        c.save();
        c.clip_rect(self.page, None, true);
        for l in &self.layers {
            l.paint(c, tint)
        }
        c.restore();
    }
    pub fn preview(&self) -> Result<sk::Image> {
        let mut surface =
            sk::surfaces::raster_n32_premul((self.page.width() as i32, self.page.height() as i32))
                .context("画板创建失败")?;
        surface.canvas().clear(sk::Color::TRANSPARENT);
        self.draw(surface.canvas(), None);
        Ok(surface.image_snapshot())
    }
}
