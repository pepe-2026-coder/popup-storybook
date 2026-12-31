use super::*;
use std::collections::{HashMap, HashSet};

const ROLES: &[(&str, &str)] = &[
    ("writer", "编剧"),
    ("art", "美术"),
    ("voice", "配音"),
    ("listen", "独立听审"),
    ("prepare", "准备检查"),
    ("animate", "动画"),
    ("edit", "剪辑"),
    ("video", "人工看片"),
    ("mix", "混音复核"),
    ("publish", "发布"),
    ("html", "网页导出"),
    ("export", "视频导出"),
];

pub fn validate(input: &V) -> Result<V> {
    let mut b = input.clone();
    for f in [
        "project", "title", "audience", "story", "style", "voice", "delivery", "review",
    ] {
        ensure!(!txt(&b[f]).trim().is_empty(), "请先明确立项信息 {f}");
    }
    label(txt(&b["project"]))?;
    label(txt(&b["title"]))?;
    ensure!(!txt(&b["project"]).starts_with('.'), "项目名不能以点开头");
    ensure!(
        matches!(txt(&b["format"]), "wide" | "tall" | "both"),
        "画幅应为 wide、tall、both"
    );
    ensure!(
        matches!(txt(&b["review"]), "agent" | "human" | "hybrid"),
        "审核方式为 agent、human 或 hybrid"
    );
    ensure!(
        num(&b["minutes"], 0.) > 0. && num(&b["minutes"], 0.) <= 30.,
        "单集时长应在 0 到 30 分钟内"
    );
    ensure!(
        (1..=180).contains(&arr(&b["scenes"]).len()),
        "请列出 1 至 180 幕的提纲和固定幕号"
    );
    let mut seen = HashSet::new();
    for scene in arr(&b["scenes"]) {
        let key = label(txt(&scene["id"]))?;
        ensure!(
            seen.insert(key) && !txt(&scene["label"]).trim().is_empty(),
            "幕号重复或提纲为空"
        );
    }
    ensure!(
        b["team"].is_null() || b["team"].is_object(),
        "team 需为岗位到名单的映射"
    );
    ensure!(
        b["estimates"].is_null() || b["estimates"].is_object(),
        "estimates 用岗位名指定基准秒数"
    );
    ensure!(
        b["exports"].is_null()
            || b["exports"].is_array()
                && arr(&b["exports"])
                    .iter()
                    .all(|x| matches!(txt(x), "html" | "mp4")),
        "可选 exports 为 html、mp4 数组"
    );
    ensure!(
        !(b["format"] == "tall" && arr(&b["exports"]).iter().any(|v| v == "html")),
        "离线网页当前只支持横屏，请与用户核实交付范围"
    );
    for name in ["team", "estimates"] {
        if let Some(obj) = b[name].as_object() {
            for k in obj.keys() {
                ensure!(ROLES.iter().any(|(r, _)| r == k), "未知岗位 {k}");
            }
        }
    }
    for &(role, name) in ROLES {
        if b["team"][role].is_null() {
            b["team"][role] = json!([name]);
        }
        let team = arr(&b["team"][role]);
        ensure!(
            !team.is_empty()
                && team
                    .iter()
                    .all(|v| !txt(v).trim().is_empty() && txt(v).trim() == txt(v))
                && team.iter().map(txt).collect::<HashSet<_>>().len() == team.len(),
            "请列出 {role} 的执行者"
        );
        if !b["estimates"][role].is_null() {
            ensure!(
                (1..=604800).contains(&n(&b["estimates"][role])),
                "{role} 基准时长按秒填写"
            );
        }
    }
    for reviewer in arr(&b["team"]["listen"]) {
        ensure!(
            !arr(&b["team"]["voice"]).contains(reviewer)
                && !arr(&b["team"]["edit"]).contains(reviewer),
            "听审和配音、剪辑需要独立人员"
        );
    }
    Ok(b)
}

