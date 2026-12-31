use super::*;
/// Compact, editable series spec. Expand identical role definitions once per episode.
fn expand(def: &V, episode: &V) -> Result<V> {
    let mut book = merge(def, episode);
    let cast = merge(&def["cast"], &episode["cast"]);
    for k in ["rigs", "assets", "motions"] {
        if def[k].is_object() {
            book[k] = merge(&def[k], &episode[k])
        }
    }
    book.as_object_mut().unwrap().remove("cast");
    let scenes = book["scenes"].as_array_mut().context("分集需要 scenes")?;
    for s in scenes {
        if s.is_array() {
            ensure!(
                (3..=4).contains(&arr(s).len()),
                "每幕为 [台词,模板,演员,可选设置]"
            );
            *s = merge(&json!({"text":s[0],"template":s[1],"actors":s[2]}), &s[3])
        }
        if let Some(actors) = s["actors"].as_array_mut() {
            for a in actors {
                let key = a.as_str().or(a["use"].as_str()).unwrap_or("");
                if let Some(p) = cast.get(key) {
                    let mut actor = if p.is_string() {
                        json!({"asset":p})
                    } else {
                        p.clone()
                    };
                    if a.is_object() {
                        actor = merge(&actor, a);
                        actor.as_object_mut().unwrap().remove("use");
                    }
                    *a = actor;
                } else {
                    ensure!(a["use"].is_null(), "未知演员 {key}")
                }
            }
        }
    }
    Ok(book)
}
pub fn split(source: &V, out: &str) -> Result<V> {
    let episodes = arr(&source["episodes"]);
    ensure!((1..=50).contains(&episodes.len()), "episodes 需 1 至 50 本");
    let base = Path::new(out);
    ensure!(!out.is_empty() && !base.exists(), "--out 指定新目录");
    let mut files = vec![];
    for ep in episodes {
        let b = expand(&source["defaults"], ep)?;
        let name = label(b["project"].as_str().unwrap_or(txt(&b["title"])))?;
        let file = base.join(format!("{name}.json"));
        ensure!(!files.iter().any(|(f, _)| *f == file), "项目名重复");
        files.push((file, serde_json::to_vec_pretty(&b)?))
    }
    fs::create_dir_all(base)?;
    for (p, data) in &files {
        fs::File::create_new(p)?.write_all(data)?;
    }
    Ok(json!({"out":base,"books":files.len()}))
}
