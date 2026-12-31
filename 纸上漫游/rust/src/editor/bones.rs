use super::*;
pub fn lips(p: &Path, offset: f64, sec: f64) -> Result<V> {
    let mut r = hound::WavReader::open(p)?;
    let fmt = r.spec();
    ensure!(fmt.bits_per_sample == 16, "语音驱动嘴型需 16 位 PCM WAV");
    let rate = fmt.sample_rate as f64;
    let start = offset.max(0.);
    if start >= r.duration() as f64 / rate {
        return Ok(json!([]));
    }
    r.seek((start * rate) as u32)?;
    let width = (rate * 0.05).round() as usize * fmt.channels as usize;
    let mut levels = vec![];
    let mut it = r.samples::<i16>();
    for _ in 0..((sec + offset.min(0.)) * 20.).ceil() as usize {
        let (mut sum, mut n) = (0., 0);
        for x in it.by_ref().take(width) {
            sum += (x? as f64).powi(2);
            n += 1
        }
        if n == 0 {
            break;
        }
        levels.push((sum / n as f64).sqrt());
    }
    if levels.is_empty() {
        return Ok(json!([]));
    }
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let threshold = (sorted[sorted.len() * 9 / 10] * 0.205).max(40.);
    let mut spans = vec![];
    let mut begin = None;
    for (i, &v) in levels.iter().chain([&0.]).enumerate() {
        let t = ((i as f64 * 0.05 - offset.min(0.)) / sec).min(1.);
        if v >= threshold {
            begin.get_or_insert(t);
        } else if let Some(a) = begin.take() {
            spans.push(json!([a, t]))
        }
    }
    Ok(json!(spans))
}
pub fn keys(nodes: &V) -> Vec<String> {
    arr(nodes)
        .iter()
        .flat_map(|n| {
            ["asset", "open", "closed"]
                .into_iter()
                .filter_map(|k| n[k].as_str().map(str::to_owned))
        })
        .collect()
}
fn survey(dir: &Path) -> Result<V> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut count = 0;
    let mut books = 0;
    let mut uses = BTreeMap::new();
    let mut poses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut sprites: BTreeSet<String> = BTreeSet::new();
    for file in fs::read_dir(dir)?.flatten() {
        let p = file.path();
        if !p.extension().is_some_and(|v| v == "json") {
            continue;
        }
        let b = get(&p)?;
        if !b["scenes"].is_array() {
            continue;
        }
        books += 1;
        for s in arr(&b["scenes"]) {
            for a in arr(&s["actors"]) {
                let Some(name) = a["rig"].as_str() else {
                    continue;
                };
                count += 1;
                let motion = a["motion"].as_str().unwrap_or("静止");
                *uses.entry(motion.to_string()).or_insert(0u64) += 1;
                let sk = rig::prepare(&b, a, 1., &V::Null)?;
                let mut times = vec![0., 1.];
                for v in sk["tracks"].as_object().context("缺动作")?.values() {
                    for key in arr(v) {
                        times.push(num(&key[0], 0.));
                    }
                }
                let mut best = 0.;
                let mut signature = String::new();
                for t in times {
                    let pose = rig::inspect(&sk, t)?;
                    let mut score = 0.;
                    let mut key = vec![];
                    for n in arr(&sk["nodes"]) {
                        let id = txt(&n["name"]);
                        if matches!(id, "道具" | "书包") {
                            continue;
                        }
                        for k in ["asset", "open", "closed"] {
                            if let Some(v) = n[k].as_str() {
                                sprites.insert(v.to_string());
                            }
                        }
                        let Some(track) = sk["tracks"].get(id) else {
                            continue;
                        };
                        let diff = val(track, 0., t, &V::Null);
                        score += diff.abs();
                        let step = (diff / 15.).round() as i32;
                        if step != 0 && pose["joints"][id].is_object() {
                            key.push(format!("{id}{step}"))
                        }
                    }
                    if score > best {
                        best = score;
                        key.sort();
                        signature = key.join(",");
                    }
                }
                poses.entry(name.into()).or_default().insert(signature);
            }
        }
    }
    let counts = poses
        .iter()
        .map(|(k, v)| (k, v.len()))
        .collect::<BTreeMap<_, _>>();
    Ok(
        json!({"books":books,"actors":count,"usage":uses,"sprites":sprites,"distinctPeakPoses":counts,"signatures":poses}),
    )
}
pub fn command(args: &[String]) -> Result<V> {
    let v = |i: usize| args.get(i).map(String::as_str).unwrap_or_default();
    match v(1){
 "actions"=>Ok(rig::actions()),
 "stats"=>survey(Path::new(v(2))),
 "bind"=>{let raw=input(v(2))?;let nodes=rig::bind(&raw)?;let mut parts=json!({});
 for mut n in nodes.as_array().unwrap().clone(){let name=n.as_object_mut().unwrap().remove("name").unwrap();parts[txt(&name)]=n;}
 Ok(json!({"parts":parts}))},
 "example"=>{let value=include_str!("../../../骨骼示例.json");if v(2)=="--out"{fs::File::create_new(v(3))?.write_all(value.as_bytes())?;Ok(json!({"file":v(3)}))}else{Ok(serde_json::from_str(value)?)}},
 "lab"=>html::lab_export(&argument(v(2))?),
 "check"|"pose"=>{
 let b=story(&argument(v(2))?,false)?;let(t,pending)=compose::compile(&b,true)?;
 let mut stats=vec![];let mut warnings=vec![];
 for(i,s)in arr(&t["shots"]).iter().enumerate(){
 let id=&b["scenes"][i]["id"];
 let mut selection=s.clone();selection["_seconds"]=s["duration"].clone();
 let q=option(args,"--at","0.5").parse::<f64>()?;
 ensure!((0.0..=1.).contains(&q),"--at 必须在 0 到 1 之间");
 let layers=arr(&s["layers"]);let rows=stage::resolve(layers,&selection,q*math(s,"duration",1.))?;
 for actor in rows.iter() {
 let sk=&actor["skeleton"];if sk.is_null(){continue}
 if v(1)=="pose"&&(v(3).is_empty()||v(3).starts_with("--")||id==v(3))&&actor["actor"]==option(args,"--actor","0").parse::<usize>()?{
 return rig::inspect(sk,q)}
 let unset=arr(&sk["nodes"]).iter().filter(|n|n["limits"].is_null()).map(|n|txt(&n["name"])).collect::<Vec<_>>();
 stats.push(json!({"scene":id,"actor":actor["actor"],"joints":arr(&sk["nodes"]).len(),"missingLimits":unset,"mouthIntervals":arr(&sk["mouth"]).len()}));
 }
 if v(1)=="check" && rows.iter().any(|actor|!actor["skeleton"].is_null()){
     let sec=math(s,"duration",1.);
     let frames=(sec*24.).round() as usize;
     let mut seen=std::collections::HashSet::new();
     for tick in 0..=frames {
         let u=tick as f64/frames.max(1) as f64;
         let current=stage::resolve(layers,&selection,u*sec)?;
         for actor in current.iter().filter(|a|!a["skeleton"].is_null()) {
             let pose=rig::inspect(&actor["skeleton"],u)?;
             let mut warn=|kind:&str,name:&str,detail:&V|{
                 if seen.insert((actor["actor"].to_string(),kind.to_owned(),name.to_owned())) {
                     warnings.push(json!({"scene":id,"actor":actor["actor"],"kind":kind,"joint":name,
                         "firstClampedAt":u,"frame":tick,"seconds":u*sec,"detail":detail}));
                 }
             };
             for k in arr(&pose["ik"]) {
                 if yes(&k["clamped"]) {warn("ik",txt(&k["end"]),k);}
             }
             if let Some(joints)=pose["joints"].as_object() {
                 for (name,joint) in joints {
                     if yes(&joint["limited"]) {warn("limit",name,joint);}
                 }
             }
         }
     }
 }
 }
 ensure!(v(1)!="pose"&&!stats.is_empty(),"未找到骨骼角色，请检查幕号和 --actor");
 render::Renderer::new(&t,&media(&b)?)?;
 Ok(json!({"actors":stats,"warnings":warnings,"pending":pending}))
 },
 _=>bail!("rig actions | stats 分集目录 | example | bind 部件.json | check 分镜 | lab 分镜 | pose 分镜 [s1] [--actor 0] [--at 0.5]")
 }
}
