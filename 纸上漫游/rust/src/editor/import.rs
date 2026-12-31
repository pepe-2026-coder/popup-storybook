use super::*;
fn file(base: &Path, a: &V) -> Result<PathBuf> {
    let p = Path::new(txt(&a["file"]));
    ensure!(!p.as_os_str().is_empty(), "缺少输入文件");
    Ok(base.join(p).canonicalize().context("找不到剪辑源文件")?)
}
fn frames(base: &Path, s: &V) -> Result<String> {
    let f = file(base, s)?;
    let rate = s["fps"].as_u64().unwrap_or(24);
    let start = math(s, "start", 0.);
    let count = (math(s, "length", 1.) * rate as f64 - 1e-7).ceil() as usize;
    ensure!(
        (1..=60).contains(&rate) && start >= 0. && (1..=18000).contains(&count),
        "检查 fps、start 和 length"
    );
    let mut sizes = Vec::new();
    let mut image = vec![];
    let mut add = |data: Vec<u8>| -> Result<()> {
        ensure!(
            image.len() + data.len() < 159 << 20,
            "请降低帧率、尺寸或时长"
        );
        render::decode(&data)?;
        sizes.push(data.len() as u32);
        image.extend(data);
        Ok(())
    };
    let ext = f
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if f.is_dir() {
        let rec = get(&f.join("recording.json"))?;
        let rows = arr(&rec);
        ensure!(
            !rows.is_empty()
                && rows
                    .windows(2)
                    .all(|p| num(&p[0]["t"], 0.) <= num(&p[1]["t"], 0.)),
            "录屏时标有误"
        );
        for n in 0..count {
            let t = start + n as f64 / rate as f64;
            let i = rows
                .partition_point(|r| math(r, "t", 0.) <= t)
                .saturating_sub(1);
            let p = archive::exists(&f, txt(&rows[i]["name"]))?;
            add(fs::read(p)?)?;
        }
    } else if matches!(ext.as_str(), "jpg" | "jpeg" | "webp" | "png") {
        add(render::jpeg(&render::decode(&fs::read(f)?)?, 96)?)?;
    } else {
        ensure!(
            matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv" | "avi"),
            "不支持的视频"
        );
        let size = s["maxSide"].as_u64().unwrap_or(1440);
        ensure!((360..=2160).contains(&size), "maxSide 应在 360 到 2160");
        let dir = tempfile::tempdir()?;
        let vf=format!("fps={rate},scale={size}:{size}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos");
        let status = Command::new(movie::ffmpeg()?)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-protocol_whitelist",
                "file",
                "-ss",
                &start.to_string(),
                "-i",
            ])
            .arg(f)
            .args([
                "-map",
                "0:v:0",
                "-an",
                "-vf",
                &vf,
                "-frames:v",
                &count.to_string(),
                "-threads",
                "4",
                "-q:v",
                "3",
            ])
            .arg(dir.path().join("%06d.jpg"))
            .status()?;
        ensure!(status.success(), "导入视频失败");
        for n in 1..=count {
            let p = dir.path().join(format!("{n:06}.jpg"));
            if !p.exists() && n == count && count > 1 {
                break;
            }
            add(fs::read(p).context("片段超出原片长度")?)?;
        }
    }
    let mut buf = b"PBFRM01\0".to_vec();
    for n in [sizes.len() as u32, rate as u32].into_iter().chain(sizes) {
        buf.extend(n.to_le_bytes())
    }
    buf.append(&mut image);
    let rel = format!("reels/{}.pframes", &digest(&buf)[..18]);
    if !base.join(&rel).exists() {
        save(&base.join(&rel), &buf)?
    }
    Ok(rel)
}
fn extract(base: &Path, item: &mut V) -> Result<()> {
    if item["tempo"].is_null() && !yes(&item["extract"]) {
        return Ok(());
    }
    let f = file(base, item)?;
    let start = math(item, "start", 0.);
    let tempo = math(item, "tempo", 1.);
    ensure!(
        (0.5..=2.).contains(&tempo) && start >= 0.,
        "音频语速或起点有误"
    );
    let temp = tempfile::tempdir()?;
    let out = temp.path().join("voice.wav");
    let mut cmd = Command::new(movie::ffmpeg()?);
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-ss",
        &start.to_string(),
    ]);
    if let Some(end) = item["stop"].as_f64() {
        ensure!(end > start, "音频终点有误");
        cmd.args(["-t", &(end - start).to_string()]);
    }
    let status = cmd
        .arg("-i")
        .arg(f)
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-af",
            &format!("atempo={tempo},apad=pad_dur=0.12"),
            "-ar",
            "48000",
            "-ac",
            "1",
        ])
        .arg(&out)
        .status()?;
    ensure!(status.success(), "导入原声失败");
    let bytes = fs::read(out)?;
    let rel = format!("reels/{}.wav", &digest(&bytes)[..18]);
    if !base.join(&rel).exists() {
        save(&base.join(&rel), &bytes)?
    }
    for k in ["start", "stop", "tempo", "extract"] {
        item.as_object_mut().context("音频字段")?.remove(k);
    }
    item["file"] = json!(rel);
    Ok(())
}
pub fn timeline(file: &str, args: &[String]) -> Result<V> {
    let src = Path::new(file).canonicalize()?;
    let base = src.parent().context("路径")?;
    let mut b = get(&src)?;
    let cut = args[0] == "cut";
    if cut {
        let inputs = b
            .as_object_mut()
            .context("剪辑 JSON")?
            .remove("inputs")
            .context("需要 inputs")?;
        b["movies"] = json!({});
        for (k, item) in inputs.as_object().context("inputs 字典")? {
            b["movies"][k] = json!(frames(base, item)?)
        }
        if let Some(arr) = b["narration"].as_array_mut() {
            for item in arr {
                extract(base, item)?
            }
        } else if b["narration"].is_object() {
            extract(base, &mut b["narration"])?
        }
        for shot in b["shots"].as_array_mut().context("shots 数组")? {
            if shot["tail"].is_null() {
                shot["tail"] = json!(0)
            }
        }
    }
    for key in ["assets", "skies"] {
        if b[key].is_null() {
            b[key] = json!({})
        }
    }
    let title = label(option(args, "--title", txt(&b["title"])))?.to_owned();
    b["title"] = json!(title);
    let voice = option(args, "--voice", txt(&b["voice"]));
    let mut draft = freeze(&b, &title, voice, false);
    let dir = path(&title)?;
    if has(args, "--preview") {
        let r = render::Renderer::new(&b, base)?;
        let folder = archive::fresh(&root()?.join("导出"), &format!("{title}-剪辑"), "")?;
        fs::create_dir(&folder)?;
        for (i, s) in arr(&r.b["shots"]).iter().enumerate() {
            for tall in [false, true] {
                let f = math(s, "_first", 0.) + math(s, "_frames", 0.) * 0.5;
                fs::write(
                    folder.join(format!(
                        "{}-{}.jpg",
                        i + 1,
                        if tall { "tall" } else { "wide" }
                    )),
                    r.frame(f as usize, tall, 270, true)?,
                )?;
            }
        }
        fs::write(folder.join("mix.wav"), audio::mix(&r.b, &r.m, base, false)?)?;
        return Ok(json!({"folder":folder,"seconds":r.m["seconds"]}));
    }
    if dir.join("draft.json").exists() {
        let old = get(&dir.join("draft.json"))?;
        ensure!(old == draft, "同名项目已存在，请另取 --title");
        return build(&json!(title), 0);
    }
    ensure!(!dir.exists(), "项目名已被使用，请另取 --title");
    fs::create_dir_all(dir.parent().unwrap())?;
    let tmp = tempfile::tempdir_in(dir.parent().unwrap())?;
    let staged = tmp.path().join("draft");
    for name in archive::files(&b)? {
        save(
            &staged.join("source").join(&name),
            &fs::read(archive::exists(base, &name)?)?,
        )?
    }
    draft["title"] = json!(title);
    history(&staged, &draft)?;
    render::Renderer::new(&b, &staged.join("source"))?;
    fs::rename(staged, &dir)?;
    build(&json!(title), 0)
}
