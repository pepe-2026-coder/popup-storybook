use super::*;
use skia_safe as sk;
#[path = "../video.rs"]
mod video;
fn stamp(t: f64) -> String {
    let ms = (t * 1000.).round() as u64;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3600000,
        ms / 60000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}
fn captions(r: &render::Renderer, dir: &Path) -> Result<()> {
    let mut srt = String::from("\u{feff}");
    let mut notes = format!("# {}\n", txt(&r.b["title"]));
    let mut n = 0;
    for (i, s) in arr(&r.b["shots"]).iter().enumerate() {
        let first = math(s, "_first", 0.) / math(&r.m, "fps", 24.);
        notes += &format!(
            "\n## {} {}\n\n{}\n\n",
            i + 1,
            txt(&s["label"]),
            txt(&s["note"])
        );
        for line in arr(&s["lines"]) {
            n += 1;
            let a = stamp(first + math(line, "_at", 0.));
            let z = stamp(first + math(line, "_end", 0.));
            let msg = txt(&line["text"]);
            srt += &format!("{n}\n{a} --> {z}\n{msg}\n\n");
            notes += &format!("- {a} {msg}\n");
        }
    }
    fs::write(dir.join("captions.srt"), srt)?;
    fs::write(dir.join("storyboard.md"), notes)?;
    Ok(())
}
pub fn proof(b: &V, args: &[String]) -> Result<V> {
    let mix = has(args, "--mix");
    let one = args[0] == "preview";
    let id=txt(&b["id"]);
    studio::guard(id)?;
    let full=mix&&!one&&option(args,"--scene","").is_empty();
    let ticket=if full {studio::begin(b,"mix")?} else {None};
    let _meter=if mix{meter::start(id,"proof")}else{None};
    let base = media(b)?;
    if full && ticket.is_some(){human::enforce(b,&base)?;}
    if mix {
        listen::enforce(b, &base)?;
    }
    let (t, pending) = compose::compile(b, !mix)?;
    if mix {
        review::enforce(b, &t, &base)?;
    }
    check(&t, &base)?;
    let r = render::Renderer::new(&t, &base)?;
    let sid = if one {
        args.get(2).context("请给幕号")?.as_str()
    } else {
        option(args, "--scene", "")
    };
    let ids: Vec<_> = arr(&b["scenes"])
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            if sid.is_empty() || s["id"] == sid {
                Some(i)
            } else {
                None
            }
        })
        .collect();
    ensure!(!ids.is_empty(), "找不到幕号 {sid}");
    let out = root()?.join("导出");
    if one {
        let f = &r.b["shots"][ids[0]];
        let pos = option(args, "--at", "0.62").parse::<f64>()?.clamp(0., 1.);
        let frame = (math(f, "_first", 0.) + pos * (math(f, "_frames", 1.) - 1.)).round() as usize;
        let target = if has(args, "--out") {
            PathBuf::from(option(args, "--out", ""))
        } else {
            archive::fresh(&out, "预演", ".jpg")?
        };
        fs::File::create_new(&target)?.write_all(&r.frame(
            frame,
            has(args, "--tall"),
            360,
            true,
        )?)?;
        return Ok(json!(target));
    }
    let dir = archive::fresh(&out, &format!("{}-预演", txt(&b["id"])), "")?;
    fs::create_dir(&dir)?;
    for view in archive::views(&t) {
        let tall = view == "tall";
        let (w, h, mode, cols) = if tall {
            (216, 384, "tall", 6)
        } else {
            (480, 270, "wide", 4)
        };
        for (page, group) in ids.chunks(12).enumerate() {
            let n = group.len() as i32 * 2;
            let cols = cols.min(n);
            let mut target =
                sk::surfaces::raster_n32_premul((w * cols, h * ((n + cols - 1) / cols)))
                    .context("校样画布")?;
            target.canvas().clear(sk::Color::new(0xff202a34));
            for (j, &i) in group.iter().enumerate() {
                let shot = &r.b["shots"][i];
                let start = math(shot, "_first", 0.);
                let len = math(shot, "_frames", 1.);
                let last = if i + 1 == arr(&r.b["shots"]).len() {
                    (1. - math(&t, "fadeOut", 0.62) / math(shot, "_seconds", 1.)).clamp(0.55, 0.86)
                } else {
                    0.76
                };
                for (k, q) in [if i == 0 { 0. } else { 0.28 }, last]
                    .into_iter()
                    .enumerate()
                {
                    let f = (start + q * (len - 1.)).round() as usize;
                    let img = r.paint(f, tall, w.min(h), true)?.image_snapshot();
                    let index = (j * 2 + k) as i32;
                    target.canvas().draw_image(
                        &img,
                        ((index % cols * w) as f32, (index / cols * h) as f32),
                        None,
                    );
                }
            }
            fs::write(
                dir.join(format!("{mode}-{}.jpg", page + 1)),
                render::jpeg(&target.image_snapshot(), 92)?,
            )?;
        }
    }
    if mix {
        captions(&r, &dir)?;
        for view in archive::views(&t) {
            let tall = view == "tall";
            fs::write(
                dir.join(if tall { "mix-tall.wav" } else { "mix.wav" }),
                audio::mix(&r.b, &r.m, &base, tall)?,
            )?;
        }
    }
    if full {studio::finish(id,"mix",ticket,&dir.to_string_lossy())?;}
    Ok(
        json!({"folder":dir,"pending":pending,"seconds":r.m["seconds"],"shots":ids.len(),"mix":mix,"sheets":ids.len().div_ceil(12)}),
    )
}
pub fn ffmpeg() -> Result<PathBuf> {
    let p = root()?.join("bin/ffmpeg.exe");
    if p.is_file() {
        return Ok(p);
    }
    Ok(PathBuf::from("ffmpeg"))
}
fn cache_version<'a>(version: &'a str, request: &str) -> &'a str {
    // Reuse cached files only for releases with identical encoding settings.
    match (version, request) {
        ("2.2.0", "hevc") => "2.1.5",
        ("2.1.5" | "2.2.0", "auto" | "nvenc" | "qsv" | "cpu") => "2.1.4",
        _ => version,
    }
}
fn file_digest(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}
pub fn export(name: &str, args: &[String]) -> Result<V> {
    let progress = has(args, "--progress");
    let started = std::time::Instant::now();
    let p = if Path::new(name).is_file() {
        PathBuf::from(name)
    } else {
        lookup(name)?
    };
    let mode = option(args, "--mode", "both");
    let short = option(args, "--short", "1080").parse::<i32>()?;
    let rate = option(args, "--fps", "0").parse::<i32>()?;
    let cc = !has(args, "--no-cc");
    let request = option(args, "--encoder", "auto");
    let workers = option(args, "--workers", "0").parse::<usize>()?;
    ensure!(
        matches!(request, "auto" | "cpu" | "nvenc" | "qsv" | "hevc") && workers <= 16,
        "编码器请选择 auto、nvenc、hevc、qsv、cpu，绘制线程数为 0 至 16"
    );
    ensure!(
        matches!(mode, "wide" | "tall" | "both")
            && [540, 720, 1080].contains(&short)
            && [0, 24, 30].contains(&rate),
        "请检查画幅、帧率和短边尺寸"
    );
    let tag = digest(
        format!(
            "{}-{mode}-{short}-{rate}-{cc}-{request}-{workers}-{}",
            file_digest(&p)?,
            cache_version(env!("CARGO_PKG_VERSION"), request)
        )
        .as_bytes(),
    );
    let index = root()?
        .join("工程/.索引")
        .join(format!("native-{tag}.json"));
    let out = root()?.join("导出");
    if let Ok(cache) = get(&index) {
        if let Some(written) = cache["hashes"].as_object() {
            if !written.is_empty()
                && written.iter().all(|(rel, hash)| {
                    archive::exists(&out, rel)
                        .and_then(|f| file_digest(&f))
                        .is_ok_and(|s| s == txt(hash))
                })
            {
                let mut v = cache["result"].clone();
                v["cached"] = json!(true);
                if progress {
                    eprintln!(
                        "完成 · 100% · 已复用校验通过的文件 · 耗时 {:.1}s",
                        started.elapsed().as_secs_f64()
                    );
                }
                let m:V=serde_json::from_slice(&archive::read_entry(&p,"manifest.json")?)?;
                studio::exported(txt(&m["project"]),"export",&p,&v["files"].to_string(),mode)?;
                return Ok(v);
            }
        }
    }
    let decoder = Decoder::open(&p)?;
    let project=txt(&decoder.manifest["project"]);
    let _meter=meter::start(project,"export");
    let mut monitor = video::Monitor::new(&decoder.manifest);
    let r = &decoder.engine;
    ensure!(mode != "tall" || !yes(&r.b["wideOnly"]), "本书仅提供横版");
    let suffix = match request {
        "nvenc" => "-NVENC",
        "hevc" => "-HEVC",
        "qsv" => "-QSV",
        "cpu" => "-x264",
        _ => "",
    };
    let dest = archive::fresh(&out, txt(&r.m["title"]), suffix)?;
    let work = tempfile::tempdir_in(&out)?;
    let temp = work.path();
    let exe = ffmpeg()?;
    let mut files = json!({});
    let mut encoding = json!({});
    let mut crops = vec![];
    for view in archive::views(&r.b) {
        if mode != "both" && view != mode {
            continue;
        }
        let spec = video::Video {
            tall: view == "tall",
            short,
            rate,
            cc,
        };
        let (w, h) = spec.dimensions();
        let plan = spec.plan(&exe, request, workers)?;
        let start = std::time::Instant::now();
        let mut next_percent = 0;
        let mut next_update = 0.0;
        let mut mix_end = 0.0;
        let mut encode_end = 0.0;
        let mp4 = spec.encode(&decoder, &exe, temp, plan, |step| {
            monitor.update(spec.tall, plan, step);
            let elapsed = start.elapsed().as_secs_f64();
            match step {
                video::Progress::Mixing => {
                    if progress { eprintln!("{view} · 正在准备音轨"); }
                }
                video::Progress::Encoding { done, total, eta_seconds } => {
                    if done == 0 { mix_end = elapsed; }
                    let pct = done * 100 / total;
                    if progress && (pct >= next_percent || elapsed >= next_update) {
                        let eta = eta_seconds.map(|s| format!(" · 本画幅编码预计剩余 {s}s")).unwrap_or_default();
                        eprintln!(
                            "{view} · 编码中 · {} · {} 线程 · {pct}% · {done}/{total} · 已用 {elapsed:.1}s{eta}",
                            plan.encoder.label(), plan.workers,
                        );
                        next_percent = pct + 5;
                        next_update = elapsed + 15.0;
                    }
                }
                video::Progress::Verifying => {
                    encode_end = elapsed;
                    if progress { eprintln!("{view} · 正在校验音画 · 已用 {elapsed:.1}s"); }
                }
            }
            Ok(())
        })?;
        let elapsed = start.elapsed().as_secs_f64();
        encoding[view] = json!({
            "encoder":plan.encoder.name(),"workers":plan.workers,"seconds":elapsed,
            "mixSeconds":mix_end,"encodeSeconds":encode_end-mix_end,
            "verifySeconds":elapsed-encode_end,"bytes":fs::metadata(&mp4)?.len()
        });
        if progress {
            eprintln!("{view} · 校验通过，正在生成封面 · 已用 {elapsed:.1}s");
        }
        for (a, b) in [(3, 4), (4, 3)] {
            let unit = (w / a).min(h / b);
            let path = temp.join(format!("{view}-{a}x{b}.jpg"));
            ensure!(
                video::command(&exe)
                    .args(["-v", "error", "-nostdin", "-i"])
                    .arg(&mp4)
                    .args([
                        "-vf",
                        &format!(
                            "format=yuv444p,crop={}:{}:(iw-ow)/2:(ih-oh)/2:exact=1",
                            a * unit,
                            b * unit
                        ),
                        "-frames:v",
                        "1",
                        "-q:v",
                        "2",
                        "-update",
                        "1"
                    ])
                    .arg(&path)
                    .status()?
                    .success(),
                "封面抽帧失败"
            );
            crops.push((render::decode(&fs::read(path)?)?, 180 * b / a));
        }
        files[view] = json!(dest.join(format!("{view}.mp4")));
    }
    let mut page =
        sk::surfaces::raster_n32_premul((184 * crops.len() as i32, 244)).context("校样")?;
    page.canvas().clear(sk::Color::new(0xff202a34));
    for (i, (img, height)) in crops.iter().enumerate() {
        page.canvas().draw_image_rect_with_sampling_options(
            img,
            None,
            sk::Rect::from_xywh(
                (2 + 184 * i) as f32,
                ((244 - height) / 2) as f32,
                180.,
                *height as f32,
            ),
            sk::FilterMode::Linear,
            &sk::Paint::default(),
        );
    }
    fs::write(
        temp.join("封面校样.jpg"),
        render::jpeg(&page.image_snapshot(), 94)?,
    )?;
    captions(r, temp)?;
    let mut hashes = json!({});
    for entry in fs::read_dir(temp)?.flatten() {
        let rel = format!(
            "{}/{}",
            dest.file_name().unwrap().to_string_lossy(),
            entry.file_name().to_string_lossy()
        );
        hashes[&rel] = json!(file_digest(&entry.path())?);
    }
    fs::rename(temp, &dest)?;
    monitor.finish();
    let result = json!({"files":files,"covers":dest.join("封面校样.jpg"),"cached":false,"encoding":encoding});
    save(
        &index,
        &serde_json::to_vec(&json!({"hashes":hashes,"result":result}))?,
    )?;
    if progress {
        eprintln!(
            "完成 · 100% · 总耗时 {:.1}s · {}",
            started.elapsed().as_secs_f64(),
            dest.display()
        );
    }
    studio::exported(project,"export",&p,&result["files"].to_string(),mode)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_h264_cache_on_known_upgrade_only() -> Result<()> {
        for codec in ["auto", "cpu", "nvenc", "qsv"] {
            assert_eq!(cache_version("2.1.5", codec), "2.1.4");
            assert_eq!(cache_version("2.2.0", codec),"2.1.4");
            assert_eq!(cache_version("2.1.6", codec), "2.1.6");
        }
        assert_eq!(cache_version("2.1.5", "hevc"), "2.1.5");
        let dir = tempfile::tempdir()?;
        let sample = dir.path().join("sample.mp4");
        let bytes = vec![123; 123_456];
        fs::write(&sample, &bytes)?;
        assert_eq!(file_digest(&sample)?, digest(&bytes));
        Ok(())
    }
}
