use super::*;
use sk::{
    Canvas, Color, Data, FilterMode, Font, IRect, Image, Matrix, Paint, Point, Rect, Typeface,
};
use skia_safe as sk;
use std::f64::consts::PI;
type P = (f64, f64);
fn point(p: P) -> Point {
    Point::new(p.0 as f32, p.1 as f32)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)
}
fn ink(rgb: u32, a: f64) -> Paint {
    let mut p = Paint::default();
    p.set_color(Color::from_argb(
        (a.clamp(0., 1.) * 255.) as u8,
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ))
    .set_anti_alias(true);
    p
}
fn shade(c: &Canvas, r: Rect, y1: f64, y2: f64, a: u32, b: u32) {
    let mut p = Paint::default();
    p.set_shader(sk::gradient_shader::linear(
        (point((0., y1)), point((0., y2))),
        [Color::new(a), Color::new(b)].as_slice(),
        None,
        sk::TileMode::Clamp,
        None,
        None,
    ));
    c.draw_rect(r, &p);
}
fn poly(c: &Canvas, ps: &[P], p: &Paint) {
    let mut path = sk::Path::new();
    path.move_to(point(ps[0]));
    for v in &ps[1..] {
        path.line_to(point(*v));
    }
    path.close();
    c.draw_path(&path, p);
}
fn mapped(c: &Canvas, img: &Image, q: [P; 4], a: f64, color: Option<u32>) {
    if a <= 0.001 {
        return;
    }
    let (w, h) = (img.width() as f64, img.height() as f64);
    if let Some(m) = Matrix::from_poly_to_poly(
        &[(0., 0.), (w, 0.), (w, h), (0., h)].map(point),
        &q.map(point),
    ) {
        let mut p = ink(0xffffff, a);
        if let Some(col) = color {
            p.set_color_filter(sk::color_filters::blend(
                Color::new(0xff000000 | col),
                sk::BlendMode::SrcIn,
            ));
        }
        c.save();
        c.concat(&m);
        c.draw_image_with_sampling_options(img, (0., 0.), FilterMode::Linear, Some(&p));
        c.restore();
    }
}
fn draw(c: &Canvas, img: &Image, r: Rect) {
    c.draw_image_rect_with_sampling_options(img, None, r, FilterMode::Linear, &Paint::default());
}
pub fn decode(raw: &[u8]) -> Result<Image> {
    let im = Image::from_encoded(Data::new_copy(raw)).context("图片格式不符")?;
    ensure!(
        (im.width() as i64) * (im.height() as i64) <= 32000000,
        "图片过大"
    );
    im.make_raster_image(None, None).context("解码图片失败")
}
fn subset(im: &Image, q: IRect) -> Result<Image> {
    im.make_subset(None, q, Default::default())
        .context("图集区域无效")
}
pub fn picture(base: &Path, v: &V, trim: bool) -> Result<Image> {
    let rel = v.as_str().unwrap_or(txt(&v["file"]));
    let raw = fs::read(archive::exists(base, rel)?)?;
    let im = if rel.ends_with(".pvec") {
        vector::Drawing::from_bytes(&raw)?.preview()?
    } else {
        decode(&raw)?
    };
    cutout(im, v, trim)
}
pub fn cutout(mut im: Image, v: &V, trim: bool) -> Result<Image> {
    if let Some(r) = v["rect"].as_array() {
        ensure!(r.len() == 4, "图集坐标错误");
        let a = |i: usize| num(&r[i], 0.) as i32;
        im = subset(&im, IRect::new(a(0), a(1), a(2), a(3)))?;
    }
    if trim {
        let (w, h) = (im.width(), im.height());
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let info = sk::ImageInfo::new_n32_premul((w, h), None);
        ensure!(
            im.read_pixels(
                &info,
                &mut pixels,
                w as usize * 4,
                (0, 0),
                sk::image::CachingHint::Allow
            ),
            "读图失败"
        );
        let (mut l, mut r, mut a, mut b) = (w, 0, h, 0);
        for (i, p) in pixels.chunks_exact(4).enumerate() {
            if p[3] > 96 {
                let x = i as i32 % w;
                let y = i as i32 / w;
                l = l.min(x);
                r = r.max(x);
                a = a.min(y);
                b = b.max(y)
            }
        }
        ensure!(l <= r, "纸件全透明");
        im = subset(
            &im,
            IRect::new(0.max(l - 2), 0.max(a - 2), w.min(r + 3), h.min(b + 3)),
        )?;
    }
    Ok(im)
}
pub fn jpeg(im: &Image, q: u32) -> Result<Vec<u8>> {
    #[allow(deprecated)]
    let data = im
        .encode_to_data_with_quality(sk::EncodedImageFormat::JPEG, q)
        .context("JPEG 编码失败")?;
    Ok(data.as_bytes().to_vec())
}
pub fn road(s: f64) -> f64 {
    0.78 * (PI * s / 12.).sin() + 0.17 * (PI * s / 6. + 0.75).sin()
}
pub fn forward(v: &[(f64, f64)], t: f64) -> f64 {
    let i = v
        .partition_point(|p| p.0 <= t)
        .saturating_sub(1)
        .min(v.len() - 2);
    let slope = |i: usize| {
        let j = i.min(v.len() - 2);
        (v[j + 1].1 - v[j].1) / (v[j + 1].0 - v[j].0).max(1e-6)
    };
    let tan = |j: usize| {
        let (l, r) = (slope(j.saturating_sub(1)), slope(j));
        if l * r <= 0. {
            0.
        } else {
            2. * l * r / (l + r)
        }
    };
    let ((a, x), (b, y)) = (v[i], v[i + 1]);
    let u = ((t - a) / (b - a).max(1e-6)).clamp(0., 1.);
    x + (y - x) * ease(u) + (b - a) * u * (1. - u) * ((1. - u) * tan(i) - u * tan(i + 1))
}
enum Art {
    Raster(Image),
    // SkPath is Send but not Sync. Keep paths protected across decoder workers.
    Vector(Rect, std::sync::Mutex<vector::Drawing>),
}
impl Art {
    fn bounds(&self) -> Rect {
        match self {
            Self::Raster(im) => Rect::from_wh(im.width() as f32, im.height() as f32),
            Self::Vector(bounds, _) => *bounds,
        }
    }
    fn skin(&self) -> Result<vector::Shape> {
        match self {
            Self::Vector(_, v) => Ok(v.lock().unwrap_or_else(|e| e.into_inner()).skin()?.clone()),
            _ => bail!("weld 只能绑定到矢量部件"),
        }
    }
}

