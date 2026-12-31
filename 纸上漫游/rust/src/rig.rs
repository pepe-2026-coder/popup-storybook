use super::*;
use std::f64::consts::PI;
type Point = (f64, f64);
fn pair(v: &V) -> Result<Point> {
    ensure!(arr(v).len() == 2, "坐标需要 [x,y]");
    Ok((
        v[0].as_f64().context("x 数值")?,
        v[1].as_f64().context("y 数值")?,
    ))
}
fn rot(p: Point, a: f64) -> Point {
    let (s, c) = a.to_radians().sin_cos();
    (c * p.0 + s * p.1, c * p.1 - s * p.0)
}
fn path_angle(v: Point) -> f64 {
    v.1.atan2(v.0)
}
fn dist(v: Point) -> f64 {
    v.0.hypot(v.1)
}
fn rule(name: &str) -> V {
    let side = if name.starts_with("左") { -1. } else { 1. };
    let prefix = if side < 0. { "左" } else { "右" };
    let role = name.trim_start_matches(['左', '右']);
    let (parent, x, y, h, p, order) = match role {
        "身体" | "躯干" => ("".into(), 0., 0.24, 0.46, 0., 0),
        "头" => ("身体".into(), 0., 0.445, 0.34, 0., 5),
        "眼睛" | "眼" => (
            "头".into(),
            if name == role { 0. } else { side * 0.073 },
            0.185,
            0.062,
            0.5,
            6,
        ),
        "嘴" | "嘴巴" => ("头".into(), 0., 0.087, 0.055, 0.5, 7),
        "耳朵" => ("头".into(), side * 0.134, 0.26, 0.13, 0.2, 4),
        "上臂" | "手臂" => ("身体".into(), side * 0.172, 0.392, 0.22, 0.9, 1),
        "前臂" | "小臂" => (format!("{prefix}上臂"), 0., -0.18, 0.205, 0.9, 2),
        "手" => (format!("{prefix}前臂"), 0., -0.165, 0.096, 0.7, 3),
        "道具" | "手持物" => (format!("{prefix}手"), 0., -0.034, 0.22, 0.25, 4),
        "大腿" | "腿" => ("身体".into(), side * 0.094, 0.045, 0.163, 0.9, -3),
        "小腿" => (format!("{prefix}大腿"), 0., -0.128, 0.145, 0.9, -2),
        "脚" => (format!("{prefix}小腿"), 0., -0.107, 0.065, 0.75, -1),
        _ => ("身体".into(), 0., 0., 0.18, 0.5, 2),
    };
    json!({"parent":parent,"at":[x,y],"h":h,"pivot":[0.5,p],"angle":0,"order":order})
}
/// Turn named parts into a stable parent-first array, independent of JSON key order.
pub fn bind(spec: &V) -> Result<V> {
    let parts = spec
        .get("parts")
        .unwrap_or(spec)
        .as_object()
        .context("需要 parts 字典")?;
    ensure!(
        (1..=60).contains(&parts.len()),
        "每个角色需要 1 至 60 个部件"
    );
    let mut nodes = vec![];
    for (name, raw) in parts {
        archive::label(name)?;
        let mut node = merge(&rule(name), raw);
        if raw.is_string() {
            node["asset"] = raw.clone()
        }
        node["name"] = json!(name);
        let limits = check_limits(&node)?;
        ensure!(
            spec["requireLimits"] != true || limits.is_some(),
            "{name} 必须显式设置 limits"
        );
        if !node["stack"].is_null() && !node["stack"].is_number() {
            track(&node["stack"], 2).with_context(|| format!("{name}.stack 需要数值或层级曲线"))?;
        }
        if !node["weld"].is_null() {
            archive::label(txt(&node["weld"])).context("weld 需要非空组名")?;
        }
        for k in ["asset", "closed", "open"] {
            if k == "asset" || !node[k].is_null() {
                ensure!(!txt(&node[k]).is_empty(), "{name}.{k} 需要素材 ID")
            }
        }
        if raw.get("parent").is_none() {
            let mut parent = txt(&node["parent"]).to_string();
            let (mut x, mut y) = pair(&node["at"])?;
            while !parent.is_empty() && !parts.contains_key(&parent) {
                let alias = parent
                    .replace("身体", "躯干")
                    .replace("前臂", "小臂")
                    .replace("上臂", "手臂");
                if parts.contains_key(&alias) {
                    parent = alias;
                    break;
                }
                let next = rule(&parent);
                let off = pair(&next["at"])?;
                x += off.0;
                y += off.1;
                parent = txt(&next["parent"]).into();
            }
            node["parent"] = json!(parent);
            if raw.get("at").is_none() {
                node["at"] = json!([x, y])
            }
        }
        let par = node["parent"]
            .as_str()
            .context("parent 需为名称，根节点填空串")?;
        ensure!(
            par.is_empty() || parts.contains_key(par),
            "{name} 找不到父关节 {par}"
        );
        let (x, y) = pair(&node["at"])?;
        let (u, v) = pair(&node["pivot"])?;
        ensure!(
            x.abs() <= 12.
                && y.abs() <= 12.
                && (0.0..=1.).contains(&u)
                && (0.0..=1.).contains(&v)
                && (0.0001..=10.).contains(&math(&node, "h", -1.))
                && node["angle"].is_number(),
            "{name} 的 at、pivot、h 或 angle 越界"
        );
        nodes.push(node);
    }
    let mut sorted: Vec<V> = vec![];
    while !nodes.is_empty() {
        let i = nodes
            .iter()
            .position(|n| n["parent"] == "" || sorted.iter().any(|s| s["name"] == n["parent"]))
            .context("父子关节存在循环")?;
        sorted.push(nodes.remove(i));
    }
    Ok(V::Array(sorted))
}
pub fn actions() -> V {
    json!({
    "静止":{},
    "点头":{"头":[[0,0],[0.32,13],[0.48,0],[0.68,9],[1,0]]},
    "摇头":{"头":[[0,0],[0.22,-12],[0.42,10],[0.65,-8],[0.84,5],[1,0]]},
    "挥手":{"右上臂":[[0,0],[0.2,-100],[0.82,-100],[1,0]],"右前臂":[[0,0],[0.2,-65],[0.34,-26],[0.48,-72],[0.62,-26],[0.77,-68],[1,0]]},
    "走路":{"左大腿":[[0,22],[0.25,-22],[0.5,22],[0.75,-22],[1,22]],"右大腿":[[0,-22],[0.25,22],[0.5,-22],[0.75,22],[1,-22]],"左上臂":[[0,-20],[0.25,20],[0.5,-20],[0.75,20],[1,-20]],"右上臂":[[0,20],[0.25,-20],[0.5,20],[0.75,-20],[1,20]],"左小腿":[[0,28],[0.24,0],[0.5,28],[0.74,0],[1,28]],"右小腿":[[0,0],[0.24,28],[0.5,0],[0.74,28],[1,0]]},
    "刷牙":{"右上臂":-34,"右前臂":[[0,-147],[0.2,-161],[0.4,-147],[0.6,-161],[0.8,-147],[1,-161]],"右手":[[0,-6],[0.25,7],[0.5,-6],[0.75,7],[1,-6]]},
    "鞠躬":{"身体":[[0,0],[0.4,18],[0.65,18],[1,0]],"头":[[0,0],[0.35,15],[0.7,15],[1,0]]}
    })
}
fn track(v: &V, n: usize) -> Result<()> {
    let mut prev = -1.;
    ensure!(!arr(v).is_empty(), "关键帧不能为空");
    for pair in arr(v) {
        let t = num(&pair[0], -1.);
        ensure!(
            arr(pair).len() == n
                && arr(pair).iter().all(V::is_number)
                && t > prev
                && (0.0..=1.).contains(&t),
            "关键帧按 0 到 1 严格递增，共 {n} 列"
        );
        prev = t;
    }
    Ok(())
}
pub fn motion_tracks(v: &V) -> Result<&V> {
    let tracks = &v["tracks"];
    let map = tracks.as_object().context("动作需要 tracks 关节曲线")?;
    ensure!(
        v["version"] == 1 && (1..=60).contains(&map.len()),
        "动作须为 version 1，含 1 到 60 个关节"
    );
    for (name, tr) in map {
        archive::label(name)?;
        ensure!(arr(tr).len() <= 2048, "单关节关键帧过多");
        if !tr.is_number() {
            track(tr, 2).with_context(|| format!("关节 {name}"))?
        }
    }
    Ok(tracks)
}
pub fn prepare(book: &V, a: &V, sec: f64, mouth: &V) -> Result<V> {
    let id = txt(&a["rig"]);
    let r = book["rigs"]
        .get(id)
        .with_context(|| format!("缺少角色 {id}"))?;
    let mut spec = merge(&r["parts"], &a["parts"]);
    if let Some(prop) = a["hold"].as_str() {
        let mut n = spec["道具"].clone();
        if !n.is_object() {
            n = json!({})
        }
        n["asset"] = json!(prop);
        spec["道具"] = n
    }
    let mut nodes = bind(&spec)?;
    for node in nodes.as_array_mut().unwrap() {
        let name = txt(&node["name"]);
        let limits = &r["parts"][name]["limits"];
        if !limits.is_null() {
            ensure!(
                a["parts"][name]["limits"].is_null() || a["parts"][name]["limits"] == *limits,
                "分镜不得覆盖纸偶 {id} 的关节 {name} 限位"
            );
            node["limits"] = limits.clone();
        }
        ensure!(
            r["requireLimits"] != true || check_limits(node)?.is_some(),
            "纸偶 {id} 的 {} 缺少限位",
            node["name"]
        );
    }
    if !a["nodeStacks"].is_null() {
        for (key, value) in a["nodeStacks"]
            .as_object()
            .context("nodeStacks 需要关节名与层级")?
        {
            let n = nodes
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|n| n["name"] == *key)
                .with_context(|| format!("nodeStacks 找不到关节 {key}"))?;
            if !value.is_number() {
                track(value, 2)?;
            }
            n["stack"] = value.clone();
        }
    }
    let motion = a["motion"].as_str().unwrap_or("静止");
    let bank = actions();
    let custom = book["motions"].get(motion);
    let mut tracks = custom
        .or_else(|| bank.get(motion))
        .with_context(|| format!("未知动作 {motion}，用 rig actions"))?
        .clone();
    let known = |name: &str| arr(&nodes).iter().any(|v| v["name"] == name);
    if !a["jointMap"].is_null() {
        let map = a["jointMap"]
            .as_object()
            .context("jointMap 需为动作关节到角色关节的字典")?;
        let mut mapped = json!({});
        for key in map.keys() {
            ensure!(tracks.get(key).is_some(), "动作 {motion} 没有关节 {key}")
        }
        for (src, curve) in tracks.as_object().context("动作需要关节字典")? {
            let dst = match map.get(src) {
                Some(V::Null) => continue,
                Some(name) => name.as_str().context("jointMap 的目标应为关节名或 null")?,
                None => src.as_str(),
            };
            ensure!(
                known(dst),
                "动作 {motion} 的 {src} 找不到对应关节 {dst}，请设置 jointMap"
            );
            ensure!(mapped.get(dst).is_none(), "动作中多个关节映射到 {dst}");
            mapped[dst] = curve.clone();
        }
        ensure!(!mapped.as_object().unwrap().is_empty(), "没有可用关节");
        tracks = mapped;
    }
    if let Some(m) = tracks.as_object_mut() {
        if custom.is_none() {
            m.retain(|k, _| known(k));
            ensure!(
                motion == "静止" || !m.is_empty(),
                "动作 {motion} 找不到适用部件"
            )
        }
    } else {
        bail!("动作需要关节字典")
    }
    ensure!(
        a["tracks"].is_null() || a["tracks"].is_object(),
        "tracks 需要关节字典"
    );
    tracks = merge(&tracks, &a["tracks"]);
    for (name, tr) in tracks.as_object().unwrap() {
        ensure!(known(name), "未知关节 {name}");
        if !tr.is_number() {
            track(tr, 2)?
        }
    }
    for k in ["blink", "speaking"] {
        ensure!(a[k].is_array() || a[k].is_null(), "{k} 需要数组")
    }
    for x in arr(&a["blink"]) {
        ensure!((0.0..=1.).contains(&num(x, -1.)), "blink 进度越界")
    }
    for x in arr(&a["speaking"]) {
        let (l, r) = pair(x)?;
        ensure!(l >= 0. && l < r && r <= 1., "speaking 区间越界")
    }
    if !arr(&a["blink"]).is_empty() {
        ensure!(
            arr(&nodes).iter().any(|n| n["closed"].is_string()),
            "眨眼需要 closed 素材"
        )
    }
    if yes(&a["lip"]) {
        ensure!(
            arr(&nodes).iter().any(|n| n["open"].is_string()),
            "嘴型需要 open 素材"
        )
    }
    ensure!(
        a["ik"].is_null() || a["ik"].is_array() || a["ik"].is_object(),
        "ik 需要数组"
    );
    for k in many(&a["ik"]) {
        if let Some(g) = k.get("grip") {
            ensure!(
                k["reach"].is_null() && k["target"].is_null(),
                "grip 不与 reach、target 混用"
            );
            ensure!(
                !txt(&g["role"]).is_empty() && !txt(&g["point"]).is_empty(),
                "grip 需要 role 和 point"
            );
            grip_weight(g, 0.)?;
            ensure!(
                k["wrist"].is_null() || k["wrist"].is_number(),
                "wrist 应为手腕角度"
            );
        } else if k["target"][0].is_array() {
            track(&k["target"], 3)?
        } else {
            pair(&k["target"])?;
        }
    }
    let v = json!({"nodes":nodes,"tracks":tracks,"ik":many(&a["ik"]),"blink":a["blink"],"seconds":sec,"speaking":a["speaking"],"mouth":if yes(&a["lip"]){mouth}else{&V::Null}});
    solve(&v, 0.)?;
    if motion.starts_with('@') {
        Ok(merge(&v, &json!({"motionAsset":motion})))
    } else {
        Ok(v)
    }
}

