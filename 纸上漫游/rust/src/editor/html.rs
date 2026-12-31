//! Offline horizontal vector player. Only trusted bundled code becomes markup.
//! User text, artwork, media and the decoder are carried as inert Base64.
use super::*;
use base64::prelude::*;
use flate2::{write::GzEncoder, Compression};
use skia_safe as sk;
const WASM: &[u8] = include_bytes!("../../web-decoder/decoder.wasm");

fn png(img: &sk::Image) -> Result<String> {
    #[allow(deprecated)]
    let data = img
        .encode_to_data_with_quality(sk::EncodedImageFormat::PNG, 100)
        .context("无法编码内嵌图像")?;
    Ok(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(data.as_bytes())
    ))
}
fn art(base: &Path, v: &V, trim: bool) -> Result<(V, f64)> {
    let name = v.as_str().unwrap_or(txt(&v["file"]));
    if name.ends_with(".pvec") && v["rect"].is_null() {
        let mut doc = get(&archive::exists(base, name)?)?;
        let drawing = pbook_core::vector::Drawing::new(&doc)?;
        let rect = if trim {
            drawing.visible()?;
            drawing.bounds
        } else {
            drawing.page
        };
        doc["bounds"] = json!([rect.left, rect.top, rect.width(), rect.height()]);
        return Ok((doc, rect.width() as f64 / rect.height() as f64));
    }
    let im = render::picture(base, v, trim)?;
    let (w, h) = (im.width(), im.height());
    Ok((
        json!({"width":w,"height":h,"bounds":[0,0,w,h],"image":png(&im)?}),
        w as f64 / h as f64,
    ))
}
fn audio_track(r: &render::Renderer, folder: &Path, work: &Path) -> Result<Vec<u8>> {
    let source = work.join("mix.wav");
    fs::write(&source, audio::mix(&r.b, &r.m, folder, false)?)?;
    let out = work.join("mix.ogg");
    let mut ff = Command::new(movie::ffmpeg()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        ff.creation_flags(0x08000000);
    }
    let encoded = ff
        .args([
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&source)
        .args([
            "-map_metadata",
            "-1",
            "-c:a",
            "libopus",
            "-application",
            "audio",
            "-b:a",
            "48k",
            "-vbr",
            "on",
            "-compression_level",
            "10",
            "-f",
            "ogg",
        ])
        .arg(&out)
        .output()?;
    ensure!(
        encoded.status.success(),
        "网页混音编码失败 {}",
        String::from_utf8_lossy(&encoded.stderr)
    );
    let bytes = fs::read(out)?;
    ensure!(bytes.starts_with(b"OggS"), "内嵌音轨无效");
    Ok(bytes)
}
fn assemble(data: &V, audio: &[u8]) -> Result<(String, usize)> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    serde_json::to_writer(&mut enc, data)?;
    let zip = enc.finish()?;
    ensure!(WASM.starts_with(b"\0asm"), "网页解码器无效");
    let html = include_str!("offline.html")
        .replace("%%GRAPHIC_JS%%", include_str!("graphic.js"))
        .replace("%%PLAYER_JS%%", include_str!("offline.js"))
        .replace("%%WASM%%", &BASE64_STANDARD.encode(WASM))
        .replace("%%DATA%%", &BASE64_STANDARD.encode(&zip))
        .replace("%%AUDIO%%", &BASE64_STANDARD.encode(audio));
    Ok((html, zip.len()))
}
fn render_data(t: &V, r: &render::Renderer, base: &Path, m: &V) -> Result<V> {
    let mut assets = json!({});
    let mut ratios = json!({});
    let mut skies = json!({});
    let mut pool = Vec::new();
    let mut seen = HashMap::new();
    for (key, v) in t["assets"].as_object().context("需要纸件表")? {
        let (doc, ratio) = art(base, v, true)?;
        ratios[key] = json!(ratio);
        assets[key] = doc;
    }
    for (key, v) in t["skies"].as_object().context("需要远景表")? {
        let hash = v.to_string();
        let index = if let Some(i) = seen.get(&hash) {
            *i
        } else {
            let i = pool.len();
            pool.push(art(base, v, false)?.0);
            seen.insert(hash, i);
            i
        };
        skies[key] = json!(index);
    }
    let mut data = json!({"title":m["title"],"frames":m["frames"],"fps":m["fps"],"shots":r.b["shots"],
        "assets":assets,"ratios":ratios,"skies":skies,"pool":pool,"fadeOut":math(t,"fadeOut",0.62),
        "tile":png(pbook_core::vector::paper_tile())?});
    if arr(&r.b["shots"])
        .iter()
        .any(|s| !s["paper"].is_string() || data["skies"][txt(&s["paper"])].is_null())
    {
        data["paper"] = json!(format!(
            "data:image/jpeg;base64,{}",
            BASE64_STANDARD.encode(include_bytes!("../../assets/paper.jpg"))
        ));
    }
    if arr(&r.b["shots"]).iter().any(|s| math(s, "turn", 0.) > 0.) {
        data["back"] = json!(format!(
            "data:image/jpeg;base64,{}",
            BASE64_STANDARD.encode(include_bytes!("../../assets/back.jpg"))
        ));
    }
    Ok(data)
}
mod lab;
pub use lab::{lab_export, lab_page};

pub fn export(name: &str) -> Result<V> {
    let started = Instant::now();
    let p = if Path::new(name).is_file() {
        PathBuf::from(name)
    } else {
        lookup(name)?
    };
    let work = tempfile::tempdir()?;
    let base = work.path().join("source");
    fs::create_dir_all(&base)?;
    let m = archive::verify(&p, Some(&base))?;
    let project=txt(&m["project"]);
    let _meter=meter::start(project,"html");
    let t = get(&base.join("timeline.json"))?;
    ensure!(
        !arr(&t["shots"]).iter().any(|s| s["screen"].is_object()),
        "网页导出目前支持横屏绘本，含视频素材的剪辑请用 MP4"
    );
    let r = render::Renderer::new(&t, &base)?;
    ensure!(
        r.m["frames"] == m["frames"] && r.m["fps"] == m["fps"],
        "书包时间轴不匹配"
    );
    let data = render_data(&t, &r, &base, &m)?;
    let audio = audio_track(&r, &base, work.path())?;
    let (html, payload) = assemble(&data, &audio)?;
    let out = root()?.join("导出");
    let target = archive::fresh(&out, txt(&m["title"]), ".html")?;
    let mut temp = tempfile::NamedTempFile::new_in(&out)?;
    temp.write_all(html.as_bytes())?;
    temp.persist_noclobber(&target)?;
    studio::exported(project,"html",&p,&target.to_string_lossy(),"wide")?;
    Ok(
        json!({"file":target,"mode":"wide","frames":m["frames"],"fps":m["fps"],"seconds":m["seconds"],"shots":arr(&r.b["shots"]).len(),
        "wasmBytes":WASM.len(),"sceneBytes":payload,"audioBytes":audio.len(),"htmlBytes":html.len(),"elapsedSec":started.elapsed().as_secs_f64()}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn html_does_not_interpolate_book_markup() -> Result<()> {
        let (html, _) = assemble(
            &json!({"title":"</script><img src=bad onerror=bad>"}),
            b"OggS",
        )?;
        assert!(!html.contains("onerror=bad"));
        assert!(html.contains("AGFzbQ"));
        for field in [
            "%%AUDIO%%",
            "%%DATA%%",
            "%%WASM%%",
            "%%PLAYER_JS%%",
            "%%GRAPHIC_JS%%",
        ] {
            assert!(!html.contains(field));
        }
        Ok(())
    }
}
