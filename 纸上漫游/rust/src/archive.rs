use super::*;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Read, Write};
use tempfile::NamedTempFile;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn safe(rel: &str) -> Result<()> {
    ensure!(
        !rel.is_empty()
            && rel.len() < 1024
            && !rel.contains(['\\', ':', '*', '?', '<', '>', '|', '"'])
            && !rel.chars().any(char::is_control),
        "路径不合法"
    );
    for part in rel.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_lowercase();
        ensure!(
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !matches!(stem.as_str(), "con" | "nul" | "prn" | "aux")
                && !(stem.len() == 4
                    && (stem.starts_with("com") || stem.starts_with("lpt"))
                    && stem.as_bytes()[3].is_ascii_digit()),
            "路径不合法 {part}"
        );
    }
    Ok(())
}

pub fn label(s: &str) -> Result<&str> {
    safe(s)?;
    ensure!(!s.contains('/') && s.chars().count() <= 90, "名称不合法");
    Ok(s)
}
pub fn exists(base: &Path, name: &str) -> Result<PathBuf> {
    safe(name)?;
    let file = base.join(name);
    ensure!(
        file.is_file() && file.canonicalize()?.starts_with(base.canonicalize()?),
        "找不到素材 {name}"
    );
    Ok(file)
}
pub fn fresh(dir: &Path, title: &str, ext: &str) -> Result<PathBuf> {
    label(title)?;
    fs::create_dir_all(dir)?;
    for i in 1..10000 {
        let v = if i == 1 {
            title.to_owned()
        } else {
            format!("{title} ({i})")
        };
        let p = dir.join(v + ext);
        if !p.exists() {
            return Ok(p);
        }
    }
    bail!("请换名称")
}
pub fn save(p: &Path, bytes: &[u8]) -> Result<()> {
    let parent = p.parent().context("文件夹")?;
    fs::create_dir_all(parent)?;
    let mut t = NamedTempFile::new_in(parent)?;
    t.write_all(bytes)?;
    t.persist(p)?;
    Ok(())
}

pub fn read_entry(p: &Path, key: &str) -> Result<Vec<u8>> {
    let mut zip = ZipArchive::new(fs::File::open(p)?)?;
    let e = zip.by_name(key)?;
    ensure!(e.size() <= 8 * 1024 * 1024, "书包条目过大");
    let mut buf = Vec::new();
    e.take(8 * 1024 * 1024 + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() <= 8 * 1024 * 1024, "条目过大");
    Ok(buf)
}

pub fn files(b: &V) -> Result<Vec<String>> {
    let mut names = HashSet::new();
    ensure!(
        (1..=180).contains(&arr(&b["shots"]).len())
            && b["assets"].as_object().context("assets")?.len() <= 300,
        "请检查分镜/素材数"
    );
    for field in ["skies", "assets"] {
        for obj in b[field].as_object().context(field)?.values() {
            let f = obj.as_str().or(obj["file"].as_str()).context("图片路径")?;
            ensure!(
                matches!(
                    f.rsplit('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                    "jpg" | "jpeg" | "png" | "webp" | "pvec"
                ),
                "图片类型错误"
            );
            names.insert(f.to_owned());
        }
    }
    let mut sound = |v: &V| -> Result<()> {
        let f = v["file"].as_str().context("声音路径")?;
        ensure!(f.to_ascii_lowercase().ends_with(".wav"), "音频需 PCM WAV");
        names.insert(f.to_owned());
        Ok(())
    };
    for k in ["music", "narration"] {
        for item in many(&b[k]) {
            sound(item)?
        }
    }
    for shot in arr(&b["shots"]) {
        for fx in arr(&shot["fx"]) {
            sound(fx)?
        }
        for cue in arr(&shot["lines"]) {
            let id = label(cue["id"].as_str().context("字幕编号")?)?;
            if cue["file"].is_string() {
                sound(cue)?
            } else if !yes(&cue["captionOnly"])
                && (cue["end"].is_null() || b["narration"].is_null())
            {
                sound(&json!({"file":format!("sound/{id}.wav")}))?;
            }
        }
    }
    if let Some(movie) = b["movies"].as_object() {
        for f in movie.values() {
            let rel = f.as_str().context("视频路径")?;
            ensure!(rel.ends_with(".pframes"), "视频类型错误");
            names.insert(rel.to_owned());
        }
    }
    ensure!(names.len() <= 400, "素材过多");
    let mut list: Vec<_> = names.into_iter().collect();
    for f in &list {
        safe(f)?
    }
    list.sort();
    Ok(list)
}

pub fn views(t: &V) -> impl Iterator<Item = &'static str> {
    let wide_only = yes(&t["wideOnly"]);
    ["wide", "tall"].into_iter().filter(move |key| !wide_only || *key == "wide")
}