#[derive(Clone, Copy, Default)]
struct Joint {
    p: Point,
    a: f64,
    local: f64,
    limited: bool,
}
fn check_limits(n: &V) -> Result<Option<(f64, f64)>> {
    if n["limits"].is_null() {
        return Ok(None);
    }
    let (min, max) = pair(&n["limits"]).context("limits 应为 [最小角度,最大角度]")?;
    ensure!(
        -360. <= min && min <= max && max <= 360. && max - min <= 360.,
        "{} 的 limits 范围无效",
        txt(&n["name"])
    );
    Ok(Some((min, max)))
}
fn target(v: &V, t: f64) -> Result<Point> {
    if !v[0].is_array() {
        return pair(v);
    }
    let coord = |j: usize| {
        let k = V::Array(arr(v).iter().map(|f| json!([f[0], f[j]])).collect());
        val(&k, 0., t, &V::Null)
    };
    Ok((coord(1), coord(2)))
}
// Binding is a time window on an otherwise ordinary FK performance.
// Ease into/out of the constrained pose without changing either bone length.
pub fn grip_weight(g: &V, t: f64) -> Result<f64> {
    let read = |k: &str, d| -> Result<f64> {
        match g.get(k) {
            Some(v) => v.as_f64().with_context(|| format!("grip.{k} 必须是数字")),
            None => Ok(d),
        }
    };
    let from = read("from", 0.)?;
    let to = read("to", 1.)?;
    let fade = read("fade", 0.04_f64.min((to - from) * 0.5))?;
    ensure!(
        from >= 0. && from < to && to <= 1. && fade >= 0. && fade * 2. <= to - from + 1e-10,
        "grip 时间区间或过渡长度无效"
    );
    if t < from || t > to {
        return Ok(0.);
    }
    if fade == 0. {
        return Ok(1.);
    }
    let a = if from > 0. { (t - from) / fade } else { 1. };
    let b = if to < 1. { (to - t) / fade } else { 1. };
    let u = a.min(b).clamp(0., 1.);
    Ok(u * u * (3. - 2. * u))
}
fn solve(sk: &V, t: f64) -> Result<(Vec<Joint>, Vec<V>)> {
    let nodes = arr(&sk["nodes"]);
    ensure!(
        (1..=60).contains(&nodes.len()) && many(&sk["ik"]).len() <= 16,
        "骨骼数据异常"
    );
    let ids: HashMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (txt(&n["name"]), i))
        .collect();
    let parent = |i: usize| ids.get(txt(&nodes[i]["parent"])).copied();
    let eval = |fixed: &HashMap<usize, f64>| -> Result<Vec<Joint>> {
        let mut result: Vec<Joint> = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            let root = if let Some(k) = parent(i) {
                *result.get(k).context("关节顺序有误")?
            } else {
                Joint::default()
            };
            let off = rot(
                pair(&n["at"])?,
                if yes(&n["lockAngle"]) { 0. } else { root.a },
            );
            let requested = fixed.get(&i).copied().unwrap_or_else(|| {
                (if yes(&n["lockAngle"]) { 0. } else { root.a })
                    + math(n, "angle", 0.)
                    + val(&sk["tracks"][txt(&n["name"])], 0., t, &V::Null)
            });
            let base = if yes(&n["lockAngle"]) { 0. } else { root.a };
            let mut local = requested - base;
            let mut a = requested;
            let mut limited = false;
            if let Some((lo, hi)) = check_limits(n)? {
                // IK may return an equivalent angle one full turn away.
                if fixed.contains_key(&i) && (local < lo || local > hi) {
                    local += 360. * (((hi + lo) * 0.5 - local) / 360.).round();
                }
                limited = local < lo - 1e-8 || local > hi + 1e-8;
                local = local.clamp(lo, hi);
                a = base + local;
            }
            result.push(Joint {
                p: (root.p.0 + off.0, root.p.1 + off.1),
                a,
                local,
                limited,
            });
        }
        Ok(result)
    };
    let mut fixed = HashMap::new();
    let mut diagnostics = vec![];
    let mut joints = eval(&fixed)?;
    for k in many(&sk["ik"]) {
        let end = *ids.get(txt(&k["end"])).context("ik.end 关节不存在")?;
        let lower = parent(end).context("IK 需要两段父骨")?;
        let upper = parent(lower).context("IK 需要两段父骨")?;
        let weight = if let Some(g) = k.get("grip") {
            let w = grip_weight(g, t)?;
            if w == 0. || k["target"].is_null() {
                continue;
            }
            w
        } else {
            1.
        };
        ensure!(
            !fixed.contains_key(&upper) && !fixed.contains_key(&lower),
            "IK 骨链重叠"
        );
        let goal = target(&k["target"], t)?;
        let p = joints[upper].p;
        let delta = (goal.0 - p.0, goal.1 - p.1);
        let u = pair(&nodes[lower]["at"])?;
        let v = pair(&nodes[end]["at"])?;
        let (l, r) = (dist(u), dist(v));
        ensure!(l > 1e-6 && r > 1e-6, "IK 骨长不能为零");
        let d = dist(delta).clamp((l - r).abs().max(1e-8), l + r);
        let theta = path_angle(delta);
        let bend = math(k, "bend", 1.);
        ensure!(bend.abs() == 1., "bend 取 1 或 -1");
        let a = theta
            + bend
                * ((l * l + d * d - r * r) / (2. * l * d))
                    .clamp(-1., 1.)
                    .acos();
        let b = path_angle((d * theta.cos() - l * a.cos(), d * theta.sin() - l * a.sin()));
        let blend = |base: f64, desired: f64| {
            if weight >= 1. {
                desired
            } else {
                base + ((desired - base + 180.).rem_euclid(360.) - 180.) * weight
            }
        };
        fixed.insert(
            upper,
            blend(joints[upper].a, (path_angle(u) - a) * 180. / PI),
        );
        fixed.insert(
            lower,
            blend(joints[lower].a, (path_angle(v) - b) * 180. / PI),
        );
        if k.get("grip").is_some() {
            if let Some(wrist) = k["wrist"].as_f64() {
                fixed.insert(end, blend(joints[end].a, wrist));
            }
        }
        joints = eval(&fixed)?;
        let miss = dist((goal.0 - joints[end].p.0, goal.1 - joints[end].p.1));
        let limited: Vec<_> = [upper, lower, end]
            .into_iter()
            .filter(|&j| joints[j].limited)
            .map(|j| &nodes[j]["name"])
            .collect();
        diagnostics.push(json!({"end":k["end"],"clamped":(dist(delta)-d).abs()>1e-6 || (weight>=1. && miss>1e-6),"target":goal,"reached":joints[end].p,"weight":weight,"limited":limited,"miss":miss}));
    }
    Ok((joints, diagnostics))
}
fn active(v: &V, t: f64) -> bool {
    arr(v)
        .iter()
        .any(|p| num(&p[0], 1.) <= t && t < num(&p[1], 0.))
}
fn sprite<'a>(sk: &V, n: &'a V, t: f64) -> &'a V {
    if n["closed"].is_string()
        && arr(&sk["blink"])
            .iter()
            .any(|v| ((t - num(v, 0.)) * math(sk, "seconds", 1.)).abs() < 0.073)
    {
        return &n["closed"];
    }
    if n["open"].is_string()
        && active(&sk["mouth"], t)
        && (arr(&sk["speaking"]).is_empty() || active(&sk["speaking"], t))
    {
        return &n["open"];
    }
    &n["asset"]
}
pub fn inspect(sk: &V, t: f64) -> Result<V> {
    ensure!((0.0..=1.).contains(&t), "进度应在 0…1");
    let (joints, ik) = solve(sk, t)?;
    let mut out = json!({"at":t,"ik":ik,"joints":{}});
    for (n, j) in arr(&sk["nodes"]).iter().zip(joints) {
        out["joints"][txt(&n["name"])] = json!({"pos":j.p,"angle":j.a,"local":j.local,"limited":j.limited,"asset":sprite(sk,n,t)})
    }
    Ok(out)
}
pub fn expand(v: &V, s: &V, time: f64) -> Result<Vec<V>> {
    let sk = &v["skeleton"];
    let t = time / math(s, "_seconds", 1.).max(1e-8);
    let (joints, _) = solve(sk, t)?;
    let scale = val(&v["h"], 1., time, s);
    let side = if yes(&v["flip"]) { -1. } else { 1. };
    let tilt = val(&v["lean"], 0., time, s);
    let mut layers = vec![];
    for (n, j) in arr(&sk["nodes"]).iter().zip(&joints) {
        if yes(&n["hidden"]) {
            continue;
        }
        let off = rot((side * j.p.0, j.p.1), tilt);
        if math(n, "from", 0.) > t || math(n, "to", 1.) <= t {
            continue;
        }
        let mut layer = json!({"asset":sprite(sk,n,t),"h":scale*(if sprite(sk,n,t)==&n["open"]{math(n,"openH",math(n,"h",1.))}else if sprite(sk,n,t)==&n["closed"]{math(n,"closedH",math(n,"h",1.))}else{math(n,"h",1.)}),"lean":tilt+side*j.a,"flip":(side<0.)!=yes(&n["flip"]),"_joint":[off.0*scale,off.1*scale],"pivot":n["pivot"]});
        if let Some(end) = n["skinTo"].as_str() {
            let i = arr(&sk["nodes"])
                .iter()
                .position(|node| node["name"] == end)
                .context("skinTo 目标不存在")?;
            let p = joints[i].p;
            let d = (p.0 - j.p.0, p.1 - j.p.1);
            let pivot = num(&n["pivot"][0], 0.8);
            let reach = pivot - math(n, "tip", 0.1);
            ensure!(reach.abs() > 0.01, "tip 和 pivot.x 不能重合");
            let along = if reach > 0. { -1. } else { 1. };
            layer["width"] = json!(scale * dist(d) / reach.abs());
            layer["lean"] = json!(tilt - side * (along * d.1).atan2(along * d.0).to_degrees());
        }
        if let Some(group) = n["weld"].as_str() {
            layer["_weld"] = json!(group);
        }
        layer["_localOrder"] = json!(val(&n["order"], 0., t, &V::Null));
        for k in [
            "angle", "opacity", "hinge", "shadow", "y", "hop", "order", "stack",
        ] {
            if let Some(value) = v.get(k) {
                layer[k] = value.clone()
            }
        }
        if !n["stack"].is_null() {
            layer["stack"] = json!(val(&n["stack"], 0., t, &V::Null));
        }
        layers.push((math(&layer, "_localOrder", 0.), layer));
    }
    layers.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Allocate one draw slot per contiguous group before mixing actors.
    // Another actor with the same depth must not split this silhouette.
    for group in
        layers.chunk_by_mut(|a, b| a.1["_weld"].is_string() && a.1["_weld"] == b.1["_weld"])
    {
        if group.len() > 1 {
            let order = group[0].0;
            for (_, part) in group {
                part["_localOrder"] = json!(order)
            }
        }
    }
    Ok(layers.into_iter().map(|(_, v)| v).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn book() -> V {
        json!({"rigs":{"鱼":{"parts":{"身体":"base","右上臂":"a","右前臂":"b","右手":"hand","道具":"prop","头":"head","眼睛":{"asset":"eye","closed":"blink"},"嘴":{"asset":"mouth","open":"o"}}}}})
    }
    #[test]
    fn motion_retargets_and_keeps_one_draw_slot() -> Result<()> {
        let b = json!({"rigs":{"豆":{"parts":{
            "甲":{"asset":"a","parent":"","at":[0,0],"weld":"躯干","order":1},
            "乙":{"asset":"b","parent":"甲","at":[0,0.4],"weld":"躯干","order":2}
        }}},"motions":{"@试验":{"腰":[[0,0],[1,60]],"头":-20}}});
        let mut a = json!({"rig":"豆","motion":"@试验"});
        assert!(prepare(&b, &a, 1., &V::Null).is_err());
        a["jointMap"] = json!({"腰":"甲","头":"乙"});
        let sk = prepare(&b, &a, 1., &V::Null)?;
        assert_eq!(inspect(&sk, 1.)?["joints"]["乙"]["angle"], 40.);
        let layers = expand(&json!({"skeleton":sk}), &json!({"_seconds":1.}), 0.5)?;
        assert_eq!(layers[0]["_localOrder"], layers[1]["_localOrder"]);
        assert_eq!(layers[1]["_weld"], "躯干");
        a["jointMap"]["头"] = json!("甲");
        assert!(prepare(&b, &a, 1., &V::Null).is_err());
        Ok(())
    }
    #[test]
    fn parent_relative_limits_apply_to_fk_and_ik() -> Result<()> {
        let mut b = book();
        b["rigs"]["鱼"]["parts"]["右上臂"] = json!({"asset":"a","limits":[-4,8]});
        let s = prepare(
            &b,
            &json!({"rig":"鱼","tracks":{"身体":20,"右上臂":60}}),
            1.,
            &V::Null,
        )?;
        let j = inspect(&s, 0.5)?;
        assert_eq!(j["joints"]["右上臂"]["angle"], 28.);
        assert_eq!(j["joints"]["右上臂"]["limited"], true);
        let ik = prepare(
            &b,
            &json!({"rig":"鱼","ik":{"end":"右手","target":[0.31,0.58]}}),
            1.,
            &V::Null,
        )?;
        let r = inspect(&ik, 0.5)?;
        assert!(num(&r["joints"]["右上臂"]["local"], 999.).abs() <= 8.);
        assert_eq!(r["ik"][0]["clamped"], true);
        assert!(bind(&json!({"手":{"asset":"p","limits":[10,-5]}})).is_err());
        Ok(())
    }
    #[test]
    fn required_limits_cannot_be_dropped_or_overridden() -> Result<()> {
        let mut spec = json!({"requireLimits":true,"parts":{"身体":{"asset":"coat"}}});
        assert!(bind(&spec).is_err());
        spec["parts"]["身体"]["limits"] = json!([0, 0]);
        let b = json!({"rigs":{"米":spec}});
        let changed = json!({"rig":"米","parts":{"身体":{"asset":"coat2","limits":[-90,90]}}});
        assert!(prepare(&b, &changed, 1., &V::Null).is_err());
        let sk = prepare(&b, &json!({"rig":"米","tracks":{"身体":15}}), 1., &V::Null)?;
        assert_eq!(inspect(&sk, 0.)?["joints"]["身体"]["angle"], 0.);
        Ok(())
    }
    #[test]
    fn invalid() {
        assert!(
            bind(&json!({"a":{"asset":"a","parent":"b"},"b":{"asset":"b","parent":"a"}})).is_err()
        );
        assert!(prepare(
            &book(),
            &json!({"rig":"鱼","tracks":{"未定义":9}}),
            1.,
            &V::Null
        )
        .is_err());
    }
    #[test]
    fn pose_preserves_joint_distances_even_when_clamped() -> Result<()> {
        let mut b = book();
        b["rigs"]["鱼"]["parts"]["头"] = json!({"asset":"face","limits":[-16,16]});
        let sk = prepare(
            &b,
            &json!({
                "rig":"鱼","tracks":{"身体":[[0,-30],[1,30]],"头":[[0,180],[1,-180]]},
                "ik":{"end":"右手","target":[[0,0.31,0.58],[1,99,99]]}
            }),
            1.,
            &V::Null,
        )?;
        for step in 0..=48 {
            let pose = inspect(&sk, step as f64 / 48.)?;
            let joints = &pose["joints"];
            assert!(num(&joints["头"]["local"], 99.).abs() <= 16.);
            for node in arr(&sk["nodes"]) {
                let parent = txt(&node["parent"]);
                if parent.is_empty() {
                    continue;
                }
                let origin = pair(&joints[parent]["pos"])?;
                let tip = pair(&joints[txt(&node["name"])]["pos"])?;
                let length = dist(pair(&node["at"])?);
                assert!((dist((tip.0 - origin.0, tip.1 - origin.1)) - length).abs() < 1e-9);
            }
        }
        Ok(())
    }
    #[test]
    fn reach_and_follow() -> Result<()> {
        let sk = prepare(
            &book(),
            &json!({"rig":"鱼","ik":{"end":"右手","target":[[0,0.31,0.58],[1,9,9]]}}),
            1.,
            &V::Null,
        )?;
        let p = inspect(&sk, 0.)?;
        let j = &p["joints"];
        let h = pair(&j["右手"]["pos"])?;
        let obj = pair(&j["道具"]["pos"])?;
        assert!(dist((h.0 - 0.31, h.1 - 0.58)) < 1e-6);
        assert!((dist((obj.0 - h.0, obj.1 - h.1)) - 0.034).abs() < 1e-6);
        assert_eq!(inspect(&sk, 1.)?["ik"][0]["clamped"], true);
        Ok(())
    }
    #[test]
    fn faces_and_inheritance() -> Result<()> {
        let sk = prepare(
            &book(),
            &json!({"rig":"鱼","tracks":{"身体":10,"头":20},"blink":[0.5],"lip":true,"speaking":[[0.4,0.6]]}),
            3.,
            &json!([[0.3, 0.8]]),
        )?;
        let j = inspect(&sk, 0.5)?;
        assert_eq!(j["joints"]["嘴"]["asset"], "o");
        assert_eq!(j["joints"]["眼睛"]["asset"], "blink");
        assert_eq!(j["joints"]["嘴"]["angle"], 30.);
        assert_eq!(inspect(&sk, 0.7)?["joints"]["嘴"]["asset"], "mouth");
        Ok(())
    }
}
