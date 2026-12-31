use super::*;
type P = (f64, f64);
/// Actors that touch share a paper plane. Camera tracks are resolved separately
/// for the spread and the upright trail. All offsets are in target-height units.
fn origin(v: &V, s: &V, t: f64) -> (f64, f64, f64, f64, f64) {
    let get = |k: &str, d| val(&v[k], d, t, s);
    let sign = if yes(&v["flip"]) { -1. } else { 1. };
    (
        get("x", 0.),
        get("y", 0.),
        get("h", 1.),
        sign,
        get("lean", 0.).to_radians(),
    )
}
fn goal(path: &V, items: &[V], s: &V, t: f64, allow_joint: bool) -> Result<P> {
    let keys = arr(path);
    let u = t / math(s, "_seconds", 1.);
    ensure!(!keys.is_empty(), "接触轨迹为空");
    let eval = |key: &V| -> Result<P> {
        let target = items
            .iter()
            .find(|i| i["role"] == key[1] && key[1].is_string())
            .context("接触对象不存在，请检查 role")?;
        let (cx, cy, h, sign, rad) = origin(target, s, t);
        let (mut x, mut y) = (num(&key[3], 0.), num(&key[4], 0.));
        if let Some(name) = key[2].as_str().filter(|v| !v.is_empty()) {
            ensure!(allow_joint, "IK 的接触目标需为实体锚点");
            let pose = rig::inspect(&target["skeleton"], u.clamp(0., 1.))?;
            let p = &pose["joints"][name]["pos"];
            ensure!(p.is_array(), "目标关节 {name} 不存在");
            x += num(&p[0], 0.);
            y += num(&p[1], 0.);
        }
        let (sn, cs) = rad.sin_cos();
        Ok((
            cx + h * (x * cs * sign + y * sn),
            cy + h * (y * cs - x * sign * sn),
        ))
    };
    let mut last = -1.;
    for k in keys {
        let tick = num(&k[0], -1.);
        ensure!(
            (0.0..=1.).contains(&tick) && tick > last && k[1].is_string(),
            "接触关键帧 [进度,对象名,关节名,x,y] 按时间递增"
        );
        last = tick;
    }
    let right = keys.partition_point(|k| num(&k[0], 0.) < u);
    if right == 0 {
        return eval(&keys[0]);
    }
    if right == keys.len() {
        return eval(&keys[right - 1]);
    }
    let (a, z) = (&keys[right - 1], &keys[right]);
    let (l, r) = (eval(a)?, eval(z)?);
    let f = ease((u - num(&a[0], 0.)) / (num(&z[0], 1.) - num(&a[0], 0.)));
    Ok((l.0 + (r.0 - l.0) * f, l.1 + (r.1 - l.1) * f))
}
pub fn resolve<'a>(items: &'a [V], s: &V, t: f64) -> Result<std::borrow::Cow<'a, [V]>> {
    use std::borrow::Cow;
    if !items.iter().any(|v| {
        v["attach"].is_array()
            || v["pin"].is_array()
            || many(&v["skeleton"]["ik"])
                .iter()
                .any(|k| k["reach"].is_array() || k.get("grip").is_some())
    }) {
        return Ok(Cow::Borrowed(items));
    }
    let mut rows = items.to_vec();
    for row in &mut rows {
        if let Some(path) = row.get("pin") {
            let (x, y) = goal(path, items, s, t, false)?;
            let (_, _, h, sign, _) = origin(row, s, t);
            row["x"] = json!(x - sign * h * num(&row["anchor"][0], 0.));
            row["y"] = json!(y - h * num(&row["anchor"][1], 0.));
        }
    }
    let pinned = rows.clone();
    for row in &mut rows {
        if !row["skeleton"]["ik"].is_array() {
            continue;
        }
        let (x, y, h, sign, rad) = origin(row, s, t);
        let (sn, cs) = rad.sin_cos();
        for chain in row["skeleton"]["ik"].as_array_mut().unwrap() {
            let target = if let Some(g) = chain.get("grip") {
                let progress = t / math(s, "_seconds", 1.).max(1e-8);
                let role = txt(&g["role"]);
                let point = txt(&g["point"]);
                let mut found = pinned.iter().filter(|p| {
                    p["role"] == role
                        && progress >= math(p, "from", 0.)
                        && progress < math(p, "to", 1. + 1e-8)
                });
                if rig::grip_weight(g, progress)? == 0. {
                    continue;
                }
                let prop = found
                    .next()
                    .with_context(|| format!("握持对象 {role} 未在场"))?;
                ensure!(
                    found.next().is_none()
                        && prop["attach"].is_null()
                        && prop["skeleton"].is_null(),
                    "握持目标须为唯一的独立道具，不能循环跟随"
                );
                let a = &prop["anchors"][point];
                ensure!(
                    arr(a).len() == 2 && arr(a).iter().all(V::is_number),
                    "道具 {role} 缺少有效握点 {point}"
                );
                let (cx, cy, scale, dir, angle) = origin(prop, s, t);
                let (sin, cos) = angle.sin_cos();
                let u = num(&a[0], 0.) * dir;
                let v = num(&a[1], 0.);
                Some((
                    cx + scale * (u * cos + v * sin),
                    cy + scale * (v * cos - u * sin),
                ))
            } else if let Some(path) = chain.get("reach") {
                Some(goal(path, &pinned, s, t, false)?)
            } else {
                None
            };
            if let Some(p) = target {
                ensure!(h.abs() > 1e-8, "握持角色高度为零");
                let (dx, dy) = ((p.0 - x) / h, (p.1 - y) / h);
                chain["target"] = json!([(dx * cs - dy * sn) * sign, dy * cs + dx * sn]);
            }
        }
    }
    let mut changes = vec![];
    for (i, v) in rows.iter().enumerate() {
        if let Some(path) = v.get("attach") {
            let (x, y) = goal(path, &rows, s, t, true)?;
            changes.push((i, x, y))
        }
    }
    for (i, x, y) in changes {
        rows[i]["x"] = json!(x);
        rows[i]["y"] = json!(y);
    }
    Ok(Cow::Owned(rows))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grip_is_timed_and_art_is_replaceable() -> Result<()> {
        let mut b = json!({"rigs":{"rabbit":{"parts":{"身体":{"asset":"coat","stack":12},"右上臂":{"asset":"upper","stack":37},"右前臂":"lower","右手":"paw"}}}});
        let a = json!({"rig":"rabbit","nodeStacks":{"右手":60},"ik":[{"end":"右手","grip":{"role":"bowl","point":"rim","from":0.2,"to":0.8,"fade":0.1},"wrist":0}]});
        let s = json!({"_seconds":4});
        for len in [-0.18, -0.2] {
            b["rigs"]["rabbit"]["parts"]["右前臂"] = json!({"asset":"lower","at":[0,len]});
            let sk = rig::prepare(&b, &a, 4., &V::Null)?;
            let rows = json!([{"h":2,"skeleton":sk,"stack":10},{"role":"bowl","x":0.48,"h":1,"y":1.16,"anchors":{"rim":[0.14,0]}}]);
            let pose = |u: f64| -> Result<V> {
                let r = resolve(arr(&rows), &s, u * 4.)?;
                rig::inspect(&r[0]["skeleton"], u)
            };
            let rest = pose(0.)?;
            assert_eq!(rest["joints"], pose(1.)?["joints"]);
            assert_eq!(rest["joints"], pose(0.2)?["joints"]);
            assert_eq!(rest["joints"], pose(0.8)?["joints"]);
            assert!((num(&pose(0.25)?["ik"][0]["weight"], 0.) - 0.5).abs() < 1e-8);
            let grip = pose(0.5)?;
            assert!((num(&grip["joints"]["右手"]["pos"][0], 0.) - 0.31).abs() < 1e-7);
            assert_eq!(grip["ik"][0]["clamped"], false);
            let layers = rig::expand(&rows[0], &s, 0.)?;
            for (asset, depth) in [("coat", 12), ("upper", 37), ("paw", 60), ("lower", 10)] {
                assert_eq!(
                    math(
                        layers.iter().find(|l| l["asset"] == asset).unwrap(),
                        "stack",
                        0.
                    ),
                    depth as f64
                );
            }
            assert!(resolve(&arr(&rows)[..1], &s, 2.).is_err());
        }
        Ok(())
    }
    #[test]
    fn fit_rim() -> Result<()> {
        let rows = json!([{"role":"basket","x":2,"y":1,"h":2},{"role":"boat","attach":[[0,"basket","",0,1],[1,"basket","",0,0.25]]}]);
        let table = resolve(arr(&rows), &json!({"_seconds":4}), 2.)?;
        assert_eq!(table[1]["x"], 2.);
        assert_eq!(table[1]["y"], 2.25);
        Ok(())
    }
}