#[derive(Clone)]
struct Card<'a> {
    front: Option<(f64, Vec<P>)>,
    joint: bool,
    im: &'a Art,
    weld: Option<(usize, String)>,
    order: f64,
    shadow: f64,
    a: f64,
    x: f64,
    y: f64,
    z: f64,
    w: f64,
    corners: [(f64, f64, f64); 4],
}
impl<'a> Card<'a> {
    fn new(
        im: &'a Art,
        actor: usize,
        v: &V,
        s: &V,
        t: f64,
        pos: Option<(f64, f64)>,
        open: f64,
        alpha: f64,
    ) -> Self {
        let get = |k: &str, d| val(&v[k], d, t, s);
        let (x, z) = pos.unwrap_or_else(|| (get("x", 0.), get("z", 0.)));
        let (mut y, h) = (get("y", 0.), get("h", 2.));
        let w = get(
            "width",
            h * im.bounds().width() as f64 / im.bounds().height() as f64,
        );
        let mut lean = get("lean", 0.).to_radians();
        let angle = get("angle", 0.).to_radians();
        let rise = (get("hinge", 90.) * open).to_radians();
        let hop = &v["hop"];
        if hop.is_array() {
            let (a, b) = (anchor(&hop[0], 0., s), anchor(&hop[1], 1., s));
            if a < t && t < b {
                let phase = (t - a) / (b - a) * num(&hop[2], 3.);
                let u = phase.fract();
                y += 4. * num(&hop[3], 0.16) * u * (1. - u);
                lean += 3.5f64.to_radians() * (PI * phase).sin()
            }
        }
        // A held object and its owner's vertical offset fold around the same page hinge.
        let lift = if v["stack"].is_number()
            || v["stack"].is_array()
            || v["_joint"].is_array()
            || yes(&v["foldY"])
        {
            let y0 = y;
            y = 0.;
            y0
        } else {
            0.
        };
        let corners = [(-0.5, 1.), (0.5, 1.), (0.5, 0.), (-0.5, 0.)].map(|(i, j)| {
            let sign = if yes(&v["flip"]) { -1. } else { 1. };
            let u = w * (i + 0.5 - num(&v["pivot"][0], 0.5)) * sign;
            let b = h * (j - num(&v["pivot"][1], 0.));
            let dx = u * lean.cos() + b * lean.sin() + num(&v["_joint"][0], 0.);
            let dy = lift + b * lean.cos() - u * lean.sin() + num(&v["_joint"][1], 0.);
            let dz = -dy * rise.cos();
            (
                x + dx * angle.cos() + dz * angle.sin(),
                y + dy * rise.sin(),
                z + dz * angle.cos() - dx * angle.sin(),
            )
        });
        let order = get("stack", get("order", z)) + math(v, "_localOrder", 0.) * 0.00001;
        let front = v["pocket"]["front"].as_f64().map(|rank| {
            let mut mouth: Vec<_> = arr(&v["pocket"]["lip"])
                .iter()
                .take(24)
                .map(|p| (num(&p[0], 0.), num(&p[1], 0.)))
                .collect();
            if mouth.is_empty() {
                mouth = vec![(0., 0.7), (1., 0.7)]
            }
            mouth.extend([(1., 0.), (0., 0.)]);
            (rank, mouth)
        });
        Self {
            front,
            joint: v["_joint"].is_array(),
            im,
            weld: v["_weld"]
                .as_str()
                .filter(|_| v["_joint"].is_array())
                .map(|key| (actor, key.to_owned())),
            order,
            shadow: get("shadow", 0.85),
            a: get("opacity", 1.) * alpha,
            x,
            y,
            z,
            w,
            corners,
        }
    }
}

// Near-coincident cubic arcs at a hinge can cause PathOps to drop whole
// contours. Union the *coverage* of opaque vector shapes instead. Paint all
// borders first, then each interior with its own stroke excluded. The outer
// group layer, not individual pieces, owns opacity and shadow.
struct Weld {
    paths: Vec<sk::Path>,
    paper: bool,
    fill: Color,
    stroke: Option<Color>,
    sw: f32,
}
impl Weld {
    // Paths have already been transformed into the first part's coordinates.
    // A bent joint and its outline can reach well outside that part's page.
    fn layer_bounds(&self) -> Rect {
        let mut area = Rect::default();
        for path in &self.paths {
            area.join(*path.bounds());
        }
        let pad = if self.stroke.is_some() { self.sw * 0.5 } else { 0. };
        area.with_outset((pad, pad))
    }

    fn paint(&self, c: &Canvas, tint: Option<u32>) {
        let mut paint = Paint::default();
        let tint = tint.map(|v| Color::new(0xff000000 | v));
        paint
            .set_anti_alias(true)
            .set_color(tint.unwrap_or(self.fill));
        if self.paper && tint.is_none() { vector::paper_paint(&mut paint,self.fill); }
        let Some(edge) = self.stroke else {
            for p in &self.paths {
                c.draw_path(p, &paint);
            }
            return;
        };
        let mut stroke = Paint::default();
        stroke
            .set_anti_alias(true)
            .set_color(tint.unwrap_or(edge))
            .set_style(sk::PaintStyle::Stroke)
            .set_stroke_width(self.sw)
            .set_stroke_join(sk::PaintJoin::Round)
            .set_stroke_cap(sk::PaintCap::Round);
        for p in &self.paths {
            c.draw_path(p, &paint);
            c.draw_path(p, &stroke);
        }
        if tint.is_some() || edge == self.fill {
            return;
        }
        for p in &self.paths {
            let mut border = sk::Path::new();
            c.save();
            if sk::path_utils::fill_path_with_paint(
                p,
                &stroke,
                &mut border,
                None,
                Some(c.local_to_device_as_3x3()),
            ) {
                c.clip_path(&border, sk::ClipOp::Difference, true);
            }
            c.draw_path(p, &paint);
            c.restore();
        }
    }
}

