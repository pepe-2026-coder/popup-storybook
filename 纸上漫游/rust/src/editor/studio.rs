//! A project ledger shared by CLI, MCP and the local board. Transactions are
//! short and locked across processes. Jobs and model calls run outside it.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};
mod evidence;
mod plan;
mod queue;

pub const FILE: &str = "制片/plan.json";
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn n(v: &V) -> u64 {
    v.as_u64().unwrap_or(0)
}
fn add(v: &mut V, inc: u64) {
    *v = json!(n(v).saturating_add(inc));
}
fn bump(t: &mut V) {
    add(&mut t["rev"], 1)
}
fn key(role: &str, scene: &str) -> String {
    if scene.is_empty() {
        role.into()
    } else {
        format!("{role}:{scene}")
    }
}
fn task<'a>(s: &'a V, id: &str) -> &'a V {
    arr(&s["tasks"])
        .iter()
        .find(|t| t["id"] == id)
        .unwrap_or(&V::Null)
}
fn event(s: &mut V, at: u64, op: &str, id: &str, who: &str, note: &str) {
    s["events"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at":at,"op":op,"task":id,"who":who,"note":note}));
}
fn actor(a: &V) -> Result<&str> {
    let name = txt(&a["who"]).trim();
    ensure!(!name.is_empty(), "请填写执行人 who");
    Ok(name)
}
fn note(a: &V) -> Result<&str> {
    let v = txt(&a["note"]).trim();
    ensure!(!v.is_empty(), "请填写具体意见或交接说明 note");
    Ok(v)
}
fn live(t: &V, at: u64) -> u64 {
    if t["status"] == "running" {
        at.saturating_sub(n(&t["startedAt"]))
            .min(n(&t["leaseUntil"]).saturating_sub(n(&t["startedAt"])))
    } else {
        0
    }
}
fn view(mut s: V, at: u64) -> V {
    let mut stats = json!({"total":arr(&s["tasks"]).len(),"done":0,"running":0,"assigned":0,"ready":0,"waiting":0,
        "reworks":n(&s["reworks"]),"workSec":0,"reworkSec":0,"tokenReports":0,"inputTokens":null,"outputTokens":null,
        "reworkInputTokens":null,"reworkOutputTokens":null,
        "wallSec":s["confirmedAt"].as_u64().map(|start|s["finishedAt"].as_u64().unwrap_or(at).saturating_sub(start)).unwrap_or(0)});
    s["forecast"] = if s["status"] == "proposed" {
        json!({"remainingSec":null,"finishAt":null,"samples":0,"unknown":[],"critical":[],"basis":"确认后开始预测"})
    } else {
        forecast::estimate(&plan::scheduled(&s), at)
    };
    for t in s["tasks"].as_array_mut().unwrap() {
        let dt = live(t, at);
        add(&mut t["spentSec"], dt);
        if yes(&t["redo"]) {
            add(&mut t["reworkSec"], dt);
        }
        add(&mut stats[txt(&t["status"])], 1);
        add(&mut stats["workSec"], n(&t["spentSec"]));
        for f in [
            "reworkSec",
            "tokenReports",
            "inputTokens",
            "outputTokens",
            "reworkInputTokens",
            "reworkOutputTokens",
        ] {
            if t[f].is_u64() {
                add(&mut stats[f], n(&t[f]));
            }
        }
    }
    s["stats"] = stats;
    s["resources"] = meter::summary(txt(&s["project"]), s["confirmedAt"].as_u64().unwrap_or(at));
    s.as_object_mut().unwrap().remove("item");
    if let Some(ev) = s["events"].as_array_mut() {
        if ev.len() > 100 {
            ev.drain(..ev.len() - 100);
        }
    }
    s
}
pub fn existing(id: &str) -> Result<Option<V>> {
    let name = path(id)?.join(FILE);
    if name.is_file() {
        Ok(Some(get(&name)?))
    } else {
        Ok(None)
    }
}
pub fn show(id: &str) -> Result<V> {
    call(&json!({"op":"show","project":id}))
}
pub fn call(a: &V) -> Result<V> {
    transaction(a, None)
}
pub fn board(id: &str) -> Result<(V, V)> {
    let mut frame = V::Null;
    let summary = transaction(&json!({"op":"show","project":id}), Some(&mut frame))?;
    Ok((summary, frame))
}
fn transaction(a: &V, frame: Option<&mut V>) -> Result<V> {
    let op = txt(&a["op"]);
    if op == "probe" {
        return Ok(meter::probe());
    }
    let id = if op == "plan" {
        txt(&a["brief"]["project"])
    } else {
        txt(&a["project"])
    };
    let dir = path(id)?;
    let file = dir.join(FILE);
    if op == "plan" {
        plan::validate(&a["brief"])?;
        fs::create_dir_all(file.parent().unwrap())?;
    } else {
        ensure!(file.is_file(), "工程 {id} 尚无制片方案");
    }
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(file.with_extension("lock"))?;
    guard.lock()?;
    let mut s = existing(id)?.unwrap_or(V::Null);
    ensure!(
        s.is_null() || s["project"] == id && s["tasks"].is_array() && s["events"].is_array(),
        "制片记录不完整或工程名不匹配"
    );
    let before = s.clone();
    let at = now();
    let mut claimed = None;
    if op == "plan" {
        ensure!(
            s.is_null() || s["status"] == "proposed" && s["revision"] == a["revision"],
            "只能凭当前版本修改尚未确认的方案"
        );
        let b = plan::validate(&a["brief"])?;
        let old_events = s["events"].take();
        let rev = n(&s["revision"]) + 1;
        s = json!({"project":id,"title":b["title"],"status":"proposed","revision":rev,"brief":b,
            "tasks":[],"events":if old_events.is_array(){old_events}else{json!([])},"createdAt":at});
        event(
            &mut s,
            at,
            "plan",
            "",
            a["who"].as_str().unwrap_or("导演"),
            &format!("提交第 {rev} 版方案，等待用户确认"),
        );
    } else if op == "confirm" {
        ensure!(
            s["status"] == "proposed" && s["revision"] == a["revision"],
            "方案已更新或已确认，请刷新"
        );
        let who = actor(a)?;
        let msg = note(a)?;
        s["status"] = json!("active");
        s["confirmedAt"] = json!(at);
        s["confirmedBy"] = json!(who);
        s["tasks"] = plan::tasks(&s["brief"]);
        event(&mut s, at, op, "", who, msg);
        plan::dispatch(&mut s, at);
    } else if s["status"] == "proposed" {
        ensure!(op == "show", "请用户确认方案后再开工");
    } else {
        queue::expire(&mut s, at);
        if op == "bind" {
            evidence::bind(&mut s, &a["item"], at)?;
        }
        let snapshot = evidence::sync(&mut s, at)?;
        queue::classify(&mut s);
        if let Some(frame) = frame {
            *frame = snapshot;
        }
        if !matches!(op, "show" | "bind") {
            claimed = queue::apply(&mut s, a, at)?;
            plan::dispatch(&mut s, at);
            if op == "submit" {
                evidence::sync(&mut s, at)?;
            }
        }
    }
    if s != before {
        save(&file, &serde_json::to_vec(&s)?)?;
    }
    drop(guard);
    if let Some(key) = claimed {
        s["claimed"] = task(&s, &key).clone();
    }
    Ok(view(s, at))
}
pub use evidence::{begin, exported, finish, guard, record};
