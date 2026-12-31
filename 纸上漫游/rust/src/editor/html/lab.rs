//! Read-only rig inspection. Only projected art and pose data leave the editor.
use super::*;
use std::collections::BTreeSet;

fn prepare_lab(item: &V) -> Result<V> {
    let b = story(item, false)?;
    let (t, _) = compose::compile(&b, true)?;
    let base = media(&b)?;
    let r = render::Renderer::new(&t, &base)?;
    let mut data = render_data(&t, &r, &base, &r.m)?;
    data["title"] = t["title"].clone();
    data["project"] = b["id"].clone();
    let mut placed = BTreeSet::new();
    for (i, shot) in data["shots"]
        .as_array_mut()
        .context("缺少分镜")?
        .iter_mut()
        .enumerate()
    {
        let scene = &b["scenes"][i];
        shot["sid"] = scene["id"].clone();
        if let Some(layers) = shot["layers"].as_array_mut() {
            for (j, l) in layers.iter_mut().enumerate() {
                if !l["skeleton"].is_object() {
                    continue;
                }
                let a = l["actor"].as_u64().unwrap_or(j as u64) as usize;
                let actor = &scene["actors"][a];
                let name = actor["rig"]
                    .as_str()
                    .or_else(|| l["rig"].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("角色 {} · {}", a + 1, txt(&l["asset"])));
                placed.insert(name.clone());
                l["rigName"] = json!(name);
            }
        }
    }
    // A rig may be ready for inspection long before its first appearance.
    if let Some(rigs) = b["rigs"].as_object() {
        for name in rigs.keys().filter(|n| !placed.contains(*n)) {
            let sk = rig::prepare(&b, &json!({"rig":name}), 4., &V::Null)?;
            for key in bones::keys(&sk["nodes"]) {
                if data["assets"].get(&key).is_some() {
                    continue;
                }
                let v = b["assets"]
                    .get(&key)
                    .with_context(|| format!("角色 {name} 缺少纸件 {key}"))?;
                let (doc, ratio) = art(&base, v, true)?;
                data["assets"][&key] = doc;
                data["ratios"][&key] = json!(ratio);
            }
            let first = data["frames"].as_u64().context("缺少帧数")?;
            let count = data["fps"].as_u64().context("缺少帧率")? * 4;
            let extra = json!({"label":format!("{} · 未入镜",name),"sid":format!("rig/{}",name),
                "study":true,"duration":4,"_first":first,"_seconds":4,"_frames":count,
                "camera":{"x":0,"y":1.55,"span":3.4,"angle":0,"pitch":1},
                "layers":[{"rigName":name,"asset":sk["nodes"][0]["asset"],"skeleton":sk,
                    "h":2.7,"x":0,"y":0.18,"z":0,"actor":0,"foldY":true}]});
            data["shots"].as_array_mut().unwrap().push(extra);
            data["frames"] = json!(first + count);
        }
    }
    Ok(data)
}

fn assemble_lab(data: &V, standalone: bool) -> Result<String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    serde_json::to_writer(&mut enc, data)?;
    let scripts = if standalone {
        format!(
            "<script>{}</script><script>{}</script>",
            include_str!("../graphic.js"),
            include_str!("../rig_lab.js")
        )
    } else {
        r#"<script src="graphic.js"></script><script src="rig-lab.js"></script>"#.to_owned()
    };
    Ok(include_str!("../rig_lab.html")
        .replace("%%SCRIPTS%%", &scripts)
        .replace("%%WASM%%", &BASE64_STANDARD.encode(WASM))
        .replace("%%DATA%%", &BASE64_STANDARD.encode(enc.finish()?)))
}

pub fn lab_page(item: &V, standalone: bool) -> Result<String> {
    assemble_lab(&prepare_lab(item)?, standalone)
}
pub fn lab_export(item: &V) -> Result<V> {
    let data = prepare_lab(item)?;
    let html = assemble_lab(&data, true)?;
    let rigs = arr(&data["shots"])
        .iter()
        .flat_map(|s| arr(&s["layers"]))
        .filter_map(|l| l["rigName"].as_str())
        .collect::<BTreeSet<_>>();
    let dir = root()?.join("导出");
    let target = archive::fresh(&dir, &format!("{}-骨骼审查", txt(&data["title"])), ".html")?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    tmp.write_all(html.as_bytes())?;
    tmp.persist_noclobber(&target)?;
    Ok(
        json!({"file":target,"rigs":rigs,"scenes":arr(&data["shots"]).len(),"bytes":html.len(),"readOnly":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab_scripts_are_local_and_story_is_inert() -> Result<()> {
        let data = json!({"title":"</script><img src=x onerror=bad>"});
        for file in [false, true] {
            let text = assemble_lab(&data, file)?;
            assert!(!text.contains("onerror=bad") && !text.contains("%%"));
            assert_eq!(text.contains("<script src="), !file);
            assert!(text.contains("AGFzbQ") && !text.contains("voiceBytes"));
        }
        Ok(())
    }
}
