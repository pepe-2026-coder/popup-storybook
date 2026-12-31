//! Only native editor operations can advance evidence-backed stages.
use super::*;
use std::collections::HashMap;
#[cfg(test)]
mod tests;

pub fn guard(id: &str) -> Result<()> {
    if let Some(s) = existing(id)? {
        ensure!(s["status"] != "proposed", "请用户确认制作方案后再开工");
    }
    Ok(())
}
pub fn bind(s: &mut V, item: &V, at: u64) -> Result<()> {
    let (b, _) = crew::resolve(item)?;
    let brief = &s["brief"];
    ensure!(
        b["id"] == s["project"] && b["title"] == s["title"] && b["master"].is_null(),
        "分镜与工程、片名不符，或属于旧时间轴"
    );
    ensure!(
        arr(&b["scenes"])
            .iter()
            .map(|v| &v["id"])
            .eq(arr(&brief["scenes"]).iter().map(|v| &v["id"])),
        "全稿的幕号和顺序须与已确认方案一致"
    );
    let wide = if item["scenes"].is_array() {
        yes(&item["wideOnly"])
    } else {
        yes(&b["wideOnly"])
    };
    ensure!(
        wide == (brief["format"] == "wide"),
        "请按已确认画幅设置 wideOnly"
    );
    let video = if item["scenes"].is_array() {
        yes(&item["humanVideoReview"])
    } else {
        yes(&b["humanVideoReview"])
    };
    ensure!(
        video == yes(&brief["humanVideoReview"]),
        "请按已确认要求设置 humanVideoReview"
    );
    if &s["item"] != item {
        s["item"] = item.clone();
        event(
            s,
            at,
            "bind",
            "",
            "导演",
            "更新完整分镜，重新核对录音和签收依据",
        );
    }
    Ok(())
}
pub fn record(b: &V) -> Result<()> {
    let id = txt(&b["id"]);
    let Some(s) = existing(id)? else {
        return Ok(());
    };
    ensure!(s["status"] != "proposed", "请用户确认制作方案后再录音");
    ensure!(
        !s["item"].is_null(),
        "请先用 studio bind 登记分镜，再分批录音"
    );
    let (full, _) = crew::resolve(&s["item"])?;
    for row in arr(&b["scenes"]) {
        if yes(&row["silent"]) || row["audio"].is_string() {
            continue;
        }
        let scene = txt(&row["id"]);
        ensure!(
            task(&s, &key("writer", scene))["status"] == "done",
            "{scene} 还未完成编剧交稿"
        );
        let source = arr(&full["scenes"])
            .iter()
            .find(|v| v["id"] == scene)
            .context("未登记的幕号")?;
        ensure!(
            !yes(&source["silent"]) && compose::speech(&full, source)? == compose::speech(b, row)?,
            "{scene} 录音内容有变，请更新登记的全稿"
        );
    }
    Ok(())
}
fn mark(s: &mut V, i: usize, at: u64, stamp: &V, output: &str) {
    let t = &mut s["tasks"][i];
    if t["status"] == "done" {
        return;
    }
    let id = t["id"].clone();
    t["stamp"] = stamp.clone();
    t["rejectedStamp"] = V::Null;
    queue::done(t, at, output);
    event(s, at, "verified", txt(&id), "编辑器", output);
}
fn recalled(s: &mut V, i: usize, at: u64, stamp: &V, why: &str) {
    if &s["tasks"][i]["rejectedStamp"] == stamp {
        return;
    }
    let id = s["tasks"][i]["id"].clone();
    s["tasks"][i]["rejectedStamp"] = stamp.clone();
    queue::reopen(s, txt(&id), at, "审核", why);
}
pub fn sync(s: &mut V, at: u64) -> Result<V> {
    if s["item"].is_null() {
        return Ok(V::Null);
    }
    let snapshot = crew::dashboard(&s["item"])?;
    ensure!(snapshot["project"] == s["project"], "分镜工程已变化");
    reconcile(s, &snapshot, at)?;
    Ok(snapshot)
}
fn reconcile(s: &mut V, snapshot: &V, at: u64) -> Result<()> {
    let map = arr(&s["tasks"])
        .iter()
        .enumerate()
        .map(|(i, t)| (txt(&t["id"]).to_owned(), i))
        .collect::<HashMap<_, _>>();
    let prep = map["prepare"];
    let passed = snapshot["review"] == "accepted";
    let signature = &snapshot["approvalStamp"];
    if s["tasks"][prep]["status"] == "done" && (!passed || s["tasks"][prep]["stamp"] != *signature)
    {
        queue::reopen(s, "prepare", at, "编辑器", "全片签收已变化，须复核准备图");
    }
    if passed && s["tasks"][prep]["status"] != "waiting" {
        mark(s, prep, at, signature, "已核对准备检查签收单");
    }
    for row in arr(&snapshot["rows"]) {
        let scene = txt(&row["id"]);
        let pos = |role: &str| {
            map.get(&key(role, scene))
                .copied()
                .context("当前稿件幕号已变，请重新核对提案")
        };
        if s["tasks"][pos("writer")?]["status"] != "done" {
            continue;
        }
        let v = pos("voice")?;
        let l = pos("listen")?;
        let silent = row["state"] == "silent";
        let stamp = if silent {
            json!("silent")
        } else {
            row["audioStamp"].clone()
        };
        let ready = silent || row["state"] == "ready" && stamp.is_string();
        let approved = silent
            || row["listening"] == "passed"
                && (s["brief"]["review"] != "human" || yes(&row["byHand"]));
        if row["listening"] == "rejected" {
            let why = format!("配音退回，{} {}", txt(&row["rhythm"]), txt(&row["quality"]));
            recalled(s, v, at, &stamp, &why);
        } else {
            if s["tasks"][v]["status"] == "done" && (!ready || s["tasks"][v]["stamp"] != stamp) {
                queue::reopen(
                    s,
                    &key("voice", scene),
                    at,
                    "编辑器",
                    "音轨或台词已变化，重新听审",
                );
            }
            if ready {
                mark(
                    s,
                    v,
                    at,
                    &stamp,
                    if silent {
                        "无台词，免录"
                    } else {
                        "已核实录音"
                    },
                );
                if approved {
                    let result = if silent {
                        "静默幕，无需听审".to_owned()
                    } else {
                        format!("实听通过，{}", txt(&row["reviewer"]))
                    };
                    mark(s, l, at, &stamp, &result);
                    // An independent reviewer may have covered for the assignee.
                    // Reconcile existing receipts too, without reopening finished work.
                    let listen = &mut s["tasks"][l];
                    listen["reviewedBy"] = if silent {
                        V::Null
                    } else {
                        row["reviewer"].clone()
                    };
                    listen["output"] = json!(result);
                } else if s["tasks"][l]["status"] == "done" {
                    queue::reopen(
                        s,
                        &key("listen", scene),
                        at,
                        "编辑器",
                        "听审单失效，请重新实听",
                    );
                }
            }
        }
        let e = pos("edit")?;
        let video = &row["videoStamp"];
        if row["video"] == "rejected" {
            recalled(
                s,
                e,
                at,
                video,
                &format!("视频退回，{}", txt(&row["videoNote"])),
            );
        }
        if yes(&s["brief"]["humanVideoReview"]) {
            let p = pos("video")?;
            if s["tasks"][p]["status"] == "done"
                && (row["video"] != "passed" || s["tasks"][p]["stamp"] != *video)
            {
                queue::reopen(s, &key("video", scene), at, "编辑器", "请复查新视频");
            }
            if row["video"] == "passed" && s["tasks"][e]["status"] == "done" {
                mark(s, p, at, video, "人工看片通过");
            }
        }
    }
    plan::dispatch(s, at);
    Ok(())
}

