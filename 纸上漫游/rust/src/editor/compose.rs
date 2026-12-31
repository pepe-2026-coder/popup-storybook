use super::*;
use std::collections::HashSet;
pub fn item(base: &Path, id: &str) -> Result<V> {
    let db = rusqlite::Connection::open_with_flags(
        base.join("馆藏/素材.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let (file, r): (String, String) = db
        .query_row(
            "SELECT file,rect FROM item WHERE id=?1",
            [id.trim_start_matches('@')],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .with_context(|| format!("素材 {id} 未登记"))?;
    let mut a = json!({"file":file});
    if r != "null" {
        a["rect"] = serde_json::from_str(&r)?
    }
    Ok(a)
}
pub fn resolve(base: &Path, key: &str) -> Result<String> {
    if !key.starts_with('@') {
        return Ok(key.into());
    }
    if let Ok(v) = item(base, key) {
        return Ok(txt(&v["file"]).into());
    }
    Ok(match key {
        "@valley" => "山谷/valley.png",
        "@bell" => "山谷/bell.wav",
        "@page" => "山谷/page.wav",
        _ => bail!("找不到 {key}，先 find 关键词"),
    }
    .into())
}
fn asset(catalog: &V, base: &Path, key: &str) -> Result<V> {
    if let Some(a) = catalog.get(key) {
        return Ok(a.clone());
    }
    if let Ok(a) = item(base, key) {
        return Ok(a);
    }
    catalog
        .get(key.trim_start_matches('@'))
        .cloned()
        .with_context(|| format!("未知素材 {key}"))
}
pub fn draft(mut v: V) -> Result<V> {
    ensure!(
        v.is_object() && v["title"].is_string() && !txt(&v["title"]).is_empty(),
        "需要 title"
    );
    let id = txt(&v["project"]);
    let id = if id.is_empty() { txt(&v["title"]) } else { id };
    let id = label(id)?.to_string();
    v["id"] = json!(id);
    v.as_object_mut().unwrap().remove("project");
    let base = root()?.join("素材");
    let mut catalog = get(&base.join("山谷/素材表.json")).unwrap_or(json!({}));
    if base.join("山谷/lamp.png").exists() {
        catalog["lamp"] = json!({"file":"山谷/lamp.png"})
    }
    for a in arr(&v["assets"]) {
        let k = label(txt(&a["id"]))?;
        catalog[k] = a.clone();
    }
    if v["assets"].is_object() {
        catalog = merge(&catalog, &v["assets"])
    }
    v["assets"] = catalog;
    if v["sky"].is_null() {
        v["sky"] = json!("山谷/valley.png")
    }
    if !v["narration"].is_string()
        && arr(&v["scenes"])
            .iter()
            .any(|s| !yes(&s["silent"]) && !s["audio"].is_string())
    {
        let profile = if v["voiceProfile"].is_object() {
            v["voiceProfile"].clone()
        } else {
            voice::profile(txt(&v["voice"]))?
        };
        v["voice"] = profile["id"].clone();
        v["voiceProfile"] = profile;
    }
    let mut ids = HashSet::new();
    let scenes = v["scenes"].as_array_mut().context("需要 scenes 数组")?;
    ensure!((1..=180).contains(&scenes.len()), "分镜数需为1至180");
    for (n, s) in scenes.iter_mut().enumerate() {
        ensure!(s.is_object(), "分镜必须是对象");
        if s["id"].is_null() {
            s["id"] = json!(format!("s{}", n + 1))
        }
        let id = label(txt(&s["id"]))?;
        ensure!(ids.insert(id.to_owned()), "分镜编号重复");
    }
    bind(&mut v)?;
    Ok(v)
}
pub fn bind(b: &mut V) -> Result<()> {
    let base = root()?.join("素材");
    for k in ["sky", "music", "ground", "paper", "narration"] {
        if let Some(v) = b[k].as_str() {
            b[k] = json!(resolve(&base, v)?)
        }
    }
    let mut keys = vec![];
    if let Some(rigs) = b["rigs"].as_object() {
        for (name, rig) in rigs {
            keys.extend(bones::keys(
                &rig::bind(rig).with_context(|| format!("角色 {name}"))?,
            ))
        }
    }
    for f in arr(&b["frame"]) {
        keys.push(txt(f).to_owned())
    }
    // The serialized draft participates in the review stamp. Load referenced
    // clips in stable order even when the commands run in different processes.
    let mut motions = std::collections::BTreeSet::new();
    for s in b["scenes"].as_array_mut().context("分镜")? {
        for k in ["sky", "audio", "fx", "paper"] {
            if let Some(v) = s[k].as_str() {
                s[k] = json!(resolve(&base, v)?)
            }
        }
        if let Some(fx) = s["fx"].as_array_mut() {
            for v in fx {
                ensure!((2..=3).contains(&arr(v).len()), "fx 参数错误");
                v[0] = json!(resolve(&base, txt(&v[0]))?)
            }
        }
        for k in arr(&s["frame"]) {
            keys.push(txt(k).to_owned())
        }
        for a in arr(&s["actors"]) {
            if a["rig"].is_string() {
                if let Some(id) = a["motion"].as_str().filter(|n| n.starts_with('@')) {
                    motions.insert(id.to_owned());
                }
                if let Some(prop) = a["hold"].as_str() {
                    keys.push(prop.into())
                }
                if let Some(parts) = a["parts"].as_object() {
                    for part in parts.values() {
                        if part.is_string() {
                            keys.push(txt(part).into())
                        }
                        for k in ["asset", "open", "closed"] {
                            if let Some(key) = part[k].as_str() {
                                keys.push(key.into())
                            }
                        }
                    }
                }
                continue;
            }
            keys.push(a.as_str().unwrap_or(txt(&a["asset"])).to_owned());
            for v in arr(&a["swap"]) {
                keys.push(txt(&v[1]).to_owned())
            }
        }
    }
    for id in motions {
        if b["motions"].get(&id).is_none() {
            let clip = vault::read_motion(&id)?;
            b["motions"][&id] = rig::motion_tracks(&clip)?.clone();
        }
    }
    for key in keys {
        if b["assets"][&key].is_null() {
            let data = asset(&b["assets"], &base, &key)?;
            b["assets"][&key] = data
        }
    }
    Ok(())
}
pub fn speech(b: &V, s: &V) -> Result<String> {
    if let Some(file) = s["audio"].as_str() {
        return Ok(file.into());
    }
    let lines = lines(s);
    let mut identity = json!([s["id"], lines.join(""), txt(&s["acting"])]);
    let prof = &b["voiceProfile"];
    if prof.is_object()
        && (prof["voice"] != "vivian"
            || prof["style"]
                != "用标准普通话，像妈妈在床边轻声给孩子讲故事，语气温柔亲切，语速稍慢，自然连贯。")
    {
        identity
            .as_array_mut()
            .unwrap()
            .push(json!([prof["voice"], prof["style"]]))
    }
    let key = digest(&serde_json::to_vec(&identity)?);
    Ok(format!("讲述/{}/{}.wav", txt(&b["id"]), &key[..16]))
}
pub fn lines(s: &V) -> Vec<&str> {
    if let Some(line) = s["text"].as_str() {
        vec![line]
    } else {
        arr(&s["text"]).iter().map(txt).collect()
    }
}
fn follow(travel: &V, dist: f64, fraction: f64, focal: f64) -> V {
    let track = arr(travel)
        .iter()
        .map(|p| (num(&p[0], 0.), num(&p[1], 0.)))
        .collect::<Vec<_>>();
    V::Array(
        (0..=16)
            .map(|i| {
                let t = i as f64 / 16.;
                let pos = render::forward(&track, t);
                let pan = (render::road(pos + 5.) - render::road(pos)) / 5.;
                let x = render::road(pos) - render::road(dist)
                    + (dist - pos) * (pan + fraction * 9. / 16. / focal);
                json!([t, (x * 100000.).round() / 100000.])
            })
            .collect(),
    )
}
pub fn compile(b: &V, preview: bool) -> Result<(V, Vec<String>)> {
    if b["master"].is_object() {
        return Ok((thaw(b), vec![]));
    }
    let base = media(b)?;
    let scenes = arr(&b["scenes"]);
    let decor = b["decor"] != false;
    let mut out = json!({"renderer":env!("CARGO_PKG_VERSION"),"title":b["title"],"fps":24,"assets":{},"skies":{},"shots":[],"trail":{"legs":[],"flora":{},"skipFx":["山谷/page.wav"]}});
    let mut pending = vec![];
    let mut voices = vec![];
    let mut names = HashSet::new();
    let mut cursor = 0.;
    let mut shots: Vec<V> = vec![];
    let mut legs = vec![];
    for k in ["series", "episode", "habit"] {
        if !b[k].is_null() {
            out[k] = b[k].clone()
        }
    }
    if decor {
        out["trail"]["flora"] =
            json!({"field":["oak","pine"],"forest":["pine"],"flowers":["bloom"]});
    }
    let whole = if let Some(f) = b["narration"].as_str() {
        voices.push(json!({"file":f,"db":-0.5}));
        Some(audio::length(&archive::exists(&base, f)?)?)
    } else {
        None
    };
    if b["music"].is_string() {
        out["music"] = merge(
            &json!({"file":b["music"],"db":-23,"duck":6,"out":1.1}),
            &b["mix"],
        )
    }
    if b["fadeOut"].is_number() {
        out["fadeOut"] = b["fadeOut"].clone()
    }
    if b["ground"].is_string() {
        out["skies"][".ground"] = b["ground"].clone();
        out["trail"]["ground"] = json!(".ground")
    }
    for (i, s) in scenes.iter().enumerate() {
        let id = label(txt(&s["id"]))?;
        let label = s["label"].as_str().unwrap_or(id);
        let words = lines(s);
        ensure!(
            !words.is_empty() && words.iter().all(|x| !x.is_empty()),
            "分镜 {id} 缺少文字"
        );
        let count = words.iter().map(|s| s.chars().count()).sum::<usize>();
        ensure!(count <= 300, "分镜文字过长");
        let mut silent = yes(&s["silent"]);
        let turn = i > 0 && yes(&s["turn"]);
        let lead = if whole.is_some() {
            0.1
        } else if turn || i == 0 {
            0.64
        } else {
            0.24
        };
        let tail = math(s, "tail", if whole.is_some() { 0.18 } else { 0.55 });
        let file = speech(b, s)?;
        let mut voice = 0.;
        if whole.is_some() {
            ensure!(
                !silent && s["audio"].is_null() && s["seconds"].is_number(),
                "整轨需每幕给 seconds 且无单幕音频"
            )
        } else if !silent {
            if !base.join(&file).exists() && preview && !s["audio"].is_string() {
                silent = true;
                pending.push(id.into())
            } else {
                voice = audio::length(&archive::exists(&base, &file)?)?;
                voices.push(json!({"file":file,"at":cursor+lead,"db":-0.5}));
            }
        }
        let default = if voice > 0. {
            voice
        } else {
            (count as f64 * 0.28).max(1.6)
        };
        let sec = (math(s, "seconds", lead + default + tail) * 24. - 1e-8).ceil() / 24.;
        ensure!(
            (0.5..=180.).contains(&sec) && voice + lead <= sec,
            "分镜 {id} 时长不足"
        );
        let available = if voice > 0. {
            voice
        } else {
            (sec - lead - tail).min(whole.unwrap_or(10000.) - cursor - lead)
        };
        let mut pos = 0.;
        let mut cues = vec![];
        let mut end = 0.;
        let ranges = arr(&s["timing"]);
        ensure!(
            ranges.is_empty() || ranges.len() == words.len(),
            "{id} 字幕和 timing 数量不符"
        );
        let snap = voice > 0.
            && words.len() > 1
            && ranges.is_empty()
            && s["align"].as_bool().unwrap_or(yes(&b["align"]));
        let gaps = if snap {
            pauses(&base.join(&file))?
        } else {
            vec![]
        };
        for (j, line) in words.iter().enumerate() {
            let start = pos;
            pos += line.chars().count() as f64 * available / count as f64;
            let (mut a, mut z) = (lead + start, lead + pos);
            if let Some(q) = ranges.get(j) {
                a = num(&q[0], -1.);
                z = num(&q[1], -1.)
            } else if snap {
                if j > 0 {
                    a = end
                }
                if j + 1 < words.len() {
                    let window = 0.85f64.min(
                        0.45 * available
                            * line.chars().count().min(words[j + 1].chars().count()) as f64
                            / count as f64,
                    );
                    if let Some(t) = gaps
                        .iter()
                        .map(|v| lead + (v.0 + v.1) / 2.)
                        .min_by(|x, y| (x - z).abs().total_cmp(&(y - z).abs()))
                    {
                        if (t - z).abs() <= window {
                            z = t
                        }
                    }
                }
            }
            ensure!(
                a >= end - 1e-6
                    && a < z
                    && z <= sec + 1e-6
                    && whole.map_or(true, |d| z + cursor <= d + 0.05)
                    && (voice == 0. || a >= lead - 0.05 && z <= lead + voice + 0.05),
                "{id} 第 {} 句 timing 超出录音、重叠或越界",
                j + 1
            );
            end = z;
            let mut cue =
                json!({"id":format!("{id}_{}",j+1),"speaker":"讲述者","text":line,"at":a,"end":z});
            if silent {
                cue["captionOnly"] = json!(true)
            }
            cues.push(cue);
        }
        let template = s["template"]
            .as_str()
            .or(b["template"].as_str())
            .unwrap_or("");
        let (near, far, left, right, d, stop, height) = match template {
            "出发" => (7.3, 5.9, -5., 3., 3.2, 1., 2.25),
            "双人" => (6.6, 5.6, 4., -3., 2.1, 1., 1.95),
            "特写" => (5.1, 4.5, -2., 2., 1.5, 0.87, 2.30),
            "追逐" => (7.6, 6.2, -7., 5., 4.2, 1., 1.92),
            "发现" => (6.3, 4.9, 3., -1., 2.45, 0.73, 2.14),
            "晚安" => (5.6, 6.65, -2., 0., 1.45, 0.82, 2.05),
            "" => {
                let (a, z, d) = match txt(&s["move"]) {
                    "" | "靠近" => (6.7, 4.6, 9.5),
                    "全景" => (8., 6.2, 12.),
                    "对话" => (5.1, 4.25, 6.2),
                    "穿行" => (6.5, 5.2, 13.),
                    "停驻" => (5.6, 5.6, 2.3),
                    _ => bail!("未知运镜"),
                };
                (
                    a,
                    z,
                    -5.,
                    4.,
                    d,
                    if i + 1 == scenes.len() { 0.92 } else { 1. },
                    2.16,
                )
            }
            _ => bail!("未知模板 {template}"),
        };
        let classic = template.is_empty();
        let mut cam = if classic {
            json!({"span":[[0,near],[1,far]],"x":[[0,-0.25],[1,0.08]],"angle":[[0,-5],[1,4]],"pitch":[[0,18],[1,12]],"y":1.36})
        } else {
            json!({"span":[[0,near],[stop,far]],"x":[[0,-0.09],[1,0]],"angle":[[0,left],[1,right]],"pitch":[[0,16],[1,12]],"y":1.5})
        };
        if classic && s["move"] == "停驻" {
            cam = json!({"span":near,"angle":1,"pitch":14})
        }
        if !classic && stop < 1. {
            cam["span"].as_array_mut().unwrap().push(json!([1, far]))
        }
        let mut travel = if classic {
            json!([[0, 0], [0.59, d * 0.79], [stop, d]])
        } else {
            json!([[0, 0], [0.55, d * 0.76], [stop, d]])
        };
        if stop < 1. {
            travel.as_array_mut().unwrap().push(json!([1, d]))
        }
        let place = s["place"].as_str().unwrap_or("山坡");
        let mut shot = json!({"label":label,"note":txt(&s["note"]),"sky":id,"duration":sec,"tail":0,"lines":cues,"camera":merge(&cam,&s["camera"]),"fx":[]});
        let mut leg = json!({"start":i+1,"sky":id,"note":s["note"].as_str().unwrap_or(label),"seed":310+i,"travel":travel,"biome":if place=="树林"{"forest"}else{"field"},"eye":[[0,1.2],[1,1.55]]});
        if !classic {
            leg = merge(
                &leg,
                &json!({"horizon":0.433,"focal":0.9,"eye":[[0,1.45],[1,1.57]]}),
            )
        }
        out["skies"][id] = s.get("sky").unwrap_or(&b["sky"]).clone();
        if let Some(p) = s["paper"].as_str().or(b["paper"].as_str()) {
            let k = format!(".paper{i}");
            out["skies"][&k] = json!(p);
            shot["paper"] = json!(k)
        }
        if let Some(msg) = s["lesson"].as_str() {
            ensure!(
                (1..=14).contains(&msg.chars().count()),
                "道理标题保持 1 至 14 字"
            );
            shot["lesson"] = json!(msg)
        }
        if i == 0 {
            shot["title"] = b["title"].clone();
            shot["titleSeconds"] = json!((sec - 0.18).min(3.7));
            shot["pop"] = json!(0.66)
        }
        if turn {
            shot["turn"] = json!(0.78);
            shots[i - 1]["fx"]
                .as_array_mut()
                .unwrap()
                .push(json!({"file":"山谷/page.wav","at":0.94,"db":-33}))
        }
        if !s["dissolve"].is_null() {
            let seconds = num(&s["dissolve"], -1.);
            ensure!(
                i > 0 && !turn && yes(&b["wideOnly"]) && (0.4..=2.).contains(&seconds),
                "{id} 叠化只用于横版第二幕起，填 0.4 到 2 秒，不与翻页同用"
            );
            shot["dissolve"] = json!(seconds);
        }
        let tint = match txt(&s["light"]) {
            "黄昏" => json!(["6e365d", 0.16]),
            "夜晚" => json!(["102057", 0.39]),
            "暖光" => json!(["ffb238", 0.12]),
            "" if template == "晚安" => json!(["182955", [[0, 0.03], [1, 0.28]]]),
            _ => V::Null,
        };
        if !tint.is_null() {
            shot["tint"] = tint.clone();
            leg["tint"] = tint;
        }
        let mut effects = vec![];
        if let Some(file) = s["fx"].as_str() {
            effects.push(json!({"file":file,"at":0.16,"db":-34}))
        }
        for effect in arr(&s["fx"]) {
            let p = num(&effect[1], -1.);
            let db = num(&effect[2], -34.);
            ensure!(
                (0.0..1.).contains(&p) && (-90.0..=0.).contains(&db),
                "音效进度或音量越界"
            );
            effects.push(json!({"file":effect[0],"at":p,"db":db}));
        }
        shot["fx"] = V::Array(effects);
        let mut layers = vec![];
        let mut cards = vec![];
        if decor && place != "自设" {
            for (key, x, z, h) in [
                ("pine", -4., -2., 3.16),
                (
                    if place == "树林" { "pine" } else { "oak" },
                    -3.2,
                    -1.,
                    3.55,
                ),
                (
                    if place == "树林" { "pine" } else { "village" },
                    3.1,
                    -1.75,
                    if place == "山坡" { 2.45 } else { 3.24 },
                ),
                ("bloom", -3.5, 1.96, 1.12),
                ("bloom", 3.58, 1.84, 1.1),
            ] {
                layers.push(json!({"asset":key,"x":x,"z":z,"h":h,"flip":x>0.&&key=="bloom"}))
            }
            if place != "树林" {
                cards.push(json!({"asset":"village","at":d+11.,"x":1.65,"h":if place=="村口"{4.}else{2.9}}))
            }
        }
        let cast = arr(&s["actors"]);
        // Explicitly placed props and scenery can share a shot with a full cast.
        ensure!(cast.len()<=32 && cast.iter().filter(|a|a["rig"].is_string()).count()<=6,
            "单幕至多 32 个图层主体，其中骨骼角色最多六名");
        ensure!(cast.len()<=6 || cast.iter().all(|a|a["x"].is_number()&&a["height"].is_number()),
            "超过六项请给每个图层明确指定 x 和 height");
        for (n, a) in cast.iter().enumerate() {
            let key = a.as_str().unwrap_or(txt(&a["asset"]));
            let bare = key.trim_start_matches('@');
            let slot = n as f64 - (cast.len() - 1) as f64 / 2.;
            let x = math(a, "x", slot * if classic { 2.33 } else { 2.46 });
            let h = math(
                a,
                "height",
                if classic {
                    match bare {
                        "lamb" => 0.9,
                        "sheep" => 1.04,
                        "wolf" => 1.01,
                        "crowd" => 1.73,
                        "hug" => 1.92,
                        "kind" | "stern" => 1.76,
                        "lamp" => 0.72,
                        _ => height,
                    }
                } else if cast.len() > 2 {
                    1.55
                } else {
                    height
                },
            );
            let start = math(a, "at", 0.05);
            let until = math(a, "until", 1.);
            ensure!(
                (0.08..=8.).contains(&h) && start >= 0. && start < until && until <= 1.,
                "角色高度或时间有误"
            );
            let mut data = json!({"foldY":true,"asset":key,"flip":a["flip"].as_bool().unwrap_or(x>0.&&matches!(bare,"lamb"|"sheep")),"h":h});
            if a["at"].is_number() {
                data["from"] = json!(start)
            }
            if until < 1. {
                data["to"] = json!(until)
            }
            for field in [
                "role", "stack", "pocket", "attach", "pivot", "pin", "anchor", "anchors", "rigOwner",
            ] {
                if let Some(value) = a.get(field) {
                    data[field] = value.clone()
                }
            }
            if data["anchors"].is_null() && b["props"][key]["anchors"].is_object() {
                data["anchors"] = b["props"][key]["anchors"].clone();
            }
            if let Some(owner) = a.get("rigOwner") {
                ensure!(a["rig"].is_null() && !txt(owner).is_empty() &&
                    cast.iter().any(|v|v["rig"].is_string() && v["role"] == *owner),
                    "{id} 的 rigOwner 需要引用同幕纸偶的 role");
            }
            if let Some(role) = a["role"].as_str() {
                ensure!(
                    cast.iter().filter(|a| a["role"] == role).count() == 1,
                    "同幕 role 重名 {role}"
                )
            }
            let action =
                a["action"]
                    .as_str()
                    .unwrap_or(if a["rig"].is_string() { "静止" } else { "" });
            match action {
                "" | "呼吸" => data["lean"] = json!([[0, -1.5], [0.48, 2], [1, -1]]),
                "跑入" | "跳跃" => {
                    data["hop"] = json!([start, 0.99, if action == "跑入" { 5 } else { 3 }, 0.16])
                }
                "出现" => data["opacity"] = json!([[start, 0], [(start + 0.2).min(1.), 1]]),
                "点头" => {
                    data["lean"] =
                        json!([[0, 0], [0.27, 5], [0.46, -1], [0.65, 3], [0.87, 0], [1, 0]])
                }
                "摇头" | "招手" => {
                    data["lean"] =
                        json!([[0, 0], [0.22, -5], [0.4, 5], [0.58, -4], [0.76, 3], [1, 0]])
                }
                "刷刷" => {
                    data["lean"] = V::Array(
                        (0..=16)
                            .map(|i| json!([i as f64 / 16., if i % 2 == 0 { 2.1 } else { -2.1 }]))
                            .collect(),
                    )
                }
                "漂浮" => {
                    data["y"] = json!([[0, 0.04], [0.32, 0.17], [0.67, 0.045], [1, 0.125]]);
                    data["lean"] = json!([[0, -1.6], [0.49, 1.6], [1, -1.6]])
                }
                "静止" | "退开" => {}
                _ => bail!("未知动作 {action}"),
            };
            let mut wide = merge(
                &data,
                &json!({"x":x,"h":h*1.19,"z":math(a,"z",0.32+n as f64*0.06)}),
            );
            let dist = d + 5.1 + math(a, "depth", 0.);
            let mut tall = merge(
                &data,
                &json!({"at":dist,"h":if !classic&&cast.len()>1{h.min(if cast.len()==2{1.55}else{1.18})}else{h},"x":math(a,"side",x*0.64)}),
            );
            if action == "跑入" {
                wide["x"] = json!([[start, if x > 0. { 4.1 } else { -4.1 }], [0.99, x]]);
                tall["at"] = json!([[start, d + 11.], [0.99, dist]])
            }
            if action == "退开" {
                wide["x"] = json!([
                    [0, x],
                    [0.27, x],
                    [0.73, x + if x >= 0. { 0.85 } else { -0.85 }],
                    [1, x + if x >= 0. { 0.85 } else { -0.85 }]
                ]);
                tall["at"] = json!([[0, dist], [0.27, dist], [0.73, dist + 1.8], [1, dist + 1.8]])
            }
            if (!classic && a["side"].is_null()) || a["follow"].is_number() {
                let frac = math(a, "follow", slot * 0.48 / (cast.len() - 1).max(1) as f64);
                ensure!(frac.abs() <= 0.48, "follow 越界");
                tall["x"] = follow(&travel, dist, frac, math(&leg, "focal", 0.92))
            }
            if let Some(waypoints) = a["path"].as_array() {
                ensure!(!waypoints.is_empty(), "path 不能留空");
                let (mut xs, mut ys) = (vec![], vec![]);
                let mut prev = -1.;
                for p in waypoints {
                    let t = num(&p[0], -1.);
                    let x = num(&p[1], 2.);
                    let y = num(&p[2], 0.);
                    ensure!(
                        (0.0..=1.).contains(&t) && t > prev && x.abs() <= 0.8 && y.abs() <= 8.,
                        "path 每点为 [进度,相对画面中心的横向比例,抬高]，进度递增"
                    );
                    prev = t;
                    xs.push(json!([t, x]));
                    ys.push(json!([t, y]));
                }
                let offset = json!(xs);
                let mut wx = vec![];
                let mut tx = vec![];
                for i in 0..=32 {
                    let u = i as f64 / 32.;
                    let x = val(&offset, 0., u, &V::Null);
                    let span = val(&shot["camera"]["span"], 6., u, &V::Null);
                    wx.push(json!([
                        u,
                        x * span + val(&shot["camera"]["x"], 0., u, &V::Null)
                    ]));
                    let track = follow(&travel, dist, x, math(&leg, "focal", 0.92));
                    tx.push(json!([u, val(&track, 0., u, &V::Null)]));
                }
                wide["x"] = json!(wx);
                tall["x"] = json!(tx);
                wide["y"] = json!(ys);
                tall["y"] = json!(ys);
            }
            if a["rig"].is_string() {
                ensure!(a["swap"].is_null(), "骨骼演员使用 blink、lip 和 tracks");
                let mouth = if yes(&a["lip"]) && !silent {
                    let (rel, offset) = if whole.is_some() {
                        (txt(&b["narration"]), cursor)
                    } else {
                        (file.as_str(), -lead)
                    };
                    bones::lips(&archive::exists(&base, rel)?, offset, sec)?
                } else {
                    V::Null
                };
                let sk = rig::prepare(b, a, sec, &mouth)
                    .with_context(|| format!("{id} 第 {} 位角色", n + 1))?;
                names.extend(bones::keys(&sk["nodes"]));
                for (row, target) in [
                    (merge(&wide, &a["wide"]), &mut layers),
                    (merge(&tall, &a["tall"]), &mut cards),
                ] {
                    target.push(merge(
                        &row,
                        &json!({"actor":n,"skeleton":sk,"asset":sk["nodes"][0]["asset"]}),
                    ))
                }
                continue;
            }
            for (mut row, target) in [
                (merge(&wide, &a["wide"]), &mut layers),
                (merge(&tall, &a["tall"]), &mut cards),
            ] {
                let mut prev = math(a, "at", 0.);
                for change in arr(&a["swap"]) {
                    let t = num(&change[0], 0.);
                    ensure!(t > prev && t < until, "表情切换时点不合法");
                    let mut part = row.clone();
                    part["to"] = json!(t);
                    target.push(part);
                    row["asset"] = change[1].clone();
                    row["from"] = json!(t);
                    prev = t;
                }
                target.push(row)
            }
        }
        let frame = arr(s.get("frame").unwrap_or(&b["frame"]));
        if !frame.is_empty() {
            for (n, sign) in [-1., 1.].into_iter().enumerate() {
                for near in [false, true] {
                    let asset = &frame[n % frame.len()];
                    let k = if near { 4.1 } else { 6.25 };
                    let params =
                        json!({"asset":asset,"flip":sign>0.,"lean":[[0,sign*1.5],[1,-sign*1.5]]});
                    layers.push(merge(&params,&json!({"x":sign*3.87,"z":if near{1.34}else{-1.75},"h":if near{1.04}else{2.63}})));
                    cards.push(merge(&params,&json!({"at":d+k,"h":if near{1.03}else{2.42},"x":follow(&travel,d+k,sign*if near{0.49}else{0.56},math(&leg,"focal",0.92))})))
                }
            }
        }
        for q in layers.iter().chain(&cards) {
            names.insert(txt(&q["asset"]).to_owned());
        }
        shot["layers"] = V::Array(layers);
        leg["cards"] = V::Array(cards);
        shots.push(shot);
        legs.push(leg);
        cursor += sec;
    }
    ensure!(
        whole.unwrap_or(0.) <= cursor + 1e-6,
        "整轨比绘本长，请延长最后一幕"
    );
    if decor {
        for v in ["oak", "pine", "bloom"] {
            names.insert(v.to_owned());
        }
    }
    let mut sorted: Vec<_> = names.into_iter().collect();
    sorted.sort();
    for key in sorted {
        out["assets"][&key] = b["assets"].get(&key).context("缺少纸件")?.clone()
    }
    out["shots"] = V::Array(shots);
    if yes(&b["wideOnly"]) {
        out["wideOnly"] = json!(true);
        out.as_object_mut().unwrap().remove("trail");
        out["skies"].as_object_mut().unwrap().remove(".ground");
    } else {
        out["trail"]["legs"] = V::Array(legs);
    }
    if !voices.is_empty() {
        out["narration"] = V::Array(voices)
    }
    Ok((out, pending))
}
pub fn pauses(p: &Path) -> Result<Vec<(f64, f64)>> {
    let mut reader = hound::WavReader::open(p)?;
    let s = reader.spec();
    if s.bits_per_sample != 16 {
        return Ok(vec![]);
    }
    let n = (s.channels as usize * s.sample_rate as usize / 50).max(1);
    let mut samples = reader.samples::<i16>();
    let mut levels = vec![];
    loop {
        let mut energy = 0.;
        let mut cnt = 0;
        for v in samples.by_ref().take(n) {
            energy += (v? as f64).powi(2);
            cnt += 1
        }
        if cnt < n {
            break;
        }
        levels.push((energy / n as f64).sqrt())
    }
    if levels.is_empty() {
        return Ok(vec![]);
    }
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let threshold = (sorted[sorted.len() * 93 / 100] * 0.065).max(12.);
    let mut gaps = vec![];
    let mut start = 0;
    for (i, v) in levels.iter().enumerate() {
        if *v >= threshold {
            if start > 0 && i >= start + 5 {
                gaps.push((start as f64 / 50., i as f64 / 50.))
            }
            start = i + 1
        }
    }
    Ok(gaps)
}
