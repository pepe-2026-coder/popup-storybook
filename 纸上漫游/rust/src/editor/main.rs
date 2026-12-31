use pbook_core::*;
use std::{
    io::{Read, Write},
    process::Command,
    time::Instant,
};
mod board;
mod bones;
mod bridge;
mod clip;
mod compose;
mod crew;
mod forecast;
mod studio;
mod html;
mod human;
mod import;
mod listen;
mod movie;
mod review;
mod series;
mod vault;
mod vector;
mod voice;
use archive::{digest, label, save};
fn path(project: &str) -> Result<PathBuf> {
    Ok(root()?.join("工程").join(label(project)?))
}
fn input(s: &str) -> Result<V> {
    if s == "-" {
        let mut v = String::new();
        std::io::stdin().read_to_string(&mut v)?;
        Ok(serde_json::from_str(v.trim_start_matches('\u{feff}'))?)
    } else {
        get(Path::new(s))
    }
}
fn option<'a>(args: &'a [String], k: &str, d: &'a str) -> &'a str {
    args.iter()
        .position(|v| v == k)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
        .unwrap_or(d)
}
fn has(args: &[String], k: &str) -> bool {
    args.iter().any(|v| v == k)
}
fn output(v: &V) {
    println!("{v}")
}
fn projects(filter: &str) -> Result<V> {
    let mut rows = vec![];
    let base = root()?;
    let mut editions: HashMap<String, Vec<String>> = HashMap::new();
    if let Ok(list) = fs::read_dir(base.join("书架")) {
        for e in list.flatten() {
            let p = e.path();
            if !p.extension().is_some_and(|v| v == "pbook") {
                continue;
            }
            if let Ok(data) = archive::read_entry(&p, "manifest.json") {
                if let Ok(m) = serde_json::from_slice::<V>(&data) {
                    editions
                        .entry(
                            m["project"]
                                .as_str()
                                .map(|id| format!("@{id}"))
                                .unwrap_or_else(|| txt(&m["title"]).into()),
                        )
                        .or_default()
                        .push(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
    }
    fs::create_dir_all(base.join("工程"))?;
    for e in fs::read_dir(base.join("工程"))?.flatten() {
        let dir = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !dir.is_dir() {
            continue;
        }
        let draft = get(&dir.join("draft.json")).ok();
        let time = get(&dir.join("timeline.json")).ok();
        let job = latest(&dir)?;
        let production = get(&dir.join(studio::FILE)).ok();
        if draft.is_none() && time.is_none() && job.is_null() && production.is_none() {
            continue;
        }
        let b = draft.as_ref().or(time.as_ref()).or(production.as_ref().map(|p|&p["brief"])).unwrap_or(&V::Null);
        let title = b["title"].as_str().unwrap_or(&name);
        if !name.contains(filter) && !title.contains(filter) {
            continue;
        }
        let mode = if b["master"].is_object()
            || draft.is_some()
                && time
                    .as_ref()
                    .is_some_and(|t| t["trail"]["ground"].is_string())
                && !dir.join("compiled.json").exists()
        {
            "精调"
        } else if draft.is_some() {
            "分镜"
        } else if time.is_some() {
            "时间轴"
        } else if let Some(p) = &production {
            if p["status"]=="proposed" {"待确认"} else {"制片"}
        } else if job["state"] == "done" {
            "已录音"
        } else if job["state"] == "failed" {
            "录音失败"
        } else {
            "录音中"
        };
        let count = arr(&b["scenes"])
            .len()
            .max(arr(&b["shots"]).len())
            .max(job["total"].as_u64().unwrap_or(0) as usize);
        let mut versions = editions
            .get(&format!("@{name}"))
            .cloned()
            .unwrap_or_default();
        if b["master"].is_null() || title == name {
            versions.extend(editions.get(title).cloned().unwrap_or_default());
        }
        versions.sort();
        let mut row = json!({"project":name,"title":title,"type":mode,"scenes":count,"versions":versions.len()});
        if let Some(p)=production {row["studio"]=p["status"].clone();}
        if !filter.is_empty() {
            row["editions"] = json!(versions)
        }
        if !job.is_null() {
            row["audio"] = job
        }
        rows.push(row);
    }
    rows.sort_by_key(|r| txt(&r["project"]).to_owned());
    Ok(json!(rows))
}
fn latest(dir: &Path) -> Result<V> {
    voice::status(dir,"",false)
}
fn freeze(b: &V, project: &str, voice: &str, local: bool) -> V {
    let mut master = b.clone();
    master["shots"] = json!([]);
    if master["trail"].is_object() {
        master["trail"]["legs"] = json!([])
    }
    let rows = arr(&b["shots"])
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut v = json!({"id":format!("s{}",i+1),"wide":s});
            if let Some(l) = arr(&b["trail"]["legs"])
                .iter()
                .find(|a| a["start"] == i + 1)
            {
                v["tall"] = l.clone()
            }
            v
        })
        .collect::<Vec<V>>();
    json!({"id":project,"title":b["title"],"voice":voice,"master":master,"scenes":rows,"localMedia":local})
}
fn thaw(b: &V) -> V {
    let mut v = b["master"].clone();
    v["title"] = b["title"].clone();
    v["shots"] = V::Array(
        arr(&b["scenes"])
            .iter()
            .map(|s| s["wide"].clone())
            .collect(),
    );
    if v["trail"].is_object() {
        v["trail"]["legs"] = V::Array(
            arr(&b["scenes"])
                .iter()
                .filter_map(|s| s.get("tall").cloned())
                .collect(),
        )
    }
    v
}
fn lookup(book: &str) -> Result<PathBuf> {
    let mut f = book.to_string();
    if !f.ends_with(".pbook") {
        f += ".pbook"
    }
    archive::exists(&root()?.join("书架"), label(&f)?)
}
fn restore(book: &str, new: &str) -> Result<V> {
    let dest = path(new)?;
    ensure!(!dest.exists(), "请使用新项目名");
    fs::create_dir_all(dest.parent().unwrap())?;
    let tmp = tempfile::tempdir_in(dest.parent().unwrap())?;
    let project = tmp.path().join("project");
    let source = project.join("source");
    let m = archive::verify(&lookup(book)?, Some(&source))?;
    let t = get(&source.join("timeline.json"))?;
    let b = freeze(&t, new, txt(&m["voice"]), false);
    ensure!(thaw(&b) == t, "时间轴还原不一致");
    let (_, meta) = audio::plan(&t, &source)?;
    ensure!(meta["frames"] == m["frames"], "帧数不符");
    save(&project.join("draft.json"), &serde_json::to_vec(&b)?)?;
    save(&project.join("timeline.json"), &serde_json::to_vec(&t)?)?;
    fs::rename(project, dest)?;
    Ok(
        json!({"project":new,"exact":m["voiceStorage"].is_null(),"shots":arr(&t["shots"]).len(),"legs":arr(&t["trail"]["legs"]).len()}),
    )
}
fn load_project(key: &str) -> Result<V> {
    let dir = path(key)?;
    let p = dir.join("draft.json");
    if !p.exists() {
        let t = get(&dir.join("timeline.json"))
            .context("无项目，请先 build 分镜.json 或 restore 书名 新项目名")?;
        let mut old = freeze(&t, key, "", true);
        old["projectMedia"] = json!(true);
        return Ok(old);
    }
    let b = get(&p)?;
    ensure!(txt(&b["id"]) == key, "工程编号不符");
    if b["master"].is_null()
        && dir.join("timeline.json").exists()
        && !dir.join("compiled.json").exists()
    {
        let spec = get(&dir.join("timeline.json"))?;
        if let Ok(book) = lookup(txt(&b["title"])) {
            let earlier: V = serde_json::from_slice(&archive::read_entry(&book, "story.json")?)?;
            let master: V = serde_json::from_slice(&archive::read_entry(&book, "timeline.json")?)?;
            if earlier == b
                && master == spec
                && (spec["trail"]["ground"].is_string()
                    || spec["sets"].is_object()
                    || arr(&spec["shots"]).len() != arr(&b["scenes"]).len())
            {
                return Ok(freeze(&spec, key, txt(&b["voice"]), true));
            }
        }
    }
    Ok(b)
}
fn media(b: &V) -> Result<PathBuf> {
    let project = path(txt(&b["id"]))?;
    if b["master"].is_object() && !yes(&b["localMedia"]) {
        return Ok(project.join("source"));
    }
    if b["master"].is_object() && yes(&b["projectMedia"]) {
        return Ok(project);
    }
    Ok(root()?.join("素材"))
}
fn view(b: &V, id: &str, field: &str) -> Result<V> {
    if id.is_empty() || id == "book" && field.is_empty() {
        let mut x = json!({"project":b["id"],"title":b["title"],"mode":if b["master"].is_object(){"精调"}else{"分镜"},"scenes":arr(&b["scenes"]).iter().map(|s|&s["id"]).collect::<Vec<_>>()});
        if b["master"].is_object() {
            let t = thaw(b);
            let shots = arr(&t["shots"]);
            x["fx"] = json!(shots.iter().map(|s| arr(&s["fx"]).len()).sum::<usize>());
            x["captions"] = json!(shots.iter().map(|s| arr(&s["lines"]).len()).sum::<usize>());
            x["legs"] = json!(arr(&t["trail"]["legs"]).len())
        }
        return Ok(x);
    }
    let mut row = if id == "book" {
        if b["master"].is_object() {
            &b["master"]
        } else {
            b
        }
    } else {
        arr(&b["scenes"])
            .iter()
            .find(|s| s["id"] == id)
            .context("分镜不存在")?
    };
    if field.is_empty() && row["wide"].is_object() {
        let ids = |v: &V| {
            arr(v)
                .iter()
                .map(|a| a["asset"].clone())
                .collect::<Vec<_>>()
        };
        return Ok(
            json!({"label":row["wide"]["label"],"camera":row["wide"]["camera"],"layers":ids(&row["wide"]["layers"]),"cards":ids(&row["tall"]["cards"]),"fx":arr(&row["wide"]["fx"]).len()}),
        );
    }
    if !field.is_empty() {
        for k in field.split('.') {
            row = if row.is_array() {
                row.get(k.parse::<usize>()?)
            } else {
                row.get(k)
            }
            .context("字段不存在")?
        }
    }
    Ok(row.clone())
}
fn history(dir: &Path, b: &V) -> Result<()> {
    studio::guard(dir.file_name().and_then(|v|v.to_str()).context("工程名无效")?)?;
    let p = dir.join("draft.json");
    let data = serde_json::to_vec(b)?;
    if p.exists() {
        let old = fs::read(&p)?;
        if old == data {
            return Ok(());
        }
        save(
            &dir.join(format!("history/{}.json", &digest(&old)[..16])),
            &old,
        )?;
    }
    save(&p, &data)
}
fn tune(id: &str, changes: V) -> Result<V> {
    studio::guard(id)?;
    let mut b = load_project(id)?;
    let dir = path(id)?;
    let master = b["master"].is_object();
    let original = if master {
        Some(archive::files(&thaw(&b))?)
    } else {
        None
    };
    let edits = changes.as_object().context("改动格式为 {幕号:{字段:值}}")?;
    ensure!(!edits.is_empty(), "空改动");
    for (k, fields) in edits {
        let target = if k == "book" {
            if master {
                &mut b["master"]
            } else {
                &mut b
            }
        } else {
            b["scenes"]
                .as_array_mut()
                .context("无分镜")?
                .iter_mut()
                .find(|x| x["id"] == k.as_str())
                .context("找不到此幕")?
        };
        for (path, value) in fields.as_object().context("分镜字段错误")? {
            let mut row = &mut *target;
            let tokens: Vec<_> = path.split('.').collect();
            ensure!(
                !matches!(
                    tokens[0],
                    "id" | "title"
                        | "scenes"
                        | "assets"
                        | "movies"
                        | "shots"
                        | "master"
                        | "localMedia"
                        | "voiceProfile"
                        | "voice"
                ),
                "受保护字段 {path}"
            );
            for (i, field) in tokens.iter().enumerate() {
                let last = i + 1 == tokens.len();
                let name = *field;
                ensure!(
                    !name.starts_with('_')
                        && !name.is_empty()
                        && (!master || !matches!(name, "file" | "start" | "id" | "legs")),
                    "不可改动 {path}"
                );
                if row.is_array() {
                    row = row.get_mut(name.parse::<usize>()?).context("序号越界")?;
                } else {
                    if row.is_string() && i == 2 && tokens[0] == "actors" {
                        *row = json!({"asset":row.clone()})
                    }
                    ensure!(
                        row.is_object() && (!master && last || row.get(name).is_some()),
                        "字段不存在 {path}"
                    );
                    row = &mut row[name];
                }
                if last {
                    *row = value.clone()
                }
            }
        }
    }
    if !master {
        compose::bind(&mut b)?
    }
    let (t, _) = compose::compile(&b, true)?;
    if let Some(list) = original {
        ensure!(list == archive::files(&t)?, "精调不允许替换音轨或素材路径")
    }
    let base = media(&b)?;
    let _meter=meter::start(id,"tune");
    let r = render::Renderer::new(&t, &base)?;
    for (i, s) in arr(&b["scenes"]).iter().enumerate() {
        if edits.contains_key("book") || edits.contains_key(txt(&s["id"])) {
            let shot = &r.b["shots"][i];
            for mode in [false, true] {
                for pct in [0., 0.5, 0.95] {
                    r.paint(
                        (math(shot, "_first", 0.) + pct * math(shot, "_frames", 1.)) as usize,
                        mode,
                        144,
                        true,
                    )?;
                }
            }
        }
    }

    history(&dir, &b)?;
    Ok(json!({"project":id,"changed":edits.keys().collect::<Vec<_>>(),"pendingBuild":true}))
}
fn wait_job(id: &str, job: &V) -> Result<()> {
    let dir = path(id)?;
    if let Some(k) = job["job"].as_str() {
        let p = dir.join("jobs").join(format!("{}.result", label(k)?));
        let t = Instant::now();
        while !p.exists() {
            ensure!(!voice::stalled(&p.with_extension("json"))?, "录音进程中断，请重提原稿续录");
            ensure!(t.elapsed().as_secs() < 7300, "配音超时，任务可用 status 检查");
            std::thread::sleep(std::time::Duration::from_millis(400))
        }
        let result = get(&p)?;
        ensure!(result["state"] == "done", "配音失败 {}", result["reason"]);
    }
    Ok(())
}
fn story(item: &V, save_draft: bool) -> Result<V> {
    if let Some(id) = item.as_str() {
        return load_project(id);
    }
    if item["scenes"].is_null() {
        return load_project(txt(&item["project"]));
    }
    let mut b = compose::draft(item.clone())?;
    let id = txt(&b["id"]);
    let dir = path(id)?;
    if save_draft {
        if dir.join("draft.json").exists() {
            let old = get(&dir.join("draft.json"))?;
            ensure!(
                old == b,
                "同名项目已有修改，请使用 build {id} 或 tune，更换项目名可另存"
            );
            b = load_project(id)?;
        } else {
            ensure!(!dir.join("timeline.json").exists(), "同名旧项目已存在");
            history(&dir, &b)?;
        }
    }
    Ok(b)
}
fn check(t: &V, base: &Path) -> Result<()> {
    for rel in archive::files(t)? {
        let file = archive::exists(base, &rel)?;
        ensure!(file.metadata()?.len() <= 160 << 20, "资源过大");
    }
    Ok(())
}
fn build(item: &V, voice_workers:usize) -> Result<V> {
    voice::validate(voice_workers,"")?;
    let candidate = story(item, false)?;
    let ticket=studio::begin(&candidate,"publish")?;
    if review::required(&candidate) {
        let (t, _) = compose::compile(&candidate, true)?;
        review::enforce(&candidate, &t, &media(&candidate)?)?;
    }
    let b = story(item, true)?;
    let id = txt(&b["id"]);
    let dir = path(id)?;
    let base = media(&b)?;
    let (_, pending) = compose::compile(&b, true)?;
    if !pending.is_empty() {
        wait_job(id, &voice::record(&b,voice_workers,"")?)?
    }
    listen::enforce(&b, &base)?;
    human::enforce(&b, &base)?;
    let (t, _) = compose::compile(&b, false)?;
    check(&t, &base)?;
    let data = serde_json::to_vec(&t)?;
    let mut key = serde_json::to_vec(&b)?;
    key.extend_from_slice(&data);
    for name in archive::files(&t)? {
        key.extend_from_slice(digest(&fs::read(archive::exists(&base, &name)?)?).as_bytes())
    }
    key.extend_from_slice(env!("CARGO_PKG_VERSION").as_bytes());
    let tag = digest(&key);
    let index = dir.join("版本").join(format!("{tag}.json"));
    if let Ok(record) = get(&index) {
        if let Ok(p) = lookup(txt(&record["book"])) {
            if digest(&fs::read(&p)?) == record["checksum"] {
                save(&dir.join("timeline.json"), &data)?;
                if let Err(e)=vault::usage(&t){eprintln!("素材使用统计未更新 {e}")}
                studio::finish(id,"publish",ticket,txt(&record["book"]))?;
                return Ok(
                    json!({"project":id,"book":record["book"],"seconds":record["seconds"],"cached":true}),
                );
            }
        }
    }
    let _meter=meter::start(id,"build");
    let r = render::Renderer::new(&t, &base)?;
    let tmp = tempfile::tempdir()?;
    let temp = tmp.path();
    fs::create_dir(temp.join("thumbs"))?;
    audio::mix(&r.b, &r.m, &base, false)?;
    if !arr(&t["trail"]["skipFx"]).is_empty() {
        audio::mix(&r.b, &r.m, &base, true)?;
    }
    for mode in archive::views(&t) {
        for (i, shot) in arr(&r.b["shots"]).iter().enumerate() {
            let f = math(shot, "_first", 0.) as usize
                + if i == 0 && shot["title"].is_string() {
                    0
                } else {
                    (math(shot, "_frames", 1.) * 0.62) as usize
                };
            fs::write(
                temp.join(format!("thumbs/{mode}-{i}.jpg")),
                r.frame(f, mode == "tall", 270, false)?,
            )?;
        }
    }
    fs::write(temp.join("cover.jpg"), r.frame(0, false, 540, false)?)?;
    let mut m = r.m.clone();
    for k in ["series", "episode", "habit"] {
        if !t[k].is_null() {
            m[k] = t[k].clone()
        }
    }
    m["project"] = json!(id);
    m["voice"] = json!(match txt(&b["voice"]) {
        "vivian" => "Vivian",
        "uncle_fu" => "傅叔叔",
        v => v,
    });
    // An audio reviewer may have recalled a take while previews were rendering.
    listen::enforce(&b, &base)?;
    human::enforce(&b, &base)?;
    let dest = archive::fresh(&root()?.join("书架"), txt(&t["title"]), ".pbook")?;
    let baseline = if yes(&b["compactVoice"]) {
        let mut pcm = b.clone();
        pcm.as_object_mut().unwrap().remove("compactVoice");
        let sample = temp.join("pcm.pbook");
        archive::pack(temp, &base, &sample, m.clone(), &t, &pcm)?;
        Some(sample.metadata()?.len())
    } else {
        None
    };
    archive::pack(temp, &base, &dest, m.clone(), &t, &b)?;
    save(&dir.join("timeline.json"), &data)?;
    save(
        &dir.join("compiled.json"),
        &serde_json::to_vec(&json!({"source":tag}))?,
    )?;
    let mut record = json!({"project":id,"book":dest.file_name().unwrap().to_string_lossy(),"seconds":m["seconds"],"frames":m["frames"],"shots":arr(&t["shots"]).len()});
    if let Some(size) = baseline {
        record["pcmBookBytes"] = json!(size);
        record["bookBytes"] = json!(dest.metadata()?.len());
    }
    record["checksum"] = json!(digest(&fs::read(&dest)?));
    save(&index, &serde_json::to_vec(&record)?)?;
    record.as_object_mut().unwrap().remove("checksum");
    if let Err(e) = vault::usage(&t) {
        record["warning"] = json!(e.to_string())
    }
    studio::finish(id,"publish",ticket,txt(&record["book"]))?;
    Ok(record)
}
fn argument(s: &str) -> Result<V> {
    if s == "-" || s.ends_with(".json") {
        input(s)
    } else {
        Ok(json!(s))
    }
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).filter(|s| !s.is_empty()).collect();
    let v = |i: usize| args.get(i).map(String::as_str).unwrap_or_default();
    let cmd = if matches!(v(0), "-h" | "--help") {
        "help"
    } else {
        v(0)
    };
    if v(1) == "--help" {
        let spec: V = serde_json::from_str(include_str!("cli.json"))?;
        if let Some(help) = spec.get(cmd) {
            output(help);
            return Ok(());
        }
        bail!("用 help 查询命令")
    }
    let data = match cmd {
        "html" => html::export(v(1))?,
        "board" => return board::serve(if v(1)=="--no-open" { "" } else { v(1) },!has(&args,"--no-open")),
        "vector" if matches!(v(1), "" | "open" | "--no-open") => {
            return vector::serve(!has(&args, "--no-open"))
        }
        "vector" => vector::cli(v(1), v(2), &args)?,
        "motion" => vault::motion(v(1),&if v(1)=="register"{input(v(2))?}else{json!({"id":v(2),"query":v(2),"joint":option(&args,"--joint",""),"limit":option(&args,"--limit","6").parse::<u64>()?})})?,
        "home" => {
            println!("{}", root()?.display());
            return Ok(());
        }
        "list" | "projects" | "项目" => projects(v(1))?,
        "see" => view(&load_project(v(1))?, v(2), v(3))?,
        "restore" => restore(v(1), v(2))?,
        "tune" => tune(v(1), input(v(2))?)?,
        "listen" => listen::call(&argument(v(1))?, &json!({
            "scene":v(2), "decision":option(&args,"--decision",""), "stamp":option(&args,"--stamp",""),
            "reviewer":option(&args,"--reviewer",""), "rhythm":option(&args,"--rhythm",""),
            "quality":option(&args,"--quality","")
        }))?,
        "studio" => match v(1) {
            "show" => studio::show(v(2))?,
            "probe" => meter::probe(),
            other => studio::call(&input(other)?)?,
        },
        "crew" => crew::report(&argument(v(1))?,option(&args,"--scene",""))?,
        "status" => {
            let x = voice::status(&path(v(1))?,option(&args,"--job",""),has(&args,"--details"))?;
            if x.is_null() {
                json!({"state":"none"})
            } else {
                x
            }
        }
        "measure" => {
            let base = root()?.join("素材");
            let name = compose::resolve(&base, v(1))?;
            let p = archive::exists(&base, &name)?;
            let mut gaps = compose::pauses(&p)?;
            let total = gaps.len();
            gaps.sort_by(|a, b| (b.1 - b.0).total_cmp(&(a.1 - a.0)));
            gaps.truncate(option(&args, "--limit", "24").parse::<usize>()?.min(200));
            gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
            json!({"file":name,"seconds":audio::length(&p)?,"gaps":total,"pauses":gaps})
        }
        "check" => {
            let p = if Path::new(v(1)).is_file() {
                PathBuf::from(v(1))
            } else {
                lookup(v(1))?
            };
            let d = Decoder::open(&p)?;
            let m = d.detail();
            json!({"verified":true,"title":m["title"],"seconds":m["seconds"],"frames":m["frames"]})
        }
        "example" => {
            let text = include_str!("../../../导演示例.json");
            if v(1) == "--out" {
                fs::File::create_new(v(2))?.write_all(text.as_bytes())?;
                json!({"file":v(2)})
            } else {
                serde_json::from_str(text)?
            }
        }
        "proof" | "preview" => {
            let b = story(&argument(v(1))?, false)?;
            movie::proof(&b, &args)?
        }
        "build" => {
            let item = argument(v(1))?;
            let mut failed = false;
            let list = if item.is_array() {
                arr(&item)
            } else {
                std::slice::from_ref(&item)
            };
            ensure!(!list.is_empty() && list.len() <= 50, "每批 1 至 50 本");
            for entry in list {
                let task = (|| -> Result<V> {
                    if has(&args, "--revision") {
                        ensure!(entry["scenes"].is_array(), "--revision 需要完整分镜");
                        let b = story(entry, false)?;
                        let (timeline, _) = compose::compile(&b, true)?;
                        let base = media(&b)?;
                        ensure!(review::required(&b), "--revision 需设置 reviewRequired");
                        review::enforce(&b, &timeline, &base)?;
                        let id = txt(&b["id"]);
                        let old = load_project(id)?;
                        ensure!(
                            old["master"].is_null() && b["title"] == old["title"],
                            "修订仅限同名普通分镜"
                        );
                        history(&path(id)?, &b)?;
                    }
                    let mut result = build(entry,option(&args,"--voice-workers","0").parse()?)?;
                    if option(&args, "--mode", "book") != "book" {
                        let rendered = movie::export(txt(&result["book"]), &args)?;
                        result["video"] = rendered;
                    }
                    Ok(result)
                })();
                match task {
                    Ok(value) => output(&value),
                    Err(e) => {
                        failed = true;
                        output(&json!({"error":format!("{e:#}"),"project":entry["project"]}))
                    }
                }
            }
            ensure!(!failed, "有项目制书失败");
            return Ok(());
        }
        "export" => {
            for s in args.iter().skip(1).take_while(|s| !s.starts_with("--")) {
                output(&movie::export(s, &args)?)
            }
            return Ok(());
        }
        "play" => {
            let player = std::env::current_exe()?.with_file_name("pbook-player.exe");
            let status = Command::new(player).args(&args[1..]).status()?;
            ensure!(status.success(), "打开绘本失败");
            return Ok(());
        }
        "" | "help" if v(1).is_empty() => {
            json!({"editor":env!("CARGO_PKG_VERSION"),"commands":"projects [项目] | vector | motion | rig | series | asset | device | voices | cut | pack | unpack | call | mcp-config | see 项目 [幕号 [字段]] | find | index | example | record | status | board | studio | crew | listen | prepare | accept | proof | tune | build | restore | export | html | help 命令","player":"pbook-player.exe [书名或文件]"})
        }
        "help" if v(1) == "projects" => {
            json!("projects [关键字] 查询项目、分镜数、录音和版本，list 是同义命令")
        }
        "mcp" => return bridge::serve(),
        "mcp-config" => {
            json!({"mcpServers":{"pbook":{"command":std::env::current_exe()?,"args":["mcp"]}}})
        }
        "call" => bridge::call(v(1), &input(v(2))?)?,
        "pack" | "cut" => import::timeline(v(1), &args)?,
        "unpack" => {
            let dir = PathBuf::from(option(&args, "--out", ""));
            ensure!(
                !dir.as_os_str().is_empty() && !dir.exists(),
                "请用 --out 新目录"
            );
            let p = if Path::new(v(1)).is_file() {
                PathBuf::from(v(1))
            } else {
                lookup(v(1))?
            };
            let m = archive::verify(&p, Some(&dir))?;
            json!({"title":m["title"],"out":dir})
        }
        "prepare" => review::prepare(&story(&argument(v(1))?, false)?)?,
        "accept" => review::accept(
            &story(&argument(v(1))?, false)?,
            v(2),
            option(&args, "--note", ""),
        )?,
        "series" => series::split(&input(v(1))?, option(&args, "--out", ""))?,
        "find" => vault::find(&args)?,
        "index" if matches!(v(1),""|"status"|"rebuild") => vault::search::status(v(1)=="rebuild")?,
        "asset" if v(1)=="preview" && v(2).starts_with('@') => vault::asset("preview",&json!({"id":v(2)}),&args)?,
        "asset" => vault::asset(v(1), &input(v(2))?, &args)?,
        "rig" => bones::command(&args)?,
        "help" => {
            let spec: V = serde_json::from_str(include_str!("cli.json"))?;
            spec.get(v(1)).cloned().context("用 help 查询命令")?
        }
        "device" => voice::device(v(1))?,
        "voices" => voice::manage(&args)?,
        "record" => {
            let item = argument(v(1))?;
            let result = voice::early(item,option(&args,"--workers","0").parse()?,option(&args,"--device",""))?;
            if has(&args, "--wait") {
                wait_job(txt(&result["project"]), &result)?;
                if let Some(job)=result["job"].as_str(){
                    merge(&result,&voice::status(&path(txt(&result["project"]))?,job,has(&args,"--details"))?)
                }else{result}
            } else {
                result
            }
        }
        "__voice-worker" => voice::worker(v(1), v(2), if v(3).is_empty() { 0 } else { v(3).parse()? })?,
        _ => bail!("未知命令，请用 help"),
    };
    output(&data);
    Ok(())
}
fn main() {
    entry(run)
}
