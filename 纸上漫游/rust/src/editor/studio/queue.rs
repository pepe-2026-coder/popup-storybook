use super::*;
use std::collections::HashSet;
fn pause(t: &mut V, at: u64) {
    let elapsed = live(t, at);
    add(&mut t["spentSec"], elapsed);
    add(&mut t["attemptSec"], elapsed);
    if yes(&t["redo"]) {
        add(&mut t["reworkSec"], elapsed);
    }
    t["startedAt"] = V::Null;
    t["leaseUntil"] = V::Null;
}
fn release(t: &mut V, at: u64) {
    pause(t, at);
    t["released"] = json!(true);
    t["assignee"] = json!("");
    t["status"] = json!("ready");
    bump(t);
}
pub fn expire(s: &mut V, at: u64) {
    let mut expired = vec![];
    for t in s["tasks"].as_array_mut().unwrap() {
        if t["status"] == "running" && n(&t["leaseUntil"]) <= at {
            expired.push((t["id"].clone(), t["assignee"].clone()));
            release(t, at);
        }
    }
    for (id, name) in expired {
        event(
            s,
            at,
            "release",
            txt(&id),
            txt(&name),
            "领取超时，已保留交接记录",
        );
    }
}
pub fn done(t: &mut V, at: u64, output: &str) {
    pause(t, at);
    if n(&t["attemptSec"]) > 0 {
        t["actualSec"] = t["attemptSec"].clone();
    }
    t["status"] = json!("done");
    t["finishedAt"] = json!(at);
    t["output"] = json!(output);
    bump(t);
}
pub fn reopen(s: &mut V, id: &str, at: u64, who: &str, why: &str) {
    // Tasks are stored in topological order. Only descend through dependencies.
    let mut affected = HashSet::<String>::from([id.into()]);
    for t in s["tasks"].as_array_mut().unwrap() {
        let direct = t["id"] == id;
        if !direct && !arr(&t["deps"]).iter().any(|d| affected.contains(txt(d))) {
            continue;
        }
        affected.insert(txt(&t["id"]).into());
        if t["status"] == "waiting" && !direct {
            continue;
        }
        let worked = matches!(txt(&t["status"]), "running" | "done") || n(&t["attemptSec"]) > 0;
        pause(t, at);
        if worked || direct {
            t["redo"] = json!(true);
        }
        if !txt(&t["assignee"]).is_empty() {
            t["preferred"] = t["assignee"].clone();
        }
        if !txt(&t["output"]).is_empty() {
            t["previousOutput"] = t["output"].clone();
        }
        t["status"] = json!("waiting");
        t["attemptSec"] = json!(0);
        t["assignee"] = json!("");
        t["released"] = json!(false);
        t["finishedAt"] = V::Null;
        t["stamp"] = V::Null;
        if t["role"] == "listen" {
            t["reviewedBy"] = V::Null;
        }
        t["output"] = json!("");
        t["reason"] = if direct {
            json!(why)
        } else {
            json!(format!("{id} 返工，{why}"))
        };
        bump(t);
    }
    s["proof"] = V::Null;
    s["book"] = V::Null;
    add(&mut s["reworks"], 1);
    event(s, at, "return", id, who, why);
    plan::dispatch(s, at);
}
// Adding real dialogue to a previously silent slot schedules its first
// recording. Preserve the original event and annotate its classification.
pub fn classify(s: &mut V) {
    let mut exempt = HashSet::new();
    let mut unperformed = HashSet::new();
    let mut count = 0u64;
    for e in s["events"].as_array_mut().unwrap() {
        let id = txt(&e["task"]).to_owned();
        if !id.starts_with("voice:") {
            continue;
        }
        if e["op"] == "verified" {
            if e["note"] == "无台词，免录" {
                exempt.insert(id);
            } else {
                exempt.remove(&id);
            }
        } else if e["op"] == "return" {
            let silent = exempt.remove(&id);
            if silent && e["who"] == "编辑器" && e["note"] == "音轨或台词已变化，重新听审"
            {
                if e["classification"] != "firstRecording" {
                    count += 1;
                    e["classification"] = json!("firstRecording");
                    unperformed.insert(id.replacen("voice:", "listen:", 1));
                    unperformed.insert(id);
                }
            }
        }
    }
    if count == 0 {
        return;
    }
    s["reworks"] = json!(n(&s["reworks"]).saturating_sub(count));
    for t in s["tasks"].as_array_mut().unwrap() {
        if unperformed.contains(txt(&t["id"]))
            && n(&t["attempts"]) == 0
            && txt(&t["reason"]).contains("音轨或台词已变化")
        {
            t["redo"] = json!(false);
            t["reason"] = json!("");
            bump(t);
        }
    }
}
fn tokens(t: &mut V, a: &V) -> Result<()> {
    if a["inputTokens"].is_null() && a["outputTokens"].is_null() {
        return Ok(());
    }
    for (k, r) in [
        ("inputTokens", "reworkInputTokens"),
        ("outputTokens", "reworkOutputTokens"),
    ] {
        let value = a[k]
            .as_u64()
            .context("请成对填写本次增量 inputTokens 和 outputTokens，均为非负整数")?;
        add(&mut t[k], value);
        if yes(&t["redo"]) {
            add(&mut t[r], value);
        }
    }
    add(&mut t["tokenReports"], 1);
    Ok(())
}
fn manual(t: &V) -> bool {
    matches!(
        txt(&t["role"]),
        "writer" | "art" | "animate" | "edit" | "mix"
    )
}
pub fn apply(s: &mut V, a: &V, at: u64) -> Result<Option<String>> {
    let op = txt(&a["op"]);
    let who = actor(a)?;
    let requested = txt(&a["task"]);
    let team = s["brief"]["team"].clone();
    let eligible = |t: &V| arr(&team[txt(&t["role"])]).iter().any(|v| v == who);
    let jobs = arr(&s["tasks"]);
    if op == "take" || op == "recover" {
        ensure!(
            !jobs
                .iter()
                .any(|t| t["status"] == "running" && t["assignee"] == who),
            "已有在办任务，请先查看进度、交接或交稿"
        );
    }
    let i = if op == "take" && requested.is_empty() {
        jobs.iter()
            .position(|t| t["status"] == "assigned" && t["assignee"] == who)
            .or_else(|| {
                jobs.iter()
                    .position(|t| t["status"] == "ready" && eligible(t))
            })
    } else {
        jobs.iter().position(|t| t["id"] == requested)
    }
    .context("无可领取任务或任务号无效")?;
    let id = txt(&jobs[i]["id"]).to_string();
    let proof = s["proof"].is_string();
    let t = &mut s["tasks"][i];
    if op != "take" || !a["rev"].is_null() {
        ensure!(a["rev"] == t["rev"], "任务已更新，请刷新版本 rev");
    }
    if op == "usage" {
        ensure!(
            matches!(txt(&t["status"]), "running" | "done") && t["assignee"] == who,
            "用量应由当前执行人补报"
        );
        ensure!(
            a["inputTokens"].is_u64() && a["outputTokens"].is_u64(),
            "需同时上报输入和输出增量"
        );
        tokens(t, a)?;
        bump(t);
        event(s, at, op, &id, who, "补报本次模型用量");
        return Ok(None);
    }
    if op == "return" {
        ensure!(
            manual(t) && matches!(txt(&t["status"]), "running" | "done"),
            "此工序请从听审或看片入口驳回"
        );
        reopen(s, &id, at, who, note(a)?);
        return Ok(None);
    }
    let mut message = txt(&a["note"]);
    if matches!(op, "take" | "recover") {
        ensure!(eligible(t), "执行人未列入本岗位");
        if op == "recover" {
            note(a)?;
            ensure!(
                matches!(txt(&t["status"]), "running" | "assigned"),
                "仅可接管在办或已分配的任务"
            );
            pause(t, at);
        } else {
            ensure!(
                t["status"] == "ready" || t["status"] == "assigned" && t["assignee"] == who,
                "任务尚未开放、已有执行人或已完成"
            );
        }
        t["assignee"] = json!(who);
        t["status"] = json!("running");
        t["released"] = json!(false);
        t["startedAt"] = json!(at);
        t["leaseUntil"] = json!(at + 1800);
        add(&mut t["attempts"], 1);
        bump(t);
    } else {
        ensure!(
            t["status"] == "running" && t["assignee"] == who,
            "仅当前领取人可交稿或更新进度"
        );
        tokens(t, a)?;
        match op {
            "progress" | "release" => {
                t["checkpoint"] = json!(note(a)?);
                if op == "release" {
                    release(t, at)
                } else {
                    t["leaseUntil"] = json!(at + 1800);
                    bump(t)
                }
            }
            "submit" => {
                ensure!(
                    manual(t),
                    "须由编辑器核实录音、签收、审核或产物，不能手工报完工"
                );
                ensure!(
                    t["role"] != "mix" || proof,
                    "请先对当前完整分镜执行 proof --mix 并审看、试听"
                );
                message = txt(&a["output"]).trim();
                ensure!(!message.is_empty(), "请提供交付结果 output");
                done(t, at, message);
            }
            _ => bail!("无此制片操作 {op}"),
        }
    }
    event(s, at, op, &id, who, message);
    Ok(matches!(op, "take" | "recover").then_some(id))
}
