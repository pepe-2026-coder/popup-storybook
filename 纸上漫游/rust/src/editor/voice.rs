use super::*;
use std::process::Stdio;
pub fn config() -> Result<V> {
    let file = root()?.join("素材/音色/profiles.json");
    if file.exists() {
        get(&file)
    } else {
        Ok(serde_json::from_str(include_str!(
            "../../../语音/presets.json"
        ))?)
    }
}
pub fn profile(key: &str) -> Result<V> {
    let cfg = config()?;
    let id = if key.is_empty() {
        txt(&cfg["default"])
    } else {
        key
    };
    cfg["items"]
        .as_object()
        .context("音色配置")?
        .values()
        .find(|p| txt(&p["id"]).eq_ignore_ascii_case(id) || p["name"] == id)
        .cloned()
        .context("没有这个音色，请使用 voices 查询")
}
pub fn manage(args: &[String]) -> Result<V> {
    let mut cfg = config()?;
    let v = |i: usize| args.get(i).map(String::as_str).unwrap_or_default();
    let cmd = v(1);
    if matches!(cmd, "" | "list") {
        return Ok(cfg);
    }
    let id = &v(2).to_lowercase();
    label(id)?;
    let known = cfg["items"][id].is_object();
    if cmd != "add" {
        ensure!(known, "未知音色")
    }
    match cmd {
        "default" => cfg["default"] = json!(id),
        "rename" => {
            ensure!(!v(3).is_empty(), "需要名称");
            cfg["items"][id]["name"] = json!(v(3))
        }
        "add" => {
            ensure!(!known && !v(3).is_empty(), "名称重复或缺少名称");
            let mut p = profile(v(4))?;
            p["name"] = json!(v(3));
            p["id"] = json!(id);
            if !v(5).is_empty() {
                p["style"] = json!(v(5))
            }
            cfg["items"][id] = p;
        }
        "remove" => {
            ensure!(
                cfg["default"] != *id && !matches!(id.as_str(), "vivian" | "uncle_fu" | "serena"),
                "保留默认与内置音色"
            );
            cfg["items"].as_object_mut().unwrap().remove(id);
        }
        _ => bail!("voices list|default ID|rename ID 名称|add 新ID 显示名 基础ID [风格]|remove ID"),
    }
    save(
        &root()?.join("素材/音色/profiles.json"),
        &serde_json::to_vec_pretty(&cfg)?,
    )?;
    Ok(cfg)
}
pub fn device(choice: &str) -> Result<V> {
    let file = root()?.join("语音/device.json");
    let mut cfg = if file.is_file() {
        get(&file)?
    } else {
        json!({"device":"cpu"})
    };
    if !choice.is_empty() {
        ensure!(matches!(choice, "gpu" | "cpu"), "device gpu|cpu");
        if choice == "gpu" {
            ensure!(
                root()?.join("语音/runtime/DirectML.dll").exists(),
                "未安装本地 DirectML 组件"
            )
        }
        cfg["device"] = json!(choice);
        save(&file, &serde_json::to_vec(&cfg)?)?;
    }
    let mode = std::env::var("PBOOK_TTS_DEVICE")
        .ok()
        .unwrap_or_else(|| txt(&cfg["device"]).to_owned());
    ensure!(
        matches!(mode.as_str(), "cpu" | "gpu"),
        "PBOOK_TTS_DEVICE 只支持 cpu 或 gpu"
    );
    Ok(merge(
        &engine::Pack::locate(&root()?).status(),
        &json!({"configured":cfg["device"],"device":mode,"predictor":if mode=="gpu"{"DirectML"}else{"CPU"},"other":"CPU","newTakesOnly":true}),
    ))
}
mod engine;
mod tokenizer;

fn wav(pcm: &[f32]) -> Result<Vec<u8>> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    ensure!(pcm.iter().all(|x| x.is_finite()), "配音采样异常");
    let peak = pcm.iter().fold(0f32, |v, x| v.max(x.abs()));
    ensure!(peak > 0.001, "配音没有可听声音");
    let gain = 32767. * (0.95 / peak).min(1.);
    let mut writer = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels: 1,
            sample_rate: 24000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for x in pcm {
        writer.write_sample((gain * x).round() as i16)?;
    }
    writer.finalize()?;
    Ok(bytes.into_inner())
}