pub fn tasks(b: &V) -> V {
    let mut all = vec![];
    let mut add = |role: &str, scene: &str, deps: Vec<String>| {
        let id = key(role, scene);
        all.push(json!({"id":id,"scene":scene,"role":role,"deps":deps,
          "status":"waiting","rev":1,"assignee":"","attempts":0,"spentSec":0,"attemptSec":0,
          "reason":"","checkpoint":"","output":"","estimateSec":b["estimates"][role]}));
        id
    };
    let mut artwork = vec![];
    for s in arr(&b["scenes"]) {
        let id = txt(&s["id"]);
        let w = add("writer", id, vec![]);
        let v = add("voice", id, vec![w.clone()]);
        add("listen", id, vec![v]);
        artwork.push(add("art", id, vec![w]));
    }
    let gate = add("prepare", "", artwork);
    let mut cut = vec![];
    for s in arr(&b["scenes"]) {
        let id = txt(&s["id"]);
        let a = add("animate", id, vec![gate.clone()]);
        let e = add("edit", id, vec![a, key("listen", id)]);
        cut.push(if yes(&b["humanVideoReview"]) {
            add("video", id, vec![e])
        } else {
            e
        });
    }
    let mix = add("mix", "", cut);
    let publish = add("publish", "", vec![mix]);
    for (item, role) in [("html", "html"), ("mp4", "export")] {
        if arr(&b["exports"]).iter().any(|v| v == item) {
            add(role, "", vec![publish.clone()]);
        }
    }
    V::Array(all)
}

// Assign hypothetical lanes for blocked work without actually dispatching it.
pub fn scheduled(s: &V) -> Vec<V> {
    let mut jobs = arr(&s["tasks"]).to_vec();
    let mut capacity = HashMap::<String, u64>::new();
    for t in &jobs {
        if matches!(txt(&t["status"]), "running" | "assigned") {
            *capacity.entry(txt(&t["assignee"]).into()).or_default() += n(&t["estimateSec"]).max(1);
        }
    }
    for t in &mut jobs {
        if !matches!(txt(&t["status"]), "waiting" | "ready") {
            continue;
        }
        let team = arr(&s["brief"]["team"][txt(&t["role"])]);
        if let Some(name) = team.iter().min_by_key(|x| {
            (
                x != &&t["preferred"],
                capacity.get(txt(x)).copied().unwrap_or(0),
            )
        }) {
            t["assignee"] = name.clone();
            *capacity.entry(txt(name).into()).or_default() += n(&t["estimateSec"]).max(1);
        }
    }
    jobs
}

// Stable, least-loaded assignment. Returning to the original worker preserves
// continuity; a deliberate release or expired lease makes the task transferable.
pub fn dispatch(s: &mut V, at: u64) {
    debug_assert_ne!(s["status"], "proposed");
    let mut done = HashSet::new();
    let mut load = HashMap::<String, u64>::new();
    for task in arr(&s["tasks"]) {
        if task["status"] == "done" {
            done.insert(txt(&task["id"]).to_string());
        }
        if matches!(txt(&task["status"]), "assigned" | "running") {
            *load.entry(txt(&task["assignee"]).to_owned()).or_default() +=
                n(&task["estimateSec"]).max(1);
        }
    }
    let team = s["brief"]["team"].clone();
    for t in s["tasks"].as_array_mut().unwrap() {
        if t["status"] != "waiting" && t["status"] != "ready" {
            continue;
        }
        if !arr(&t["deps"]).iter().all(|x| done.contains(txt(x))) {
            continue;
        }
        if t["status"] == "waiting" {
            t["readyAt"] = json!(at);
            t["status"] = json!("ready");
            bump(t);
        }
        if yes(&t["released"]) {
            continue;
        }
        let role = txt(&t["role"]);
        let names = arr(&team[role]);
        let preferred = &t["preferred"];
        if let Some(name) = names.iter().find(|x| x == &preferred).or_else(|| {
            names
                .iter()
                .min_by_key(|x| load.get(txt(x)).copied().unwrap_or(0))
        }) {
            *load.entry(txt(name).to_owned()).or_default() += n(&t["estimateSec"]).max(1);
            t["assignee"] = name.clone();
            t["status"] = json!("assigned");
            bump(t);
        }
    }
    if s["status"] != "proposed" {
        if done.len() == arr(&s["tasks"]).len() && !done.is_empty() {
            if s["status"] != "complete" {
                s["finishedAt"] = json!(at);
            }
            s["status"] = json!("complete");
        } else {
            s["status"] = json!("active");
            s["finishedAt"] = V::Null;
        }
    }
}