pub fn verify(p: &Path, dir: Option<&Path>) -> Result<V> {
    ensure!(p.metadata()?.len() <= 550 << 20, "绘本过大");
    let mut z = ZipArchive::new(fs::File::open(p)?)?;
    ensure!(z.len() > 0 && z.len() < 1024, "书包条目数不符");
    let mut total = 0;
    let mut seen = HashSet::new();
    for i in 0..z.len() {
        let e = z.by_index(i)?;
        safe(e.name())?;
        ensure!(seen.insert(e.name().to_lowercase()), "书包有重复路径");
        ensure!(
            !e.is_dir()
                && e.size()
                    <= if e.name().ends_with(".json") {
                        8 << 20
                    } else {
                        160 << 20
                    },
            "书包条目不合法"
        );
        total += e.size();
        ensure!(total <= 570 << 20, "书包过大");
    }
    let m: V = serde_json::from_slice(&read_entry(p, "manifest.json")?)?;
    let t: V = serde_json::from_slice(&read_entry(p, "timeline.json")?)?;
    ensure!(
        m["format"] == "pbook"
            && m["version"] == "1.0"
            && t["title"] == m["title"]
            && yes(&t["wideOnly"]) == yes(&m["wideOnly"])
            && !(yes(&m["wideOnly"]) && yes(&m["trail"]))
            && arr(&t["shots"]).len() == arr(&m["chapters"]).len(),
        "不是有效的 PBook 1.0"
    );
    let mut names = files(&t)?;
    let parts = if m["voiceStorage"].is_null() {
        None
    } else {
        let paths = compact::paths(&t)?;
        let sizes = compact::samples(&m["voiceStorage"], paths.len())?;
        names.retain(|name| paths.binary_search(name).is_err());
        names.push(compact::KEY.into());
        Some((paths, sizes))
    };
    names.extend([
        "cover.jpg".into(),
        "story.json".into(),
        "timeline.json".into(),
    ]);
    for mode in views(&t) {
        for i in 0..arr(&t["shots"]).len() {
            names.push(format!("thumbs/{mode}-{i}.jpg"))
        }
    }
    ensure!(
        names.len() + 1 == z.len()
            && names.len() == m["files"].as_object().context("缺少校验值")?.len(),
        "清单与文件不一致"
    );
    let mut checked = HashSet::new();
    for name in &names {
        ensure!(checked.insert(name), "书包重复条目");
        let e = z.by_name(name)?;
        let size = e.size();
        let mut buf = Vec::new();
        e.take(size + 1).read_to_end(&mut buf)?;
        ensure!(
            buf.len() as u64 == size && m["files"][name] == digest(&buf),
            "作品资源校验失败 {name}"
        );
        if let Some(base) = dir {
            if name == compact::KEY {
                let (paths, sizes) = parts.as_ref().context("缺少旁白清单")?;
                compact::decode(base, paths, sizes, &buf)?;
                continue;
            }
            let target = base.join(name);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::File::create_new(target)?.write_all(&buf)?;
        }
    }
    let fps = num(&m["fps"], 0.);
    ensure!(
        fps >= 1.
            && fps <= 60.
            && num(&m["seconds"], 0.) <= MAX_BOOK_SECONDS as f64
            && (num(&m["frames"], 0.) / fps - num(&m["seconds"], 0.)).abs() < 0.0001,
        "帧率或时长不符"
    );
    Ok(m)
}

pub fn pack(dir: &Path, base: &Path, dest: &Path, mut m: V, b: &V, story: &V) -> Result<()> {
    let mut names = files(b)?;
    let compressed = if yes(&story["compactVoice"]) {
        let paths = compact::paths(b)?;
        let (spec, bytes) = compact::encode(base, &paths)?;
        m["voiceStorage"] = spec;
        names.retain(|name| paths.binary_search(name).is_err());
        Some(bytes)
    } else {
        None
    };
    let mut tmp = NamedTempFile::new_in(dest.parent().context("输出路径")?)?;
    let mut zip = ZipWriter::new(tmp.as_file_mut());
    let opts = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(3));
    let mut put = |key: &str, data: &[u8]| -> Result<()> {
        ensure!(m["files"][key].is_null(), "重复条目 {key}");
        m["files"][key] = json!(digest(data));
        zip.start_file(key, opts)?;
        zip.write_all(data)?;
        Ok(())
    };
    put("timeline.json", &serde_json::to_vec(b)?)?;
    put("story.json", &serde_json::to_vec(story)?)?;
    if let Some(bytes) = &compressed {
        put(compact::KEY, bytes)?;
    }
    for name in names {
        put(&name, &fs::read(exists(base, &name)?)?)?
    }
    for mode in views(b) {
        for i in 0..arr(&b["shots"]).len() {
            let name = format!("thumbs/{mode}-{i}.jpg");
            put(&name, &fs::read(dir.join(&name))?)?;
        }
    }
    put("cover.jpg", &fs::read(dir.join("cover.jpg"))?)?;
    zip.start_file("manifest.json", opts)?;
    zip.write_all(&serde_json::to_vec(&m)?)?;
    zip.finish()?;
    if compressed.is_some() {
        let decoded = tempfile::tempdir()?;
        verify(tmp.path(), Some(decoded.path()))?;
    } else {
        verify(tmp.path(), None)?;
    }
    tmp.persist_noclobber(dest)?;
    Ok(())
}
