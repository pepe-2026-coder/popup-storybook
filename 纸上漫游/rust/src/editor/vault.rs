use super::*;
#[path = "search.rs"]
pub mod search;
use rusqlite::{params, Connection, OptionalExtension};
fn db(base: &Path) -> Result<Connection> {
    fs::create_dir_all(base.join("馆藏"))?;
    let mut c = Connection::open(base.join("馆藏/素材.sqlite"))?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS part_names(id TEXT PRIMARY KEY, names TEXT, summary TEXT);",
    )?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS item(id TEXT PRIMARY KEY,title TEXT,kind TEXT,style TEXT,tags TEXT,src TEXT,file TEXT,rect TEXT,content TEXT UNIQUE);CREATE TABLE IF NOT EXISTS usage(id TEXT,title TEXT,PRIMARY KEY(id,title));")?;
    if !c.query_row("SELECT EXISTS(SELECT 1 FROM item)", [], |r| {
        r.get::<_, bool>(0)
    })? {
        let tx = c.transaction()?;
        let meta: V = serde_json::from_str(include_str!("vault.json"))?;
        let mut map = get(&base.join("山谷/素材表.json")).unwrap_or(json!({}));
        for (k, ext) in [
            ("bell", "wav"),
            ("page", "wav"),
            ("valley", "png"),
            ("lamp", "png"),
        ] {
            map[k] = json!({"file":format!("山谷/{k}.{ext}")})
        }
        for (name, src) in map.as_object().context("山谷素材表")? {
            if !base.join(txt(&src["file"])).is_file() {
                continue;
            }
            let m = &meta[name];
            put(
                &tx,
                base,
                &merge(
                    src,
                    &json!({"id":name,"title":m[0],"kind":m[1],"tags":m[2]}),
                ),
            )?;
        }
        tx.commit()?;
    }
    search::init(&mut c)?;
    Ok(c)
}
fn put(c: &Connection, base: &Path, a: &V) -> Result<String> {
    let key = label(txt(&a["id"]).trim_start_matches('@'))?;
    let src = txt(&a["file"]);
    let p = archive::exists(base, src)?;
    ensure!(p.metadata()?.len() <= 160 << 20, "文件过大");
    let ext = p
        .extension()
        .context("无文件类型")?
        .to_string_lossy()
        .to_ascii_lowercase();
    let audio = ext == "wav";
    ensure!(
        audio
            || matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "pvec" | "pmotion"
            ),
        "不支持该类型"
    );
    let raw = fs::read(&p)?;
    let hash = digest(&raw);
    let rect = a["rect"].to_string();
    let content = format!("{hash}{rect}");
    if let Some(id) = c
        .query_row("SELECT id FROM item WHERE content=?1", [&content], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
    {
        return Ok(id);
    }
    if audio {
        ensure!(a["rect"].is_null(), "录音不能裁图");
        audio::length(&p)?;
    } else if ext == "pmotion" {
        ensure!(
            a["rect"].is_null() && raw.len() <= 1 << 20,
            "动作文件无效或超过 1 MB"
        );
        rig::motion_tracks(&serde_json::from_slice(&raw)?)?;
    } else if ext == "pvec" {
        ensure!(a["rect"].is_null(), "矢量素材请按图层登记，不能裁图");
        pbook_core::vector::Drawing::from_bytes(&raw)?.visible()?;
    } else {
        if !a["rect"].is_null() {
            ensure!(
                arr(&a["rect"]).len() == 4 && arr(&a["rect"]).iter().all(V::is_u64),
                "裁切需要四个非负整数"
            )
        }
        render::picture(base, a, false)?;
    }
    let mut id = key.to_owned();
    if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM item WHERE id=?1)",
        [key],
        |r| r.get::<_, bool>(0),
    )? {
        id = format!(
            "{}-{}",
            key.chars().take(60).collect::<String>(),
            &digest(content.as_bytes())[..10]
        )
    }
    let dst = format!("馆藏/objects/{hash}.{ext}");
    if !base.join(&dst).exists() {
        save(&base.join(&dst), &raw)?
    }
    let kind = a["kind"].as_str().unwrap_or(if audio {
        "音效"
    } else if ext == "pmotion" {
        "骨骼动作"
    } else {
        "道具"
    });
    ensure!(
        (ext == "pmotion") == (kind == "骨骼动作"),
        "骨骼动作请使用 pmotion 文件"
    );
    ensure!(
        audio == matches!(kind, "音效" | "音乐"),
        "音频类别应为音效或音乐"
    );
    c.execute(
        "INSERT INTO item VALUES(?,?,?,?,?,?,?,?,?)",
        params![
            id,
            a["title"].as_str().unwrap_or(key),
            kind,
            a["style"].as_str().unwrap_or(if ext == "pvec" {
                "矢量插画"
            } else {
                "山谷纸雕"
            }),
            txt(&a["tags"]),
            src,
            dst,
            rect,
            content
        ],
    )?;
    if matches!(ext.as_str(), "pvec" | "pmotion") {
        let doc: V = serde_json::from_slice(&raw)?;
        let names: Vec<&str> = if ext == "pvec" {
            arr(&doc["layers"])
                .iter()
                .map(|l| txt(&l["name"]))
                .collect()
        } else {
            rig::motion_tracks(&doc)?
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect()
        };
        let head = names.iter().take(5).copied().collect::<Vec<_>>().join("、");
        let mut summary = head.chars().take(48).collect::<String>();
        if names.len() > 5 || head.chars().count() > 48 {
            summary.push('…')
        }
        c.execute(
            "INSERT OR REPLACE INTO part_names VALUES(?1,?2,?3)",
            params![id, names.join(" "), summary],
        )?;
    }
    Ok(id)
}
pub fn find(args: &[String]) -> Result<V> {
    search::query(&db(&root()?.join("素材"))?, args)
}
pub fn usage(t: &V) -> Result<()> {
    let mut c = db(&root()?.join("素材"))?;
    let tx = c.transaction()?;
    let clips = arr(&t["shots"])
        .iter()
        .flat_map(|s| arr(&s["layers"]))
        .filter_map(|l| l["skeleton"]["motionAsset"].as_str());
    if let Some(skies) = t["skies"].as_object() {
        for sky in skies.values() {
            let rel = sky.as_str().unwrap_or(txt(&sky["file"]));
            if rel.ends_with(".pvec") {
                tx.execute(
                    "INSERT OR IGNORE INTO usage SELECT id,?1 FROM item WHERE file=?2",
                    params![txt(&t["title"]), rel],
                )?;
            }
        }
    }
    for key in t["assets"]
        .as_object()
        .context("素材")?
        .keys()
        .map(String::as_str)
        .chain(clips)
    {
        tx.execute(
            "INSERT OR IGNORE INTO usage SELECT id,?1 FROM item WHERE id=?2",
            params![txt(&t["title"]), key.trim_start_matches('@')],
        )?;
    }
    tx.commit()?;
    Ok(())
}
pub fn read_motion(id: &str) -> Result<V> {
    let base = root()?.join("素材");
    let item = compose::item(&base, id)?;
    let file = txt(&item["file"]);
    ensure!(file.ends_with(".pmotion"), "{id} 不是骨骼动作");
    let v = get(&archive::exists(&base, file)?)?;
    rig::motion_tracks(&v)?;
    Ok(v)
}
pub fn motion(op: &str, a: &V) -> Result<V> {
    match op {
        "list" => find(&[
            "find".into(),
            txt(&a["query"]).into(),
            "--type".into(),
            "motion".into(),
            "--limit".into(),
            a["limit"].as_u64().unwrap_or(6).to_string(),
        ]),
        "read" => {
            let v = read_motion(txt(&a["id"]))?;
            if let Some(j) = a["joint"].as_str().filter(|s| !s.is_empty()) {
                return v["tracks"].get(j).cloned().context("没有此动作关节");
            }
            Ok(v)
        }
        "example" => Ok(
            json!({"version":1,"id":"弯一弯","tracks":{"上臂":[[0,0],[0.5,24],[1,0]],"前臂":[[0,0],[0.5,-78],[1,0]]}}),
        ),
        "register" => {
            let id = label(txt(&a["id"]).trim_start_matches('@'))?;
            let clip = json!({"version":a["version"],"tracks":a["tracks"]});
            rig::motion_tracks(&clip)?;
            let bytes = serde_json::to_vec(&clip)?;
            ensure!(bytes.len() <= 1 << 20, "动作文件超过 1 MB");
            let file = format!("馆藏/objects/{}.pmotion", digest(&bytes));
            let dest = root()?.join("素材").join(&file);
            if !dest.exists() {
                save(&dest, &bytes)?
            }
            asset(
                "register",
                &json!({"id":id,"file":file,"kind":"骨骼动作","style":"通用","tags":a["tags"]}),
                &[],
            )
        }
        _ => bail!("请查 help motion"),
    }
}
pub fn asset(op: &str, a: &V, args: &[String]) -> Result<V> {
    let base = root()?.join("素材");
    let mut c = db(&base)?;
    let tx = c.transaction()?;
    let mut ids = vec![];
    let id = txt(&a["id"]).trim_start_matches('@');
    match op {
        "register" => {
            for item in many(a) {
                ids.push(put(&tx, &base, item)?);
            }
        }
        "sheet" => {
            let grid = &a["grid"];
            let (cols, rows) = (grid[0].as_i64().unwrap_or(0), grid[1].as_i64().unwrap_or(0));
            ensure!(
                (1..=32).contains(&cols)
                    && (1..=32).contains(&rows)
                    && arr(&a["ids"]).len() == (cols * rows) as usize,
                "网格尺寸和 ids 数量不符"
            );
            let im = render::picture(&base, a, false)?;
            let (w, h) = (im.width() as i64, im.height() as i64);
            for (i, name) in arr(&a["ids"]).iter().enumerate() {
                if name.is_null() {
                    continue;
                }
                let (x, y) = (i as i64 % cols, i as i64 / cols);
                let obj = merge(
                    a,
                    &json!({"id":name,"rect":[x*w/cols,y*h/rows,(x+1)*w/cols,(y+1)*h/rows]}),
                );
                ids.push(put(&tx, &base, &obj)?);
            }
        }
        "tag" => {
            ensure!(tx.execute("UPDATE item SET title=coalesce(?1,title),kind=coalesce(?2,kind),style=coalesce(?3,style),tags=coalesce(?4,tags) WHERE id=?5",params![a["title"].as_str(),a["kind"].as_str(),a["style"].as_str(),a["tags"].as_str(),id])?==1,"未知素材");
            ids.push(id.to_string())
        }
        "preview" => {
            let v = compose::item(&base, id)?;
            if has(args, "--out") {
                let im = render::picture(&base, &v, false)?;
                #[allow(deprecated)]
                let bytes = im
                    .encode_to_data(skia_safe::EncodedImageFormat::PNG)
                    .context("编码失败")?;
                fs::File::create_new(option(args, "--out", ""))?.write_all(bytes.as_bytes())?;
            }
            return Ok(v);
        }
        "harvest" => {
            let dir = tempfile::tempdir()?;
            archive::verify(&lookup(txt(&a["book"]))?, Some(dir.path()))?;
            let t = get(&dir.path().join("timeline.json"))?;
            for (key, o) in t["assets"].as_object().context("图层")? {
                let src = if o.is_string() {
                    json!({"file":o})
                } else {
                    o.clone()
                };
                let rel = txt(&src["file"]);
                let raw = fs::read(archive::exists(dir.path(), rel)?)?;
                let dst = format!(
                    "馆藏/objects/{}.{}",
                    digest(&raw),
                    rel.rsplit('.').next().unwrap()
                );
                if !base.join(&dst).exists() {
                    save(&base.join(&dst), &raw)?
                }
                ids.push(put(
                    &tx,
                    &base,
                    &merge(&src, &json!({"id":key,"file":dst,"style":a["style"]})),
                )?);
            }
        }
        _ => bail!("请查 help asset"),
    }
    ensure!(!ids.is_empty(), "未登记任何素材");
    search::flush(&tx)?;
    tx.commit()?;
    Ok(json!({"ids":ids.iter().map(|k|format!("@{k}")).collect::<Vec<_>>()}))
}