// All joints of one actor lie on the same folding page plane. Work in the
// first part's local coordinates before projection, including mirrored poses.
// The same contour can then cast a single shadow and be viewed from either camera.
impl Card<'_> {
    fn relative(&self, other: &Card) -> Result<Matrix> {
        let (x, y, z) = self.corners[0];
        let axis = |(a, b, c): (f64, f64, f64)| (a - x, b - y, c - z);
        let dot = |(u, v, w): (f64, f64, f64), (a, b, c): (f64, f64, f64)| u * a + v * b + w * c;
        let u = axis(self.corners[1]);
        let v = axis(self.corners[3]);
        let r = self.im.bounds();
        let target = other.corners.map(|p| {
            let d = axis(p);
            Point::new(
                r.left + r.width() * (dot(u, d) / dot(u, u)) as f32,
                r.top + r.height() * (dot(v, d) / dot(v, v)) as f32,
            )
        });
        Matrix::from_poly_to_poly(&other.im.bounds().to_quad(None)[..3], &target[..3])
            .context("关节平面变换失败")
    }
    fn union(parts: &[Self]) -> Result<Option<Weld>> {
        let first = &parts[0];
        if first.weld.is_none() {
            return Ok(None);
        }
        let merged = first.im.skin()?;
        let mut nodes = merged.path.count_points();
        if parts.len() == 1 || first.w.abs() < 1e-7 {
            return Ok(None);
        }
        let mut paths = vec![merged.path];
        for next in &parts[1..] {
            let skin = next.im.skin()?;
            nodes += skin.path.count_points();
            ensure!(nodes <= 6000, "融合轮廓过于复杂，请简化路径");
            ensure!(
                skin.fill == merged.fill && skin.stroke == merged.stroke,
                "同组 weld 的填充和描边颜色须一致"
            );
            paths.push(skin.path.with_transform(&first.relative(next)?));
        }
        Ok(Some(Weld {
            paths,
            paper: merged.paper,
            fill: merged.fill.context("融合部件缺少填色")?,
            stroke: merged.stroke,
            sw: merged.sw,
        }))
    }
    fn paint(&self, c: &Canvas, q: [P; 4], a: f64, tint: Option<u32>, skin: Option<&Weld>) {
        if a <= 0.001 {
            return;
        }
        match self.im {
            Art::Raster(im) => mapped(c, im, q, a, tint),
            Art::Vector(bounds, art) => {
                if let Some(matrix) =
                    Matrix::from_poly_to_poly(&bounds.to_quad(None), &q.map(point))
                {
                    c.save();
                    c.concat(&matrix);
                    if a < 1. {
                        // Composite the whole part once, but avoid a full-screen
                        // offscreen surface for each shadow, outline and fade.
                        let area = skin.map_or(*bounds, Weld::layer_bounds);
                        c.save_layer_alpha_f(area.with_outset((1., 1.)), a as f32);
                    }
                    if let Some(s) = skin {
                        s.paint(c, tint)
                    } else {
                        art.lock().unwrap_or_else(|e| e.into_inner()).draw(c, tint)
                    }
                    if a < 1. {
                        c.restore();
                    }
                    c.restore();
                }
            }
        }
    }
}
fn cards(
    c: &Canvas,
    list: &mut Vec<Card>,
    project: impl Fn(f64, f64, f64) -> P,
    h: f64,
) -> Result<()> {
    let mut faces = vec![];
    for obj in list.iter_mut() {
        if let Some((rank, lip)) = obj.front.take() {
            let mut front = obj.clone();
            front.order = rank;
            front.front = Some((rank, lip));
            front.shadow = 0.;
            front.joint = true;
            faces.push(front);
        }
    }
    list.extend(faces);
    list.sort_by(|a, b| a.order.total_cmp(&b.order));
    let mut seen = std::collections::HashSet::new();
    let mut batches = vec![];
    for parts in list.chunk_by(|a, b| a.weld.is_some() && a.weld == b.weld) {
        if let Some(id) = &parts[0].weld {
            ensure!(
                seen.insert(id),
                "融合组 {} 之间插有其他图层，请将同组部件的 order 排在一起",
                id.1
            );
        }
        batches.push((&parts[0], Card::union(parts)?));
    }
    for (item, skin) in &batches {
        let a = item.shadow * item.a;
        if a <= 0.001 {
            continue;
        }
        item.paint(
            c,
            item.corners
                .map(|(x, y, z)| project(x + 0.34 * y, 0.002, z - 0.44 * y)),
            a * 0.24,
            Some(0x48311e),
            skin.as_ref(),
        );
        if item.joint {
            continue;
        }
        let (x, y) = project(item.x, 0.002, item.z);
        let radius = (project(item.x + item.w * 0.48, 0., item.z).0 - x).abs();
        for i in 1..=5 {
            let r = radius * i as f64 / 5.;
            let v = (h * 0.008).max(radius * 0.12) * i as f64 / 5.;
            c.draw_oval(
                rect(x - r, y - v, 2. * r, 2. * v),
                &ink(0x442713, 0.085 * a / (1. + 4. * item.y.max(0.))),
            );
        }
    }
    for (item, skin) in &batches {
        let q = item.corners.map(|(x, y, z)| project(x, y, z));
        let d = h / 430.;
        if !item.joint {
            item.paint(
                c,
                q.map(|(x, y)| (x + d, y + 1.45 * d)),
                item.a * 0.88,
                Some(0x874e29),
                skin.as_ref(),
            );
            item.paint(
                c,
                q.map(|(x, y)| (x - 0.46 * d, y - 0.7 * d)),
                item.a,
                Some(0xfff1c2),
                skin.as_ref(),
            );
        }
        if let Some((_, lip)) = &item.front {
            let mut mask = sk::Path::new();
            for (i, &(u, v)) in lip.iter().enumerate() {
                let (mut x, mut y, mut z) = (0., 0., 0.);
                for ((px, py, pz), f) in item.corners.into_iter().zip([
                    (1. - u) * v,
                    u * v,
                    u * (1. - v),
                    (1. - u) * (1. - v),
                ]) {
                    x += px * f;
                    y += py * f;
                    z += pz * f;
                }
                if i == 0 {
                    mask.move_to(point(project(x, y, z)));
                } else {
                    mask.line_to(point(project(x, y, z)));
                }
            }
            mask.close();
            c.save();
            c.clip_path(&mask, None, true);
            item.paint(c, q, item.a, None, skin.as_ref());
            c.restore();
        } else {
            item.paint(c, q, item.a, None, skin.as_ref());
        }
    }
    Ok(())
}
fn tint(c: &Canvas, s: &V, t: f64) {
    if let Ok(code) = u32::from_str_radix(txt(&s["tint"][0]).trim_start_matches('#'), 16) {
        c.draw_paint(&ink(code, val(&s["tint"][1], 0., t, s)));
    }
}
fn face(name: &str, default: &str) -> Result<Typeface> {
    let mgr = sk::FontMgr::new();
    #[cfg(target_os = "android")]
    if let Some(f) = mgr.match_family_style_character(
        "sans-serif", sk::FontStyle::normal(), &["zh-Hans"], '米' as i32,
    ) {
        return Ok(f);
    }
    for key in [
        name,
        default,
        "Microsoft YaHei",
        "SimSun",
        "Noto Sans CJK SC",
        #[cfg(target_os = "linux")]
        "WenQuanYi Micro Hei",
    ] {
        if !key.is_empty() {
            if let Some(f) = mgr.match_family_style(key, sk::FontStyle::normal()) {
                return Ok(f);
            }
        }
    }
    bail!("缺少中文字体")
}
fn text(
    c: &Canvas,
    face: &Typeface,
    s: &str,
    x: f64,
    y: f64,
    sz: f64,
    width: f64,
    title: bool,
    a: f64,
) {
    if a < 0.001 || s.is_empty() {
        return;
    }
    let mut font = Font::new(face.clone(), sz as f32);
    font.set_subpixel(true);
    let size = sz * (width / (font.measure_str(s, None).0 as f64).max(1.)).min(1.);
    font.set_size(size as f32);
    let cx = x - font.measure_str(s, None).0 as f64 / 2.;
    let layers: &[(f64, u32, f64)] = if title {
        &[
            (0.064, 0x7a4424, 0.112),
            (0., 0xffe7a6, 0.108),
            (0., 0xfff4cd, 0.071),
            (0., 0xa33823, 0.019),
            (0., 0x972a1b, 0.),
        ]
    } else {
        &[
            (0.045, 0x281811, 0.139),
            (0., 0xfff2d5, 0.012),
            (0., 0xfff5d9, 0.),
        ]
    };
    for &(dy, col, line) in layers {
        let mut p = ink(col, a);
        if line > 0. {
            p.set_style(sk::PaintStyle::Stroke)
                .set_stroke_width((size * line) as f32)
                .set_stroke_join(sk::paint::Join::Round);
        }
        c.draw_str(s, point((cx, y + dy * size)), &font, &p);
    }
}
pub struct Renderer {
    pub b: V,
    pub m: V,
    images: HashMap<String, Art>,
    skies: HashMap<String, Image>,
    paper: Image,
    back: Image,
    meadow: Image,
    font: Typeface,
    heading: Typeface,
    base: PathBuf,
    decor: Vec<Vec<V>>,
}
impl Renderer {
    pub fn new(spec: &V, base: &Path) -> Result<Self> {
        let (mut b, m) = audio::plan(spec, base)?;
        let mut images = HashMap::new();
        let mut skies = HashMap::new();
        let mut cache = HashMap::new();
        let mut pixels = 0u64;
        for kind in ["assets", "skies"] {
            let trim = kind == "assets";
            for (k, v) in spec[kind].as_object().context("检查图层和天空")? {
                let rel = v.as_str().unwrap_or(txt(&v["file"]));
                if trim && rel.ends_with(".pvec") {
                    ensure!(v["rect"].is_null(), "矢量图不支持图集裁片");
                    let raw = fs::read(archive::exists(base, rel)?)?;
                    let drawing = vector::Drawing::from_bytes(&raw)?;
                    drawing.visible()?;
                    images.insert(
                        k.clone(),
                        Art::Vector(drawing.bounds, std::sync::Mutex::new(drawing)),
                    );
                    continue;
                }
                if !cache.contains_key(rel) {
                    let im = picture(base, &json!(rel), false)?;
                    pixels += im.width() as u64 * im.height() as u64;
                    ensure!(pixels <= 180_000_000, "图片总像素过高");
                    cache.insert(rel.to_owned(), im);
                }
                let im = cutout(cache[rel].clone(), v, trim)?;
                if trim {
                    images.insert(k.clone(), Art::Raster(im));
                } else {
                    skies.insert(k.clone(), im);
                }
            }
        }
        drop(cache);
        for s in b["shots"].as_array_mut().unwrap() {
            if let Some(key) = s["set"].as_str() {
                let group = &spec["sets"][key];
                let mut layers = arr(&group["layers"]).to_vec();
                layers.extend_from_slice(arr(&s["layers"]));
                *s = merge(group, s);
                s["layers"] = V::Array(layers);
            }
        }
        let decor = arr(&b["trail"]["legs"])
            .iter()
            .map(|leg| flora(leg, &b["trail"]["flora"], &images))
            .collect();
        Ok(Self {
            b,
            m,
            images,
            skies,
            paper: decode(include_bytes!("../assets/paper.jpg"))?,
            back: decode(include_bytes!("../assets/back.jpg"))?,
            meadow: decode(include_bytes!("../assets/meadow.jpg"))?,
            font: face(txt(&spec["font"]), "Microsoft YaHei")?,
            heading: face(txt(&spec["titleFont"]), "KaiTi")?,
            base: base.into(),
            decor,
        })
    }
    pub fn paint(&self, frame: usize, tall: bool, short: i32, cc: bool) -> Result<sk::Surface> {
        ensure!((90..=2160).contains(&short), "尺寸不支持");
        let (w, h) = if tall {
            (short, short * 16 / 9)
        } else {
            (short * 16 / 9, short)
        };
        let mut surface = sk::surfaces::raster_n32_premul((w, h)).context("画布创建失败")?;
        let c = surface.canvas();
        let (w, h) = (w as f64, h as f64);
        if tall && yes(&self.b["wideOnly"]) {
            let img = self.paint(frame, false, short, cc)?.image_snapshot();
            let fit = w * img.height() as f64 / img.width() as f64;
            c.clear(Color::BLACK);
            c.draw_image_rect_with_sampling_options(
                &img,
                None,
                rect(0., (h - fit) / 2., w, fit),
                FilterMode::Linear,
                &Paint::default(),
            );
            return Ok(surface);
        }
        let n = num(&self.m["frames"], 1.) as usize;
        let f = frame.min(n - 1) as f64;
        let fps = num(&self.m["fps"], 24.);
        let shots = arr(&self.b["shots"]);
        let idx = shots
            .partition_point(|v| math(v, "_first", 0.) <= f)
            .saturating_sub(1);
        let s = &shots[idx];
        let t = (f - math(s, "_first", 0.)) / fps;
        let length = math(s, "titleSeconds", 3.6).min(math(s, "_seconds", 0.));
        let first = idx == 0 && !s["title"].is_null();
        if s["screen"].is_object() {
            self.clip(c, w, h, idx, t, true)?
        } else if tall && self.b["trail"].is_object() {
            let settle = math(s, "_seconds", 0.).min(length + 1.3);
            let hold = (settle * 0.52).min((length - 1.).max(0.));
            self.trail(
                c,
                w,
                h,
                f,
                if first {
                    1. - ease((t - hold) / (settle - hold).max(0.001))
                } else {
                    0.
                },
            )?;
        } else if !yes(&self.b["wideOnly"]) || !self.dissolve(c, w, h, idx, t)? {
            self.spread(c, w, h, idx, t)?
        }
        if let Some(title) = s["title"].as_str() {
            let a = ease((length - t) / 0.6f64.min(length * 0.36).max(0.001));
            if first {
                let sw = w.min(h * 0.75);
                let sh = h.min(w * 0.75);
                let msg = title.lines().collect::<Vec<_>>().join(" ");
                let font = Font::new(self.heading.clone(), 256.);
                let (adv, bounds) = font.measure_str(&msg, None);
                let top = bounds.top as f64 - 16.64;
                let bot = bounds.bottom as f64 + 33.024;
                let scale = (0.855 * sw / (adv.max(bounds.right) as f64 + 33.28))
                    .min((0.194 * sh).min(0.181 * w.min(h)) / (bot - top).max(1.));
                let cy = (h - sh) / 2. + sh * if tall { 0.174 } else { 0.169 };
                text(
                    c,
                    &self.heading,
                    &msg,
                    w / 2.,
                    cy - (top + bot) * 0.5 * scale,
                    256. * scale,
                    w,
                    true,
                    a,
                );
            } else {
                text(
                    c,
                    &self.heading,
                    title,
                    w * 0.5,
                    h * 0.22,
                    w.min(h) * 0.163,
                    w * 0.84,
                    true,
                    a.min(ease((t + 0.28) / 0.42)),
                )
            }
        }
        if let Some(lesson) = s["lesson"].as_str() {
            let w0 = w.min(h);
            let a = ease((t - 0.24) / 0.48);
            let cx = w / 2.;
            let cy = h * if tall { 0.255 } else { 0.155 };
            let sz = w0 * if tall { 0.081 } else { 0.09 };
            let width = (lesson.chars().count() as f64 * sz + 0.20 * w0).min(0.91 * w);
            let radius = (0.064 * w0) as f32;
            let q = |dy: f64| rect(cx - width * 0.5, cy - 0.073 * w0 + dy, width, 0.146 * w0);
            c.draw_round_rect(q(0.009 * w0), radius, radius, &ink(0x864121, a * 0.32));
            c.draw_round_rect(q(0.), radius, radius, &ink(0xfdf0d0, 0.97 * a));
            c.draw_round_rect(
                rect(
                    cx - width * 0.5 + 0.008 * w0,
                    cy - 0.065 * w0,
                    width - 0.016 * w0,
                    0.13 * w0,
                ),
                radius,
                radius,
                &ink(0xffda86, a),
            );
            text(
                c,
                &self.heading,
                lesson,
                cx,
                cy + sz * 0.32,
                sz,
                width - w0 * 0.11,
                true,
                a,
            );
        }
        if cc {
            if let Some(l) = arr(&s["lines"])
                .iter()
                .find(|l| math(l, "_at", 0.) <= t && t < math(l, "_end", 0.))
            {
                let msg = txt(&l["text"]);
                let size = w.min(h) * if tall { 0.052 } else { 0.045 };
                let mut lines: Vec<_> = msg.lines().map(String::from).collect();
                if tall && lines.len() == 1 && msg.chars().count() > 15 {
                    let ch: Vec<_> = msg.chars().collect();
                    let k = (5..ch.len() - 4)
                        .min_by_key(|&i| {
                            (
                                "”。，！？、".contains(ch[i]) || ch[i - 1] == '“',
                                !"，。！？、”".contains(ch[i - 1]),
                                i.abs_diff(ch.len() / 2),
                            )
                        })
                        .unwrap();
                    lines = vec![ch[..k].iter().collect(), ch[k..].iter().collect()];
                }
                shade(
                    c,
                    rect(0., h * 0.76, w, h * 0.24),
                    h * 0.76,
                    h,
                    0x00180705,
                    0x7f1f120e,
                );
                for (j, line) in lines.iter().rev().enumerate() {
                    text(
                        c,
                        &self.font,
                        line,
                        w * 0.5,
                        h * if tall { 0.867 } else { 0.925 } - size * 1.34 * j as f64,
                        size,
                        w * if tall { 0.85 } else { 0.88 },
                        false,
                        1.,
                    );
                }
            }
        }
        let fade = math(&self.b, "fadeOut", 0.62);
        if fade > 0. {
            c.draw_paint(&ink(0x21170f, 1. - ease((n as f64 - 1. - f) / fps / fade)));
        }
        Ok(surface)
    }
    pub fn frame(&self, n: usize, tall: bool, short: i32, cc: bool) -> Result<Vec<u8>> {
        jpeg(&self.paint(n, tall, short, cc)?.image_snapshot(), 88)
    }
    // Render an overlap around the cut, leaving subtitles and the audio clock untouched.
    fn dissolve(&self, c: &Canvas, w: f64, h: f64, i: usize, t: f64) -> Result<bool> {
        let shots = arr(&self.b["shots"]);
        for right in [i, i + 1] {
            if right == 0 || right >= shots.len() {
                continue;
            }
            let duration = math(&shots[right], "dissolve", 0.);
            if !(0.4..=2.).contains(&duration) {
                continue;
            }
            let length = math(&shots[right - 1], "_seconds", 0.);
            let radius = duration.min(length).min(math(&shots[right], "_seconds", 0.)) / 2.;
            let offset = if i == right { t } else { t - length };
            if offset.abs() >= radius {
                continue;
            }
            // The outgoing scene gently coasts to rest as the incoming one starts to move.
            let u = (radius + offset) / (2. * radius);
            self.spread(c, w, h, right - 1, length - radius * (1. - u).powi(2))?;
            c.save_layer_alpha_f(rect(0., 0., w, h), ease(u) as f32);
            let result = self.spread(c, w, h, right, radius * u * u);
            c.restore();
            result?;
            return Ok(true);
        }
        Ok(false)
    }
    fn spread(&self, c: &Canvas, w: f64, h: f64, i: usize, t: f64) -> Result<()> {
        let shots = arr(&self.b["shots"]);
        let s = &shots[i];
        let remaining = math(s, "_seconds", 0.) - t;
        let param = |key: &str, d: f64| {
            for boundary in [i, i + 1] {
                if boundary == 0 || boundary >= shots.len() {
                    continue;
                }
                let (l, r) = (&shots[boundary - 1], &shots[boundary]);
                let dur = math(r, "turn", 0.);
                if dur <= 0. {
                    continue;
                }
                let u = if boundary == i { t } else { -remaining };
                let len = math(l, "_seconds", 0.);
                let radius = (dur * 0.5 + 0.49)
                    .min(len * 0.5)
                    .min(math(r, "_seconds", 0.) * 0.5);
                if u.abs() < radius {
                    let a = val(&l["camera"][key], d, len + u.min(0.), l);
                    let b = val(&r["camera"][key], d, u.max(0.), r);
                    return a + (b - a) * ease(0.5 + 0.5 * u / radius);
                }
            }
            val(&s["camera"][key], d, t, s)
        };
        let (cx, cy, cz) = (param("x", 0.), param("y", 1.32), param("z", 0.));
        let d = param("distance", 13.);
        let f = d * h / param("span", 6.65).max(0.01);
        let (sa, ca) = param("angle", 0.).to_radians().sin_cos();
        let (sp, cp) = param("pitch", 19.).to_radians().sin_cos();
        let project = |x: f64, y: f64, z: f64| {
            let (x, y, z) = (x - cx, y - cy, z - cz);
            let depth = z * ca + x * sa;
            let k = f / (d - depth * cp - y * sp).max(0.1);
            (
                w * 0.5 + k * (x * ca - z * sa),
                h * 0.5 - k * (y * cp - depth * sp),
            )
        };
        let plane = |y: f64, x: f64, z: f64| {
            [
                project(-x, y, -z),
                project(x, y, -z),
                project(x, y, z),
                project(-x, y, z),
            ]
        };
        let sky = self.skies.get(txt(&s["sky"])).context("缺少远景")?;
        shade(c, rect(0., 0., w, h), 0., h, 0xff152f32, 0xff385a32);
        let page = plane(0., 5.28, 2.85);
        let seam = page[0].1.max(page[1].1) + h * 0.04;
        let ar = sky.width() as f64 / sky.height() as f64;
        let sh = (h * 0.79).max(seam + h * 0.085).max(w * 1.16 / ar);
        let sw = sh * ar;
        draw(
            c,
            sky,
            rect(
                ((w - sw) * 0.5 - h * (sa * 0.13 - cx * 0.025)).clamp(w - sw, 0.),
                seam - sh * 0.89,
                sw,
                sh,
            ),
        );
        for (y, x, z, col) in [
            (-0.28, 5.44, 3.01, 0x502524),
            (-0.22, 5.44, 3.01, 0xa3462c),
            (-0.20, 5.40, 2.97, 0xd49646),
            (-0.18, 5.4, 2.97, 0x7f3525),
        ] {
            poly(c, &plane(y, x, z), &ink(col, 1.))
        }
        for n in 0..9 {
            poly(
                c,
                &plane(
                    -0.17 + n as f64 * 0.02,
                    5.278 + (n as f64 * 9.).sin() * 0.018,
                    2.85 + (n as f64 * 5.).cos() * 0.016,
                ),
                &ink([0xaa7941, 0xe0b36f, 0xffedbf][n % 3], 1.),
            )
        }
        mapped(
            c,
            self.skies.get(txt(&s["paper"])).unwrap_or(&self.paper),
            page,
            1.,
            None,
        );
        poly(
            c,
            &[
                (-0.14, -0.015, 2.85),
                (0.14, -0.015, 2.85),
                (0.19, -0.38, 3.2),
                (0.045, -0.31, 3.13),
                (-0.11, -0.4, 3.21),
            ]
            .map(|(x, y, z)| project(x, y, z)),
            &ink(0xb33b24, 1.),
        );
        let incoming = math(s, "turn", 0.);
        let outgoing = shots.get(i + 1).map(|v| math(v, "turn", 0.)).unwrap_or(0.);
        let (mut phase, mut opened) = (None, 1.0f64);
        if incoming > 0. && t < incoming / 2. {
            phase = Some(0.5 + t / incoming);
            opened = 0.
        }
        if outgoing > 0. && remaining <= outgoing / 2. {
            phase = Some(0.5 - remaining / outgoing);
            opened = 0.
        } else if outgoing > 0. && remaining < outgoing * 0.5 + 0.47 {
            opened = ease((remaining - outgoing * 0.5) / 0.47)
        }
        let pop = math(s, "pop", if incoming > 0. { 0.67 } else { 0. });
        let mut list = vec![];
        let rows = stage::resolve(arr(&s["layers"]), s, t)?;
        for (actor, layer) in rows.iter().enumerate() {
            if anchor(&layer["from"], 0., s) > t || anchor(&layer["to"], 1., s) <= t {
                continue;
            }
            let mut u = if pop > 0. {
                ease((t - incoming * 0.5 - math(layer, "delay", 0.)) / pop)
            } else {
                1.
            };
            if i == 0 && !s["title"].is_null() {
                u = 0.68 + 0.32 * u;
            }
            let pieces;
            let parts = if layer["skeleton"].is_object() {
                pieces = rig::expand(layer, s, t)?;
                pieces.as_slice()
            } else {
                std::slice::from_ref(layer)
            };
            let pos = Some((val(&layer["x"], 0., t, s), val(&layer["z"], 0., t, s)));
            for part in parts {
                let im = self.images.get(txt(&part["asset"])).context("未知纸件")?;
                list.push(Card::new(
                    im,
                    actor,
                    part,
                    s,
                    t,
                    pos,
                    opened.min(u),
                    phase.map_or(1., |p| ease((p - 0.5).abs() * 2.)),
                ));
            }
        }
        cards(c, &mut list, project, h)?;
        if let Some(u) = phase {
            let edge = |j: i32| {
                let q = j as f64 / 32.;
                let a = PI * ease(u) + 0.32 * (PI * u).sin() * (1. - q);
                let x = 5.3 * q * a.cos();
                let y = 5.3 * q * a.sin();
                (project(x, y, -2.85), project(x, y, 2.85))
            };
            for j in 0..32 {
                let a = edge(j);
                let b = edge(j + 1);
                let x = self.back.width();
                let strip = subset(
                    &self.back,
                    IRect::new(x * j / 32, 0, x * (j + 1) / 32, self.back.height()),
                )?;
                let q = [a.0, b.0, b.1, a.1];
                mapped(c, &strip, q, 1., None);
                poly(
                    c,
                    &q,
                    &ink(0x6a381c, 0.25 * (PI * u).sin() * (1. - j as f64 / 32.)),
                )
            }
        }
        tint(c, s, t);
        let now = t + math(s, "_first", 0.) / num(&self.m["fps"], 24.);
        for k in 0..(math(s, "dust", 21.) as usize).min(400) {
            let j = k as f64;
            let x = (j * 0.61803 + 0.012 * now + 0.01 * (now + j).sin()).rem_euclid(1.) * w;
            let y = (j * 0.372 - 0.019 * now + 0.018 * (0.68 * now + j).cos()).rem_euclid(1.)
                * h
                * 0.82;
            c.draw_circle(
                point((x, y)),
                (h.min(w) * (0.001 + (k % 3) as f64 * 0.0008)) as f32,
                &ink(0xfff7c3, 0.38 + 0.29 * (1.5 * now + j).sin()),
            );
        }
        Ok(())
    }
    fn trail(&self, c: &Canvas, w: f64, h: f64, f: f64, lift: f64) -> Result<()> {
        let tr = &self.b["trail"];
        let legs = arr(&tr["legs"]);
        let i = legs
            .partition_point(|s| math(s, "_first", 0.) <= f)
            .saturating_sub(1);
        let s = &legs[i];
        let t = (f - math(s, "_first", 0.)) / num(&self.m["fps"], 24.);
        let track = arr(&s["travel"])
            .iter()
            .map(|p| (anchor(&p[0], 0., s), num(&p[1], 0.)))
            .collect::<Vec<_>>();
        let pos = forward(&track, t);
        let param = |k: &str, d| val(&s[k], d, t, s);
        let focal = h * param("focal", 0.92);
        let mut hz = h * param("horizon", 0.37);
        hz += (0.537 * h - hz).max(0.) * lift;
        let eye = param("eye", 1.56);
        let cx = road(pos) + param("side", 0.);
        let pan = (road(pos + 5.) + param("aim", 0.) - cx) / 5.;
        let project = |x: f64, y: f64, z: f64| {
            let d = (-z - pos).max(0.18);
            (
                w * 0.5 + focal * ((x - cx) / d - pan),
                hz + focal * (eye - y) / d,
            )
        };
        let sky = self
            .skies
            .get(txt(&s["sky"]))
            .or_else(|| {
                self.skies.get(txt(
                    &self.b["shots"][math(s, "start", 1.) as usize - 1]["sky"]
                ))
            })
            .context("竖版远景")?;
        let sh = h * 0.81;
        let sw = sh * sky.width() as f64 / sky.height() as f64;
        c.clear(Color::new(0xfff1d091));
        draw(
            c,
            sky,
            rect(
                ((w - sw) * 0.5 - h * 0.48 * pan).min(0.).max(w - sw),
                hz - sh * 0.685,
                sw,
                sh,
            ),
        );
        let ground = self.skies.get(txt(&tr["ground"])).unwrap_or(&self.meadow);
        let near = pos + (focal * eye / (h - hz).max(1.) - 0.16).max(0.4);
        let begin = (near / 24.).floor() * 24.;
        for z in [begin + 48., begin + 24., begin] {
            let ih = ground.height();
            let n = (((z + 24. - near) * ih as f64 / 24.).ceil() as i32).clamp(1, ih);
            let img = if n == ih {
                ground.clone()
            } else {
                subset(ground, IRect::new(0, 0, ground.width(), n))?
            };
            let bottom = z + 24. - 24. * n as f64 / ih as f64;
            mapped(
                c,
                &img,
                [(-8., z + 24.), (8., z + 24.), (8., bottom), (-8., bottom)]
                    .map(|(x, d)| project(x, 0., -d)),
                1.,
                None,
            );
        }
        shade(
            c,
            rect(0., hz - h * 0.06, w, h * 0.085),
            hz - h * 0.06,
            hz + h * 0.025,
            0x00ffe5a3,
            0xedffe7ae,
        );
        shade(
            c,
            rect(0., hz + h * 0.025, w, h * 0.185),
            hz + h * 0.025,
            hz + h * 0.21,
            0xedffe7ae,
            0x00ffe8a9,
        );
        let mut list = vec![];
        let rows = stage::resolve(arr(&s["cards"]), s, t)?;
        for (actor, obj) in self.decor[i].iter().chain(rows.iter()).enumerate() {
            if anchor(&obj["from"], 0., s) > t || anchor(&obj["to"], 1., s) <= t {
                continue;
            }
            let z = val(&obj["at"], 0., t, s);
            let d = z - pos;
            if !(0.55..=32.).contains(&d) {
                continue;
            }
            let x = road(z) + val(&obj["x"], 0., t, s);
            let pieces;
            let parts = if obj["skeleton"].is_object() {
                pieces = rig::expand(obj, s, t)?;
                pieces.as_slice()
            } else {
                std::slice::from_ref(obj)
            };
            for part in parts {
                let im = self.images.get(txt(&part["asset"])).context("竖版纸件")?;
                list.push(Card::new(
                    im,
                    actor,
                    part,
                    s,
                    t,
                    Some((x, -z)),
                    1.,
                    ease((d - 0.55) / 0.55) * ease((32. - d) / 13.),
                ));
            }
        }
        cards(c, &mut list, project, h)?;
        tint(c, s, t);
        Ok(())
    }
    fn clip(&self, c: &Canvas, w: f64, h: f64, idx: usize, t: f64, wipe: bool) -> Result<()> {
        use std::io::{Read, Seek, SeekFrom};
        let s = &self.b["shots"][idx];
        let tall = w < h;
        let v = &s["screen"];
        let spec = merge(v, if tall { &v["portrait"] } else { &V::Null });
        let u = w.min(h) / 1080.;
        let progress = ease(t / math(s, "_seconds", 1.));
        shade(c, rect(0., 0., w, h), 0., h, 0xff102f31, 0xff193b39);
        let place = |v: &V, r: [f64; 4]| -> Result<()> {
            let mut file = fs::File::open(archive::exists(
                &self.base,
                txt(&self.b["movies"][txt(&v["source"])]),
            )?)?;
            let mut head = [0; 16];
            file.read_exact(&mut head)?;
            let int = |raw: &[u8]| u32::from_le_bytes(raw.try_into().unwrap()) as usize;
            let count = int(&head[8..12]);
            let fps = int(&head[12..16]);
            ensure!(
                &head[..8] == b"PBFRM01\0" && count > 0 && count <= 18000 && fps > 0 && fps <= 60,
                "视频索引错误"
            );
            let n = (((math(v, "offset", 0.) + t * math(v, "speed", 1.)) * fps as f64 + 0.00001)
                as usize)
                .min(count - 1);
            let mut sizes = vec![0u8; 4 * count];
            file.read_exact(&mut sizes)?;
            let mut pos = 16 + 4 * count;
            for s in sizes.chunks_exact(4).take(n) {
                pos += int(s)
            }
            let len = int(&sizes[4 * n..4 * n + 4]);
            ensure!((20..=8 << 20).contains(&len), "帧大小错误");
            file.seek(SeekFrom::Start(pos as u64))?;
            let mut data = vec![0; len];
            file.read_exact(&mut data)?;
            let im = decode(&data)?;
            let crop = &v["crop"];
            let (l, a, r2, b) = (
                num(&crop[0], 0.),
                num(&crop[1], 0.),
                num(&crop[2], 1.),
                num(&crop[3], 1.),
            );
            let (ix, iy) = (im.width() as f64, im.height() as f64);
            let (dw, dh) = ((r2 - l) * ix, (b - a) * iy);
            let dst = rect(r[0] * w, r[1] * h, (r[2] - r[0]) * w, (r[3] - r[1]) * h);
            let zoom = num(&v["zoom"][0], 1.) * (1. - progress) + num(&v["zoom"][1], 1.) * progress;
            let ratio = (dw / dst.width() as f64).min(dh / dst.height() as f64) / zoom.max(1.);
            let (sx, sy) = (ratio * dst.width() as f64, ratio * dst.height() as f64);
            let src = rect(
                l * ix + (dw - sx) * num(&v["focus"][0], 0.5),
                a * iy + (dh - sy) * num(&v["focus"][1], 0.5),
                sx,
                sy,
            );
            c.save();
            c.clip_rrect(
                sk::RRect::new_rect_xy(dst, (20. * u) as f32, (20. * u) as f32),
                None,
                true,
            );
            c.draw_image_rect_with_sampling_options(
                &im,
                Some((&src, sk::canvas::SrcRectConstraint::Strict)),
                dst,
                FilterMode::Linear,
                &Paint::default(),
            );
            c.restore();
            Ok(())
        };
        let caption = |key: &str, x: f64, y: f64, h0: f64, width: f64| {
            text(
                c,
                &self.font,
                txt(&spec[key]),
                w * x,
                h * y,
                h0 * u,
                w * width,
                false,
                1.,
            )
        };
        match txt(&spec["layout"]) {
            "opening" => place(
                &spec,
                if tall {
                    [0.05, 0.436, 0.95, 0.737]
                } else {
                    [0.222, 0.278, 0.778, 0.82]
                },
            )?,
            "pair" => {
                place(
                    &spec,
                    if tall {
                        [0.05, 0.09, 0.95, 0.38]
                    } else {
                        [0.055, 0.178, 0.673, 0.788]
                    },
                )?;
                place(
                    &spec["second"],
                    if tall {
                        [0.27, 0.409, 0.73, 0.825]
                    } else {
                        [0.707, 0.08, 0.935, 0.83]
                    },
                )?;
                if !tall {
                    caption("eyebrow", 0.36, 0.133, 35., 0.6)
                }
            }
            "card" => {
                place(
                    &spec,
                    if tall {
                        [0.059, 0.3, 0.941, 0.77]
                    } else {
                        [0.39, 0.095, 0.94, 0.845]
                    },
                )?;
                let (x, y, width) = if tall {
                    (0.5, 0.134, 0.88)
                } else {
                    (0.21, 0.31, 0.30)
                };
                caption("eyebrow", x, y, 33., width);
                caption(
                    "headline",
                    x,
                    y + if tall { 0.049 } else { 0.114 },
                    92.,
                    width,
                );
                caption("sub", x, y + if tall { 0.083 } else { 0.215 }, 36., width)
            }
            "panel" => {
                let mut a = if tall {
                    [0.04, 0.23, 0.96, 0.74]
                } else {
                    [0.12, 0.105, 0.88, 0.82]
                };
                for (i, z) in a.iter_mut().enumerate() {
                    *z = num(&spec["box"][i], *z)
                }
                place(&spec, a)?;
                caption("headline", 0.5, a[1] - 36. * u / h, 50., 0.9)
            }
            _ => {
                place(&spec, [0., 0., 1., 1.])?;
                if spec["headline"].is_string() {
                    shade(
                        c,
                        rect(0., 0., w, h * 0.28),
                        0.,
                        h * 0.28,
                        0xd7112b2c,
                        0x00112b2c,
                    );
                    caption("headline", 0.5, 0.116, 62., 0.89)
                }
            }
        }
        if wipe && yes(&spec["wipe"]) && idx > 0 && t < 0.36 {
            c.save();
            let x = w * ease(t / 0.36);
            c.clip_rect(rect(x, 0., w - x, h), None, false);
            self.clip(
                c,
                w,
                h,
                idx - 1,
                math(&self.b["shots"][idx - 1], "_seconds", 1.) - 1. / num(&self.m["fps"], 24.),
                false,
            )?;
            c.restore();
        }
        Ok(())
    }
}
fn flora(l: &V, bank: &V, images: &HashMap<String, Art>) -> Vec<V> {
    use rand::{Rng, SeedableRng};
    let mut rng = rand::rngs::StdRng::seed_from_u64(math(l, "seed", 342.) as u64);
    let end = num(&arr(&l["travel"]).last().unwrap()[1], 0.) + 27.;
    let mut out = vec![];
    for side in [-1., 1.] {
        for trees in [true, false] {
            let options = arr(&bank[if trees {
                l["biome"].as_str().unwrap_or("field")
            } else {
                "flowers"
            }]);
            if options.is_empty() {
                continue;
            }
            let mut d = if trees {
                rng.gen_range(2.2..4.)
            } else {
                rng.gen_range(1.2..2.4)
            };
            while d < end && out.len() < 400 {
                let k = &options[rng.gen_range(0..options.len())];
                if let Some(im) = images.get(txt(k)) {
                    let h = if trees {
                        rng.gen_range(2.25..5.2)
                    } else {
                        rng.gen_range(0.35..1.1)
                    };
                    let w = h * im.bounds().width() as f64 / im.bounds().height() as f64;
                    let x = side
                        * (if trees {
                            rng.gen_range(1.72..3.8) + w * 0.43
                        } else {
                            rng.gen_range(1.05..1.86) + w * 0.23
                        });
                    out.push(json!({"asset":k,"x":x,"h":h,"at":d,"angle":rng.gen_range(-14.0..14.),"flip":rng.gen_bool(0.5),"shadow":0.6}));
                }
                d += if trees {
                    rng.gen_range(3.8..7.2)
                } else {
                    rng.gen_range(1.1..3.4)
                };
            }
        }
    }
    out
}
#[cfg(test)]
mod vector_tests {
    use super::*;
    /// Optional A/B test. Set PBOOK_BENCH_BOOK to an actual local book.
    #[test]
    #[ignore]
    fn compare_paper_cost() -> Result<()> {
        let Some(book) = std::env::var_os("PBOOK_BENCH_BOOK") else {return Ok(())};
        let dir=tempfile::tempdir()?;
        let base=dir.path();
        archive::verify(Path::new(&book),Some(base))?;
        let t:V=serde_json::from_slice(&std::fs::read(base.join("timeline.json"))?)?;
        let on=Renderer::new(&t,base)?;
        let off=Renderer::new(&t,base)?;
        let mut n=0;
        for art in off.images.values() {
            if let Art::Vector(_,drawing)=art {
                for l in &mut drawing.lock().unwrap().layers {n+=usize::from(l.paper);l.paper=false;}
            }
        }
        let frames:Vec<_>=arr(&on.b["shots"]).iter().flat_map(|s| {
            let a=math(s,"_first",0.) as usize;
            let len=math(s,"_frames",1.) as usize;
            (0..8).map(move |i|a+((i*2+1)*len/16).min(len-1))
        }).collect();
        let run=|r:&Renderer|->Result<f64>{
            let start=std::time::Instant::now();
            for &f in &frames {std::hint::black_box(r.paint(f,false,1080,true)?);}
            Ok(start.elapsed().as_secs_f64()*1000./frames.len() as f64)
        };
        for r in [&on,&off] {for &f in frames.iter().step_by(8){std::hint::black_box(r.paint(f,false,1080,true)?);}}
        let mut timings=vec![];
        for r in [&on,&off,&off,&on,&off,&on,&on,&off] {timings.push(run(r)?)}
        println!("PAPER_AB {}",json!({"layers":n,"samples":frames.len(),"order":"ABBA BAAB","msPerFrame":timings}));
        Ok(())
    }
    #[test]
    fn joins_overlapping_rig_shapes_before_projection() -> Result<()> {
        let drawing = vector::Drawing::new(
            &json!({"version":1,"name":"节","width":120,"height":120,
            "layers":[{"name":"圆角","d":"M10 10L110 10L110 110L10 110Z","fill":"#FFEEDD","stroke":"#123456","sw":4}]}),
        )?;
        let art = Art::Vector(drawing.bounds, std::sync::Mutex::new(drawing));
        for flip in [true, false] {
            let part = |x: f64| {
                Card::new(
                    &art,
                    0,
                    &json!({"h":1,"flip":flip,"_weld":"腰","_joint":[x,0]}),
                    &V::Null,
                    0.,
                    Some((0., 0.)),
                    0.71,
                    1.,
                )
            };
            let a = part(0.);
            let b = part(if flip { -0.5 } else { 0.5 });
            let union = Card::union(&[a.clone(), b])?.unwrap();
            let mut surface = sk::surfaces::raster_n32_premul((180, 120)).unwrap();
            surface.canvas().clear(Color::TRANSPARENT);
            union.paint(surface.canvas(), None);
            let mut buf = vec![0; 180 * 120 * 4];
            let info = sk::ImageInfo::new_n32_premul((180, 120), None);
            assert!(surface.image_snapshot().read_pixels(
                &info,
                &mut buf,
                180 * 4,
                (0, 0),
                sk::image::CachingHint::Disallow
            ));
            let pixel = |x: usize| {
                let i = (60 * 180 + x) * 4;
                u32::from_ne_bytes(buf[i..i + 4].try_into().unwrap())
            };
            for x in 13..159 {
                assert_eq!(pixel(x), 0xffffeedd, "seam at {x}");
            }
            assert_eq!(pixel(10), 0xff123456);
            assert_eq!(pixel(166), 0);

            // A translucent projection must cover both parts, including the
            // portion beyond the first part and the stroke at the outer edge.
            let canvas = surface.canvas();
            canvas.clear(Color::TRANSPARENT);
            a.paint(
                canvas,
                [(8., 8.), (112., 8.), (112., 112.), (8., 112.)],
                0.5,
                Some(0x48311e),
                Some(&union),
            );
            assert!(surface.image_snapshot().read_pixels(
                &info,
                &mut buf,
                180 * 4,
                (0, 0),
                sk::image::CachingHint::Disallow
            ));
            let alpha = |x: usize| buf[(60 * 180 + x) * 4 + 3];
            for x in 9..161 {
                assert!((127..=128).contains(&alpha(x)), "shadow at {x}");
            }
            assert_eq!(alpha(166), 0);
        }
        Ok(())
    }
}
