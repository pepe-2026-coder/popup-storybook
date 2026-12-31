use super::*;
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::{collections::HashSet, io::Cursor};
const RATE: usize = 48000;
fn tick(s: f64) -> usize {
    (s * RATE as f64).round() as usize
}
pub fn length(p: &Path) -> Result<f64> {
    let wav = WavReader::open(p)?;
    let spec = wav.spec();
    ensure!(
        (1..=2).contains(&spec.channels) && spec.sample_rate > 0 && wav.duration() > 0,
        "音频格式不支持"
    );
    let seconds = wav.duration() as f64 / spec.sample_rate as f64;
    ensure!(seconds <= MAX_BOOK_SECONDS as f64, "音频超过30分钟");
    Ok(seconds)
}
fn read(p: &Path) -> Result<Vec<[f32; 2]>> {
    let n = tick(length(p)?);
    ensure!(n > 0, "空音频");
    let mut wav = WavReader::open(p)?;
    let spec = wav.spec();
    let channels = spec.channels as usize;
    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => wav
            .samples::<f32>()
            .collect::<std::result::Result<_, _>>()?,
        SampleFormat::Int => {
            let scale = 2f32.powi(spec.bits_per_sample as i32 - 1);
            wav.samples::<i32>()
                .map(|s| s.map(|x| x as f32 / scale))
                .collect::<std::result::Result<_, _>>()?
        }
    };
    ensure!(
        samples.len() >= channels && samples.iter().all(|x| x.is_finite()),
        "声音采样损坏"
    );
    let last = samples.len() / channels - 1;
    Ok((0..n)
        .map(|i| {
            let x = i as f64 * spec.sample_rate as f64 / RATE as f64;
            let j = (x as usize).min(last);
            let u = x.fract() as f32;
            let sample = |c: usize| {
                let l = samples[j * channels + c];
                l + (samples[(j + 1).min(last) * channels + c] - l) * u
            };
            [sample(0), sample(channels - 1)]
        })
        .collect())
}
fn gain(db: f64) -> f32 {
    10f32.powf(db as f32 / 20.)
}
fn add(
    out: &mut [[f32; 2]],
    start: usize,
    src: &[[f32; 2]],
    db: f64,
    head: f64,
    tail: f64,
    mono: bool,
    duck: Option<(&[f32], f64)>,
) -> Result<()> {
    ensure!(start < out.len() && !src.is_empty(), "音效或讲述超出时间轴");
    let n = src.len().min(out.len() - start);
    let x = &src[..n];
    let peak = x.iter().flatten().fold(0f32, |m, s| m.max(s.abs()));
    ensure!(peak > 1e-5, "音轨无声音");
    let energy: Vec<f32> = x
        .chunks(2400)
        .map(|v| {
            v.iter()
                .map(|p| (p[0] * p[0] + p[1] * p[1]) * 0.5)
                .sum::<f32>()
                / 2400.
        })
        .collect();
    let limit = energy.iter().fold(0f32, |m, &z| m.max(z)) * 0.008;
    let valid = energy.iter().filter(|&&z| z > limit);
    let rms = (valid.clone().sum::<f32>() / valid.count().max(1) as f32).sqrt();
    let factor = (gain(db) / rms.max(1e-6)).min(0.94 / peak);
    let ramp = |i: usize, total: usize| {
        if total == 0 {
            1.
        } else {
            (i as f32 / total.min(n).saturating_sub(1).max(1) as f32).min(1.)
        }
    };
    for (i, s) in x.iter().enumerate() {
        let mut scale = factor * ramp(i, tick(head)) * ramp(n - 1 - i, tick(tail));
        if let Some((env, level)) = duck {
            let j = start + i;
            let k = j / 480;
            let l = env[k];
            let u = j % 480;
            scale *= gain(-level * (l + (env[k + 1] - l) * u as f32 / 480.) as f64)
        }
        for c in 0..2 {
            out[start + i][c] += scale * if mono { (s[0] + s[1]) * 0.5 } else { s[c] }
        }
    }
    Ok(())
}
pub fn plan(book: &V, dir: &Path) -> Result<(V, V)> {
    let fps = math(book, "fps", 24.);
    ensure!((1.0..=60.0).contains(&fps) && fps.fract() == 0., "无效帧率");
    let mut b = book.clone();
    let mut first = 0usize;
    let mut ids = HashSet::new();
    let mut chapters = vec![];
    let shots = b["shots"].as_array_mut().context("缺少分镜")?;
    ensure!((1..=180).contains(&shots.len()), "分镜数越界");
    for (idx, s) in shots.iter_mut().enumerate() {
        s["_first"] = json!(first);
        s["_anchors"] = json!({});
        let mut end = 0.;
        let mut text = String::new();
        let mut anchors = json!({});
        if let Some(lines) = s["lines"].as_array_mut() {
            for line in lines {
                let id = archive::label(txt(&line["id"]))?.to_owned();
                let msg = txt(&line["text"]);
                ensure!(
                    !msg.is_empty() && ids.insert(id.clone()),
                    "空字幕或重复编号 {id}"
                );
                text.push_str(msg);
                let a = math(line, "at", end + math(line, "gap", 0.22));
                ensure!(a >= end - 1e-7, "字幕重叠 {id}");
                let timed = yes(&line["captionOnly"])
                    || (!line["end"].is_null() && !book["narration"].is_null());
                end = if timed {
                    math(line, "end", 0.)
                } else {
                    let path = line["file"]
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("sound/{id}.wav"));
                    let dur = length(&archive::exists(dir, &path)?)?;
                    line["_audio"] = json!(path);
                    a + dur
                };
                ensure!(end > a && end <= MAX_BOOK_SECONDS as f64, "字幕时间错误 {id}");
                anchors[&id] = json!(a);
                line["_at"] = json!(a);
                line["_end"] = json!(end);
            }
        }
        s["_anchors"] = anchors;
        let seconds = math(s, "duration", 0.).max(end + math(s, "tail", 0.4));
        ensure!(seconds > 0. && seconds <= MAX_BOOK_SECONDS as f64, "镜长不正确");
        let n = (seconds * fps - 1e-8).ceil() as usize;
        ensure!(
            n > 0 && first + n <= MAX_BOOK_SECONDS * fps as usize,
            "单卷时长超过30分钟（含片尾和留白）"
        );
        s["_frames"] = json!(n);
        s["_seconds"] = json!(n as f64 / fps);
        chapters.push(json!({"label":s["label"].as_str().map(str::to_owned).unwrap_or_else(||format!("第 {} 幕",idx+1)),"start":first as f64/fps,"duration":n as f64/fps,"note":txt(&s["note"]),"text":text}));
        first += n;
    }
    let mut m = json!({"format":"pbook","version":"1.0","fps":fps as u32,"frames":first,"title":book["title"],"seconds":first as f64/fps,"voice":"","chapters":chapters,"files":{},"trail":book["trail"].is_object()||book["movies"].is_object()});
    if yes(&book["wideOnly"]) {
        ensure!(!yes(&m["trail"]), "仅横版不能同时设置竖屏路线或视频轨");
        m["wideOnly"] = json!(true);
    }
    if book["trail"].is_object() {
        let legs = arr(&book["trail"]["legs"]);
        let mut start = 0;
        ensure!(!legs.is_empty(), "缺少竖屏路线");
        for (i, leg) in legs.iter().enumerate() {
            let j = leg["start"].as_u64().context("竖屏起始幕")? as usize;
            ensure!(
                j > start && (i > 0 || j == 1) && j <= arr(&book["shots"]).len(),
                "竖屏段落顺序错误"
            );
            let stop = legs
                .get(i + 1)
                .and_then(|s| s["start"].as_u64())
                .map(|s| s as usize)
                .unwrap_or(arr(&book["shots"]).len() + 1);
            ensure!(
                stop > j && stop <= arr(&book["shots"]).len() + 1,
                "竖屏段落越界"
            );
            let f = math(&b["shots"][j - 1], "_first", 0.);
            let mut an = json!({});
            let mut len = 0.;
            for shot in &arr(&b["shots"])[j - 1..stop - 1] {
                let off = (math(shot, "_first", 0.) - f) / fps;
                for (k, v) in shot["_anchors"].as_object().unwrap() {
                    an[k] = json!(off + num(v, 0.))
                }
                len += math(shot, "_seconds", 0.);
            }
            let l = &mut b["trail"]["legs"][i];
            l["_first"] = json!(f);
            l["_seconds"] = json!(len);
            l["_anchors"] = an;
            let mut last = (-1., -1.);
            ensure!(arr(&l["travel"]).len() >= 2, "缺少推进关键帧");
            for a in arr(&l["travel"]) {
                let point = (anchor(&a[0], 0., l), num(&a[1], 0.));
                ensure!(
                    point.0 > last.0 && point.1 >= last.1 && point.1 < 10000.,
                    "竖屏推进必须递增"
                );
                last = point;
            }
            start = j;
        }
    }
    Ok((b, m))
}
pub fn mix(b: &V, m: &V, dir: &Path, tall: bool) -> Result<Vec<u8>> {
    let mut out = vec![[0f32; 2]; tick(num(&m["seconds"], 0.))];
    let mut env = vec![0f32; out.len() / 480 + 2];
    let fps = num(&m["fps"], 24.);
    let mut intervals = vec![];
    for item in many(&b["narration"]) {
        let src = read(&archive::exists(dir, txt(&item["file"]))?)?;
        let start = tick(math(item, "at", 0.));
        let a = tick(math(item, "start", 0.));
        let z = tick(math(item, "stop", src.len() as f64 / RATE as f64));
        ensure!(
            a < z && z <= src.len() && start <= out.len() && z - a <= out.len() - start,
            "讲述超出时间轴"
        );
        add(
            &mut out,
            start,
            &src[a..z],
            -18. + math(item, "db", 0.),
            math(item, "in", 0.025),
            math(item, "out", 0.045),
            true,
            None,
        )?;
        intervals.push((
            start as f64 / RATE as f64,
            (start + z - a) as f64 / RATE as f64,
        ));
    }
    let mut spoken = vec![];
    for shot in arr(&b["shots"]) {
        let base = math(shot, "_first", 0.) / fps;
        for line in arr(&shot["lines"]) {
            if yes(&line["captionOnly"]) {
                continue;
            }
            let a = base + math(line, "_at", 0.);
            let z = base + math(line, "_end", 0.);
            if let Some(rel) = line["_audio"].as_str() {
                let samples = read(&archive::exists(dir, rel)?)?;
                add(
                    &mut out,
                    tick(a),
                    &samples,
                    -18. + math(line, "db", 0.),
                    0.005,
                    0.015,
                    true,
                    None,
                )?;
            } else {
                ensure!(
                    intervals
                        .iter()
                        .any(|(l, r)| a >= l - 0.05 && z <= r + 0.05),
                    "字幕超过讲述 {}",
                    line["id"]
                )
            }
            spoken.push((a, z));
        }
        for e in arr(&shot["fx"]) {
            if tall && arr(&b["trail"]["skipFx"]).contains(&e["file"]) {
                continue;
            }
            let src = read(&archive::exists(dir, txt(&e["file"]))?)?;
            let pos = base + anchor(&e["at"], 0., shot);
            ensure!(pos >= 0., "音效越界");
            add(
                &mut out,
                tick(pos),
                &src,
                math(e, "db", -29.),
                0.005,
                0.08,
                false,
                None,
            )?;
        }
    }
    if spoken.is_empty() {
        spoken = intervals
    }
    for (a, z) in spoken {
        for i in
            (((a - 0.23) * 100.) as usize)..(((z + 0.47) * 100.).ceil() as usize).min(env.len())
        {
            let t = i as f64 / 100.;
            let value = ((t - a + 0.23) / 0.23)
                .min((z + 0.46 - t) / 0.46)
                .clamp(0., 1.);
            env[i] = env[i].max(value as f32);
        }
    }
    for song in many(&b["music"]) {
        let src = read(&archive::exists(dir, txt(&song["file"]))?)?;
        add(
            &mut out,
            tick(math(song, "at", 0.)),
            &src,
            math(song, "db", -23.),
            math(song, "in", 0.25),
            math(song, "out", 1.1),
            false,
            Some((&env, math(song, "duck", 7.))),
        )?;
    }
    let scale =
        32767. * (0.89 / out.iter().flatten().fold(0.001f32, |m, x| m.max(x.abs()))).min(1.);
    let mut result = Cursor::new(Vec::with_capacity(out.len() * 4 + 44));
    let mut writer = WavWriter::new(
        &mut result,
        WavSpec {
            channels: 2,
            sample_rate: RATE as u32,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        },
    )?;
    for v in out.into_iter().flatten() {
        writer.write_sample((v * scale) as i16)?
    }
    writer.finalize()?;
    Ok(result.into_inner())
}
