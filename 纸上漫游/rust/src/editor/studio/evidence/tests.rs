//! Pure queue snapshots. No real reviews, decisions or production files.
use super::*;
fn queue_fixture() -> V {
    let b = json!({"scenes":[{"id":"a"},{"id":"b"}],"humanVideoReview":true,"exports":["html","mp4"],
        "team":{"writer":["A","B"],"voice":["V"],"listen":["L"],"edit":["E"],"art":["I"]}});
    let mut s = json!({"status":"active","brief":b,"tasks":plan::tasks(&b),"events":[]});
    for t in s["tasks"].as_array_mut().unwrap() {
        t["status"] = json!("done");
        if t["role"] == "voice" {
            t["assignee"] = json!("V");
            t["stamp"] = json!("original");
        }
    }
    s["proof"] = json!("old");
    s["book"] = json!("old");
    s
}
#[test]
fn one_rejected_take_recalls_only_affected_work_and_is_idempotent() -> Result<()> {
    let mut s = queue_fixture();
    let snapshot = json!({"review":"accepted","rows":[{"id":"a","state":"ready","listening":"rejected","audioStamp":"original","rhythm":"短句间留白不足","quality":"尾音需要说完整"}]});
    reconcile(&mut s, &snapshot, 30)?;
    reconcile(&mut s, &snapshot, 32)?;
    assert_eq!(s["reworks"], 1);
    assert!(s["proof"].is_null() && s["book"].is_null());
    let voice = task(&s, "voice:a");
    assert_eq!(voice["status"], "assigned");
    assert_eq!(voice["assignee"], "V");
    assert!(txt(&voice["reason"]).contains("留白"));
    for id in [
        "listen:a", "edit:a", "video:a", "mix", "publish", "html", "export",
    ] {
        assert_eq!(task(&s, id)["status"], "waiting", "{id}");
    }
    for id in [
        "writer:a",
        "art:a",
        "animate:a",
        "voice:b",
        "listen:b",
        "edit:b",
        "video:b",
    ] {
        assert_eq!(task(&s, id)["status"], "done", "{id}");
    }
    let next = json!({"review":"accepted","rows":[{"id":"a","state":"ready","listening":"pending","audioStamp":"new"}]});
    reconcile(&mut s, &next, 40)?;
    assert_eq!(task(&s, "listen:a")["status"], "assigned");
    assert_eq!(task(&s, "edit:a")["status"], "waiting");
    Ok(())
}
#[test]
fn video_rejection_returns_cut_without_regenerating_narration() -> Result<()> {
    let mut s = queue_fixture();
    let snapshot = json!({"review":"accepted","rows":[{"id":"a","state":"ready","audioStamp":"original","listening":"passed",
        "video":"rejected","videoStamp":"r1","videoNote":"口型比声音晚"}]});
    reconcile(&mut s, &snapshot, 7)?;
    reconcile(&mut s, &snapshot, 8)?;
    assert_eq!(task(&s, "edit:a")["status"], "assigned");
    assert_eq!(task(&s, "voice:a")["status"], "done");
    assert_eq!(task(&s, "video:a")["status"], "waiting");
    assert_eq!(s["reworks"], 1);
    Ok(())
}
#[test]
fn reviewer_is_distinct_from_dispatch_and_reset_on_retake() -> Result<()> {
    let mut s = queue_fixture();
    let t = s["tasks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["id"] == "listen:a")
        .unwrap();
    t["assignee"] = json!("L");
    t["stamp"] = json!("original");
    let mut snapshot = json!({"review":"accepted","rows":[{"id":"a","state":"ready","audioStamp":"original",
        "listening":"passed","reviewer":"cover","video":"passed"}]});
    reconcile(&mut s, &snapshot, 8)?;
    assert_eq!(task(&s, "listen:a")["reviewedBy"], "cover");
    assert_eq!(task(&s, "listen:a")["assignee"], "L");
    assert_eq!(task(&s, "listen:a")["output"], "实听通过，cover");
    snapshot["rows"][0]["audioStamp"] = json!("next");
    snapshot["rows"][0]["listening"] = json!("pending");
    reconcile(&mut s, &snapshot, 9)?;
    assert!(task(&s, "listen:a")["reviewedBy"].is_null());
    assert_ne!(task(&s, "listen:a")["status"], "done");
    Ok(())
}
#[test]
fn first_narration_is_not_a_retake() {
    let mut s = queue_fixture();
    event(&mut s, 2, "verified", "voice:a", "编辑器", "无台词，免录");
    queue::reopen(
        &mut s,
        "voice:a",
        10,
        "编辑器",
        "音轨或台词已变化，重新听审",
    );
    queue::classify(&mut s);
    queue::classify(&mut s);
    assert_eq!(s["reworks"], 0);
    assert_eq!(s["events"][1]["classification"], "firstRecording");
    queue::reopen(&mut s, "voice:a", 12, "审核", "音质不合格");
    queue::classify(&mut s);
    assert_eq!(s["reworks"], 1);
}
#[test]
fn crash_keeps_checkpoint_and_charges_only_until_expiration() -> Result<()> {
    let mut s = queue_fixture();
    queue::reopen(&mut s, "writer:a", 10, "导演", "分开两句");
    let who = task(&s, "writer:a")["assignee"].clone();
    queue::apply(
        &mut s,
        &json!({"op":"take","task":"writer:a","who":who}),
        20,
    )?;
    let rev = task(&s, "writer:a")["rev"].clone();
    queue::apply(
        &mut s,
        &json!({"op":"progress","task":"writer:a","who":who,"rev":rev,"note":"第二句待改","inputTokens":10,"outputTokens":4}),
        50,
    )?;
    queue::expire(&mut s, 9000);
    let t = task(&s, "writer:a");
    assert_eq!(t["status"], "ready");
    assert_eq!(t["spentSec"], 1830);
    assert_eq!(t["reworkSec"], 1830);
    assert_eq!(t["reworkInputTokens"], 10);
    queue::apply(
        &mut s,
        &json!({"op":"take","task":"writer:a","who":"B"}),
        9001,
    )?;
    assert_eq!(task(&s, "writer:a")["checkpoint"], "第二句待改");
    Ok(())
}