mod queue;
pub use queue::validate;
fn render_take(dir: &Path, t: &V, session: &mut engine::Engine, gpu: bool) -> Result<f64> {
    let id = label(txt(&t["id"]))?;
    let dest = dir.join(format!("{id}.wav"));
    let direction = [txt(&t["style"]).trim(), txt(&t["direction"]).trim()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let seed = t["seed"].as_u64().unwrap_or(326);
    let pcm = session
        .speak(txt(&t["voice"]), txt(&t["text"]), &direction, seed)
        .with_context(|| format!("录制 {id} 失败"))?;
    let data = wav(&pcm)?;
    let meta = json!({"engine":"rust-onnx","device":if gpu {"gpu"}else{"cpu"},"take":{
            "id":id,"model":engine::MODEL,"voice":t["voice"],"text":t["text"],"direction":direction,
            "seed":seed,"temperature":engine::TEMPERATURE},"seconds":pcm.len() as f64/24000.,"sha256":digest(&data)});
    save(
        &dir.join(format!("{id}.voice.json")),
        &serde_json::to_vec_pretty(&meta)?,
    )?;
    save(&dest, &data)?;
    Ok(pcm.len() as f64 / 24000.)
}
fn job_lock(task: &Path) -> Result<Option<fs::File>> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(task.with_extension("lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub fn worker(id: &str, job: &str, workers: usize) -> Result<V> {
    let p = path(id)?.join("jobs").join(format!("{}.json", label(job)?));
    let Some(_lock) = job_lock(&p)? else {
        return Ok(json!({"state":"running"}));
    };
    studio::guard(id)?;
    validate(workers, "")?;
    let _meter=meter::start(id,"tts");
    let work = (|| -> Result<V> {
        let spec = get(&p)?;
        let dir = root()?.join("素材/讲述").join(id);
        let task = dir.join(format!("{job}.json"));
        save(&task, &serde_json::to_vec(&spec)?)?;
        queue::run(&dir, &p, &spec, workers)
    })();
    let result = match work {
        Ok(v) => v,
        Err(e) => json!({"state":"failed","reason":format!("{e:#}")}),
    };
    save(&p.with_extension("result"), &serde_json::to_vec(&result)?)?;
    Ok(result)
}
pub fn early(data: V, workers: usize, mode: &str) -> Result<V> {
    let b = if data["scenes"].is_array() {
        let scenes=arr(&data["scenes"]).iter().map(|s|{
 let mut v=json!({"text":s["text"],"id":s["id"],"acting":s["acting"],"silent":s["silent"]});
 if s["audio"].is_string(){v["silent"]=json!(true)}v}).collect::<Vec<_>>();
        compose::draft(
            json!({"title":data["title"],"project":data["project"],"voice":data["voice"],"voiceProfile":data["voiceProfile"],"scenes":scenes,"narration":data["narration"]}),
        )?
    } else {
        story(&data, false)?
    };
    record(&b, workers, mode)
}
pub fn record(b: &V, workers: usize, mode: &str) -> Result<V> {
    studio::record(b)?;
    validate(workers, mode)?;
    let mut scenes = vec![];
    let mut lines = vec![];
    let id = txt(&b["id"]);
    let dir = path(id)?;
    let mut takes = Vec::new();
    if !b["narration"].is_string() && b["master"].is_null() {
        let p = if b["voiceProfile"].is_object() {
            b["voiceProfile"].clone()
        } else {
            profile(txt(&b["voice"]))?
        };
        for scene in arr(&b["scenes"]) {
            if yes(&scene["silent"]) || scene["audio"].is_string() {
                continue;
            }
            let text = compose::lines(scene).join("");
            ensure!(
                (1..=300).contains(&text.trim().chars().count()),
                "每幕文字 1 到 300 字"
            );
            let f = compose::speech(b, scene)?;
            let key = Path::new(&f).file_stem().unwrap().to_string_lossy();
            scenes.push(scene["id"].clone());
            lines.push(json!({"id":scene["id"],"text":scene["text"],"acting":scene["acting"]}));
            takes.push(json!({"id":key,"voice":p["voice"],"style":p["style"],"text":text,"direction":txt(&scene["acting"])}));
        }
    }
    if takes.is_empty() {
        return Ok(json!({"state":"none","project":id}));
    }
    let jobs = dir.join("jobs");
    fs::create_dir_all(&jobs)?;
    let data = serde_json::to_vec(&json!({"takes":takes}))?;
    let name = format!("tts-{}", &digest(&data)[..16]);
    let task = jobs.join(format!("{name}.json"));
    let result = task.with_extension("result");
    let folder = root()?.join("素材/讲述").join(id);
    let ready = takes
        .iter()
        .all(|t| queue::usable(&folder.join(format!("{}.wav", txt(&t["id"])))));
    let state =
        json!({"project":id,"job":name,"state":"running","total":takes.len(),"requested":workers});
    // Serialize the short submission window, not the synthesis itself.
    let submit = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(task.with_extension("submit"))?;
    submit.lock()?;
    if task.exists()
        && !result.exists()
        && (job_lock(&task)?.is_none()
            || task
                .metadata()?
                .modified()?
                .elapsed()
                .unwrap_or_default()
                .as_secs()
                < 5)
    {
        return Ok(state);
    }
    if ready {
        return Ok(
            json!({"project":id,"state":"done","total":takes.len(),"ready":takes.len(),"cached":true,"recorded":0,"cachedTakes":takes.len()}),
        );
    }
    if result.exists() {
        fs::remove_file(&result)?;
    }
    // A recording batch may precede the art draft. Keep its own scope
    // explicit, without touching the master draft or changing the cache key.
    let script = json!({"title":b["title"],"project":id,"voice":b["voice"],
        "voiceProfile":b["voiceProfile"],"scenes":lines});
    save(
        &task,
        &serde_json::to_vec(&json!({"takes":takes,"scenes":scenes,"script":script}))?,
    )?;
    save(
        &task.with_extension("progress"),
        &serde_json::to_vec(&state)?,
    )?;
    let mut c = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    if !mode.is_empty() {
        c.env("PBOOK_TTS_DEVICE", mode);
    }
    if let Err(e) = c
        .args(["__voice-worker", id, &name, &workers.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        save(
            &result,
            &serde_json::to_vec(&json!({"state":"failed","reason":e.to_string()}))?,
        )?;
        return Err(e.into());
    }
    Ok(state)
}

pub fn stalled(task: &Path) -> Result<bool> {
    let result = task.with_extension("result");
    if result.exists()
        || task
            .metadata()?
            .modified()?
            .elapsed()
            .unwrap_or_default()
            .as_secs()
            <= 10
    {
        return Ok(false);
    }
    // A progress query must not create a missing lock or wake a worker.
    let file = match fs::OpenOptions::new()
        .read(true)
        .open(task.with_extension("lock"))
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(!result.exists()),
        Err(e) => return Err(e.into()),
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(!result.exists()),
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

// Jobs can contain different subsets or revisions. Match the actual speech
// key so that a new line with the same scene name is not hidden by an old job.
pub fn in_flight(project: &str) -> Result<std::collections::BTreeMap<String, V>> {
    let mut takes = std::collections::BTreeMap::new();
    let dir = path(project)?.join("jobs");
    if !dir.is_dir() {
        return Ok(takes);
    }
    for entry in fs::read_dir(dir)?.flatten() {
        let p = entry.path();
        if p.extension().is_none_or(|s| s != "json")
            || p.with_extension("result").exists()
            || stalled(&p)?
        {
            continue;
        }
        let spec = get(&p)?;
        let state = get(&p.with_extension("progress")).unwrap_or_default();
        for (i, t) in arr(&spec["takes"]).iter().enumerate() {
            let id = txt(&t["id"]);
            let scene = spec["scenes"].get(i).and_then(V::as_str).unwrap_or(id);
            if arr(&state["events"]).iter().any(|e| e["scene"] == scene) {
                continue;
            }
            let active = state["active"]
                .as_object()
                .is_some_and(|m| m.values().any(|s| s["scene"] == scene));
            if active || !takes.contains_key(id) {
                takes.insert(
                    id.to_owned(),
                    json!({"job":p.file_stem().unwrap().to_string_lossy(),
                    "state":if active {"recording"} else {"queued"}}),
                );
            }
        }
    }
    Ok(takes)
}

pub fn take_ready(path: &Path) -> bool {
    queue::usable(path)
}
pub fn status(dir: &Path, job: &str, details: bool) -> Result<V> {
    let folder = dir.join("jobs");
    let task = if job.is_empty() {
        let Ok(iter) = fs::read_dir(folder) else {
            return Ok(V::Null);
        };
        let Some(file) = iter
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|s| s == "json"))
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        else {
            return Ok(V::Null);
        };
        file.path()
    } else {
        folder.join(format!("{}.json", label(job)?))
    };
    let spec = get(&task)?;
    let result = task.with_extension("result");
    let mut info = get(&result)
        .or_else(|_| get(&task.with_extension("progress")))
        .unwrap_or_else(|_| json!({"state":"running"}));
    if info["state"] == "running" && stalled(&task)? {
        info["state"] = json!("interrupted");
        info["phase"] = json!("interrupted");
        info["active"] = json!({});
    }
    let takes = arr(&spec["takes"]);
    let base = root()?
        .join("素材/讲述")
        .join(dir.file_name().context("工程名")?);
    let ready = takes
        .iter()
        .filter(|t| {
            label(txt(&t["id"])).is_ok_and(|k| queue::usable(&base.join(format!("{k}.wav"))))
        })
        .count();
    info["job"] = json!(task.file_stem().unwrap().to_string_lossy());
    info["ready"] = json!(ready);
    info["total"] = json!(takes.len());
    info["percent"] = json!(100 * ready / takes.len().max(1));
    if info["state"] == "done" && ready < takes.len() {
        info["state"] = json!("incomplete");
        info["phase"] = json!("incomplete");
    }
    if info["state"] == "running" {
        info["elapsedSec"] = json!(task
            .metadata()?
            .modified()?
            .elapsed()
            .unwrap_or_default()
            .as_secs());
    }
    if !details {
        info.as_object_mut()
            .context("录音状态无效")?
            .remove("events");
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_voice_wav_and_validation() -> Result<()> {
        let data = wav(&[0., -1.5, 0.25, 0.])?;
        let reader = hound::WavReader::new(std::io::Cursor::new(data))?;
        assert_eq!(
            (
                reader.spec().sample_rate,
                reader.spec().bits_per_sample,
                reader.spec().channels,
                reader.duration()
            ),
            (24000, 16, 1, 4)
        );
        assert!(wav(&[0.; 32]).is_err());
        assert!(wav(&[f32::NAN]).is_err());
        Ok(())
    }
    #[test]
    fn stale_job_can_resume_after_worker_exits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("take.json");
        let lock = job_lock(&p)?.unwrap();
        assert!(job_lock(&p)?.is_none());
        drop(lock);
        assert!(job_lock(&p)?.is_some());
        assert!(engine::Pack::locate(dir.path()).check().is_err());
        Ok(())
    }

    #[test]
    #[ignore = "needs installed Qwen assets and runtime"]
    fn offline_speech() -> Result<()> {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let tokenizer = tokenizer::Tokenizer::load(&base.join("语音/模型/qwen17/Qwen"))?;
        assert_eq!(tokenizer.encode("assistant\n"), vec![77091, 198]);
        assert_eq!(tokenizer.encode("user\n"), vec![872, 198]);
        let mut session = engine::Engine::load(engine::Pack::locate(&base), false, 6)?;
        let samples = session.speak(
            "vivian",
            "小豆豆，早上好！",
            "用标准普通话，温柔地问好。",
            326,
        )?;
        assert!(samples.len() >= 12000 && !wav(&samples)?.is_empty());
        Ok(())
    }
}
