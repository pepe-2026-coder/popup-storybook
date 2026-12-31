use super::*;
use skia_safe as sk;
const REV: &str = "paper-2.1.3";
pub fn required(b: &V) -> bool {
    yes(&b["reviewRequired"])
        || (b["master"].is_null() && !arr(&b["scenes"]).is_empty())
        || arr(&b["scenes"])
            .iter()
            .any(|s| arr(&s["actors"]).iter().any(|a| a["rig"].is_string()))
}
fn stamp(b: &V, t: &V, base: &Path) -> Result<String> {
    let mut buf = serde_json::to_vec(&json!([REV, b]))?;
    for rel in archive::files(t)? {
        if !rel.ends_with(".wav") || !rel.starts_with("讲述/") {
            buf.extend_from_slice(digest(&fs::read(archive::exists(base, &rel)?)?).as_bytes())
        }
    }
    Ok(digest(&buf))
}
fn folder(b: &V) -> Result<PathBuf> {
    Ok(path(txt(&b["id"]))?.join("准备检查"))
}
pub fn enforce(b: &V, t: &V, base: &Path) -> Result<()> {
    if !required(b) {
        return Ok(());
    }
    let tag = stamp(b, t, base)?;
    let receipt = get(&folder(b)?.join("accepted.json")).unwrap_or(V::Null);
    ensure!(
        receipt["stamp"] == tag,
        "未通过准备检查或素材、绑定、分镜已改变，请先 prepare，再核对并 accept"
    );
    Ok(())
}
fn audit(name: &str, base: &Path, v: &V) -> Result<sk::Image> {
    let im = render::picture(base, v, false).with_context(|| format!("素材 {name}"))?;
    let (w, h) = (im.width() as usize, im.height() as usize);
    if let Some(r) = v["rect"].as_array() {
        ensure!(
            r.len() == 4 && r.iter().all(V::is_u64),
            "素材 {name} 裁切坐标须为非负整数"
        );
        ensure!(
            num(&r[2], 0.) - num(&r[0], 0.) == w as f64
                && num(&r[3], 0.) - num(&r[1], 0.) == h as f64,
            "素材 {name} 裁切越界"
        );
        let mut pixels = vec![0u8; w * h * 4];
        let info = sk::ImageInfo::new_n32_premul((w as i32, h as i32), None);
        ensure!(
            im.read_pixels(
                &info,
                &mut pixels,
                w * 4,
                (0, 0),
                sk::image::CachingHint::Allow
            ),
            "读图 {name}"
        );
        let solid = |x: usize, y: usize| pixels[4 * (y * w + x) + 3] > 128;
        let touching = (0..w).filter(|&x| solid(x, 0) || solid(x, h - 1)).count()
            + (0..h).filter(|&y| solid(0, y) || solid(w - 1, y)).count();
        let transparent = pixels.chunks_exact(4).filter(|p| p[3] < 10).count();
        ensure!(
            transparent < w * h / 50 || touching < 6,
            "素材 {name} 有 {touching} 个实色边界像素，可能截断或混入相邻部件，请重定裁切框"
        );
    }
    render::picture(base, v, true).with_context(|| format!("素材 {name}"))
}
pub fn prepare(b: &V) -> Result<V> {
    studio::begin(b,"prepare")?;
    let (t, pending) = compose::compile(b, true)?;
    let base = media(b)?;
    check(&t, &base)?;
    let tag = stamp(b, &t, &base)?;
    let dest = folder(b)?.join(&tag[..16]);
    fs::create_dir_all(&dest)?;
    let mut tiles = vec![];
    let mut failures = vec![];
    for (key, v) in t["assets"].as_object().context("素材列表")? {
        match audit(key, &base, v) {
            Ok(im) => tiles.push((key, im)),
            Err(e) => failures.push(format!("{e:#}")),
        }
    }
    ensure!(failures.is_empty(), "资产检查失败 {}", failures.join(" | "));
    if !tiles.is_empty() {
        let cols = tiles.len().min(6);
        let rows = tiles.len().div_ceil(cols);
        let mut surf = sk::surfaces::raster_n32_premul(((cols * 128) as i32, (rows * 128) as i32))
            .context("素材图")?;
        surf.canvas().clear(sk::Color::new(0xff37454c));
        for (i, (_, im)) in tiles.iter().enumerate() {
            let scale = 113. / im.width().max(im.height()) as f32;
            let (w, h) = (im.width() as f32 * scale, im.height() as f32 * scale);
            let rect = sk::Rect::from_xywh(
                (i % cols * 128 + 64) as f32 - w / 2.,
                (i / cols * 128 + 64) as f32 - h / 2.,
                w,
                h,
            );
            surf.canvas().draw_image_rect_with_sampling_options(
                im,
                None,
                rect,
                sk::FilterMode::Linear,
                &sk::Paint::default(),
            );
        }
        fs::write(
            dest.join("assets.jpg"),
            render::jpeg(&surf.image_snapshot(), 95)?,
        )?;
    }
    let r = render::Renderer::new(&t, &base)?;
    let mut issues = vec![];
    let mut reported = std::collections::HashSet::new();
    let mut tested = 0;
    for (mode, items) in [
        ("wide", arr(&r.b["shots"])),
        ("tall", arr(&r.b["trail"]["legs"])),
    ] {
        let field = if mode == "wide" { "layers" } else { "cards" };
        for (idx, s) in items.iter().enumerate() {
            let sec = math(s, "_seconds", 1.);
            let n = (sec * 24.).round() as usize;
            for tick in 0..=n {
                let u = tick as f64 / n.max(1) as f64;
                let list = stage::resolve(arr(&s[field]), s, u * sec)
                    .with_context(|| format!("{mode} 第{}幕", idx + 1))?;
                for v in list.iter() {
                    if v["skeleton"].is_null() {
                        continue;
                    }
                    let p = rig::inspect(&v["skeleton"], u)?;
                    for k in arr(&p["ik"]) {
                        if yes(&k["clamped"]) {
                            let key = format!(
                                "{mode} 第{}幕 角色{} {} 超出 IK 可达范围",
                                idx + 1,
                                v["actor"],
                                txt(&k["end"])
                            );
                            if reported.insert(key.clone()) {
                                issues.push(format!("{key}（幕内帧 {tick}，{:.3} 秒）", u * sec));
                            }
                        }
                    }
                    tested += 1;
                }
            }
        }
    }
    ensure!(issues.is_empty(), "关节检查失败 {}", issues.join(" | "));
    let shots = arr(&r.b["shots"]);
    for (sheet, group) in shots.chunks(7).enumerate() {
        let mut surf = sk::surfaces::raster_n32_premul((1008, group.len() as i32 * 160))
            .context("拼装校样")?;
        surf.canvas().clear(sk::Color::new(0xff283034));
        for (row, s) in group.iter().enumerate() {
            let frames = math(s, "_frames", 1.);
            let first = math(s, "_first", 0.);
            for (i, u) in [if row == 0 && sheet == 0 { 0. } else { 0.24 }, 0.5, 0.78]
                .into_iter()
                .enumerate()
            {
                let f = (first + u * (frames - 1.)).round() as usize;
                for tall in [false, true] {
                    let short = if tall { 90 } else { 136 };
                    let mut source = r.paint(f, tall, short, false)?;
                    surf.canvas().draw_image(
                        &source.image_snapshot(),
                        (
                            (i * 336 + if tall { 244 } else { 0 }) as f32,
                            (row * 160 + if tall { 0 } else { 12 }) as f32,
                        ),
                        None,
                    );
                }
            }
        }
        fs::write(
            dest.join(format!("poses-{}.jpg", sheet + 1)),
            render::jpeg(&surf.image_snapshot(), 94)?,
        )?;
    }
    let manifest = json!({"stamp":tag,"project":b["id"],"assets":tiles.iter().map(|(key,_)|key).collect::<Vec<_>>(),"framesChecked":tested,"pending":pending,"path":dest,"sheets":shots.len().div_ceil(7),"state":"inspect"});
    save(
        &dest.join("report.json"),
        &serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(manifest)
}
pub fn accept(b: &V, tag: &str, note: &str) -> Result<V> {
    studio::begin(b,"prepare")?;
    let (t, _) = compose::compile(b, true)?;
    let hash = stamp(b, &t, &media(b)?)?;
    ensure!(
        hash.starts_with(tag) && tag.len() >= 16,
        "检查编号与当前素材或稿件不符，请重新 prepare"
    );
    let dir = folder(b)?;
    let base = dir.join(&hash[..16]);
    let report = get(&base.join("report.json"))?;
    let sheets = report["sheets"].as_u64().unwrap_or(0);
    ensure!(
        report["stamp"] == hash
            && report["state"] == "inspect"
            && sheets > 0
            && (1..=sheets).all(|i| base.join(format!("poses-{i}.jpg")).is_file())
            && (arr(&report["assets"]).is_empty() || base.join("assets.jpg").is_file()),
        "检查图不完整，请重新 prepare"
    );
    ensure!(
        note.trim().chars().count() >= 6,
        "请用 --note 写明资产、场景、关节、运动和遮挡复核结果"
    );
    save(
        &dir.join("accepted.json"),
        &serde_json::to_vec_pretty(&json!({"stamp":hash,"note":note}))?,
    )?;
    Ok(json!({"project":b["id"],"accepted":true}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_story_must_be_reviewed_even_with_no_rig() {
        assert!(required(&json!({"scenes":[{"actors":["@bell"]}]})));
        assert!(!required(&json!({"master":{},"scenes":[{}]})));
        assert!(required(
            &json!({"master":{},"scenes":[{"actors":[{"rig":"cat"}]}]})
        ));
    }
    #[test]
    fn trim_rejects_neighbor_pixels() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut image = sk::surfaces::raster_n32_premul((80, 80)).unwrap();
        image.canvas().clear(sk::Color::TRANSPARENT);
        image.canvas().draw_rect(
            sk::Rect::from_xywh(15., 15., 45., 45.),
            &sk::Paint::default(),
        );
        #[allow(deprecated)]
        let png = image
            .image_snapshot()
            .encode_to_data(sk::EncodedImageFormat::PNG)
            .unwrap();
        fs::write(tmp.path().join("rig.png"), png.as_bytes())?;
        let rect = |x| json!({"file":"rig.png","rect":[0,0,x,76]});
        assert!(audit("fin", tmp.path(), &rect(76)).is_ok());
        assert!(audit("fin", tmp.path(), &rect(49)).is_err());
        assert!(audit("fin", tmp.path(), &rect(81)).is_err());
        Ok(())
    }
}