// A generation ticket prevents long-running renders from completing a task
// retired by another process in the meantime.
pub fn begin(b: &V, role: &str) -> Result<Option<u64>> {
    let id = txt(&b["id"]);
    let Some(s) = existing(id)? else {
        return Ok(None);
    };
    ensure!(s["status"] != "proposed", "请用户确认制作方案后再开工");
    ensure!(
        !s["item"].is_null() && story(&s["item"], false)? == *b,
        "请先用 studio bind 登记正在制作的当前完整分镜"
    );
    let current = show(id)?;
    let t = task(&current, role);
    ensure!(
        matches!(txt(&t["status"]), "assigned" | "ready" | "running" | "done"),
        "制片计划中 {role} 的前置任务尚未完成"
    );
    Ok(Some(n(&t["rev"])))
}
fn write_fact(
    id: &str,
    role: &str,
    rev: Option<u64>,
    output: &str,
    book: Option<&str>,
) -> Result<()> {
    let file = path(id)?.join(FILE);
    let guard = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(file.with_extension("lock"))?;
    guard.lock()?;
    let mut s = get(&file)?;
    let at = now();
    sync(&mut s, at)?;
    let Some(i) = arr(&s["tasks"]).iter().position(|t| t["id"] == role) else {
        return Ok(());
    };
    let t = &s["tasks"][i];
    if let Some(name) = book {
        if s["book"] != name || t["status"] == "waiting" {
            return Ok(());
        }
    }
    ensure!(
        rev.is_none_or(|r| r == n(&t["rev"])),
        "制片任务已更新，未采纳旧版本产物"
    );
    if role == "mix" {
        s["proof"] = json!(output);
        event(&mut s, at, "proof", role, "编辑器", output);
    } else {
        if role == "publish" {
            s["book"] = json!(output);
        }
        mark(&mut s, i, at, &json!(output), output);
        plan::dispatch(&mut s, at);
    }
    save(&file, &serde_json::to_vec(&s)?)
}
pub fn finish(id: &str, role: &str, rev: Option<u64>, output: &str) -> Result<()> {
    if rev.is_none() {
        return Ok(());
    }
    write_fact(id, role, rev, output, None)
}
pub fn exported(id: &str, role: &str, file: &Path, output: &str, mode: &str) -> Result<()> {
    if id.is_empty() || label(id).is_err() {
        return Ok(());
    }
    let Some(s) = existing(id)? else {
        return Ok(());
    };
    let Some(book) = s["book"].as_str() else {
        return Ok(());
    };
    if file.canonicalize()? != root()?.join("书架").join(book).canonicalize()? {
        return Ok(());
    }
    if role == "export" && mode != "both" && s["brief"]["format"] != mode {
        return Ok(());
    }
    write_fact(id, role, None, output, Some(book))
}
