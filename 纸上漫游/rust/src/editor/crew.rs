//! A read-only snapshot. Keys come from the active script, never from the
//! most recent recording job (which may contain just one replacement take).
use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn sound(b: &V, s: &V, base: &Path) -> Result<V> {
    if b["master"].is_object() {
        // Restored timelines can have continuous narration and/or cue files.
        // They have no per-scene synthesis contract.
        return Ok(json!({"state":"timeline"}));
    }
    let (source, file) = if let Some(f) = b["narration"].as_str() {
        ensure!(
            !yes(&s["silent"]) && s["audio"].is_null() && s["seconds"].is_number(),
            "整轨需每幕给 seconds 且无单幕音频或静音"
        );
        ("track", f.to_owned())
    } else if yes(&s["silent"]) {
        return Ok(json!({"state":"silent"}));
    } else if let Some(f) = s["audio"].as_str() {
        ("import", f.to_owned())
    } else {
        let words = compose::lines(s);
        ensure!(
            !words.is_empty()
                && words.iter().all(|w| !w.is_empty())
                && (1..=300).contains(&words.join("").trim().chars().count()),
            "请检查台词"
        );
        ("tts", compose::speech(b, s)?)
    };
    archive::safe(&file)?;
    if source == "tts" && !base.join(&file).try_exists()? {
        return Ok(json!({"state":"record","file":file}));
    }
    let path = archive::exists(base, &file)?;
    if source == "tts" {
        ensure!(voice::take_ready(&path), "配音缓存不完整，请重提这幕录音");
    }
    let seconds = audio::length(&path).with_context(|| format!("请检查录音 {file}"))?;
    Ok(json!({"state":"ready","source":source,"file":file,"fileSeconds":seconds}))
}

// Only list the selected shot's parts, including blink and lip replacements.
fn shot_parts(t: &V, i: usize) -> BTreeSet<String> {
    let mut parts = BTreeSet::new();
    let layers = arr(&t["shots"][i]["layers"]);
    let cards = arr(&t["trail"]["legs"])
        .iter()
        .find(|leg| leg["start"] == i + 1)
        .map(|leg| arr(&leg["cards"]))
        .unwrap_or_default();
    for a in layers.iter().chain(cards) {
        if let Some(k) = a["asset"].as_str() {
            parts.insert(k.to_owned());
        }
        parts.extend(bones::keys(&a["skeleton"]["nodes"]));
    }
    parts
}

fn gate(b: &V, base: &Path, t: &V) -> Result<(&'static str, V)> {
    check(t, base)?;
    let (_, meta) = audio::plan(t, base)?;
    let review = if review::required(b) {
        match review::enforce(b, t, base) {
            Ok(()) => "accepted",
            Err(e) if e.downcast_ref::<std::io::Error>().is_some() => return Err(e),
            Err(_) => "pending",
        }
    } else {
        "notRequired"
    };
    Ok((review, meta))
}

#[derive(Default)]
struct Listening {
    pending: usize,
    passed: usize,
    rejected: usize,
    repair: usize,
}

impl Listening {
    // This only routes existing receipts. A playable file by itself never
    // authorizes alignment, and a broken receipt never counts as approval.
    fn route(&mut self, receipt: Result<V>, open: bool) -> (V, &'static str) {
        let result =
            receipt.unwrap_or_else(|e| json!({"state":"repair","reason":format!("{e:#}")}));
        let task = match txt(&result["state"]) {
            "pending" => {
                self.pending += 1;
                "listen"
            }
            "rejected" => {
                self.rejected += 1;
                "retake"
            }
            "passed" => {
                self.passed += 1;
                if open {
                    "align"
                } else {
                    "prepareArt"
                }
            }
            _ => {
                self.repair += 1;
                if result["state"] != "repair" {
                    return (
                        json!({"state":"repair","reason":"无法识别听审结果"}),
                        "repairAudio",
                    );
                }
                "repairAudio"
            }
        };
        (result, task)
    }

    fn handoff(&self, review: &str, outstanding: bool, blockers: &mut Vec<String>) -> V {
        let mut steps = Vec::new();
        match review {
            "blocked" => steps.push("修复分镜或素材，再检查全片"),
            "pending" => steps.push("逐集 prepare，实际看过图集和姿势表的 Agent 核对后手动 accept"),
            _ => {}
        }
        if outstanding {
            steps.push("补齐缺音并处理录音异常，已排队或录制中的幕等待完成");
        }
        if self.repair > 0 {
            blockers.push(format!("{} 幕听审状态异常", self.repair));
            steps.push("按幕核对音频和听审记录后重查");
        }
        if self.rejected > 0 {
            blockers.push(format!("{} 幕听审退回", self.rejected));
            steps.push("按退回意见修订或补录，再交审核员逐段实听");
        }
        if self.pending > 0 {
            blockers.push(format!("{} 幕待审核员实听", self.pending));
            steps.push("由审核员 Agent 逐段实听，核对节奏和音质后记录结论");
        }
        let can_mix = steps.is_empty();
        if can_mix {
            steps.push("按原幕序 proof --mix，人工听审并复核动作、画面与字幕，通过后 build");
        }
        json!({"canMix":can_mix,"next":steps.join("。")})
    }
}

pub(super) fn resolve(item: &V) -> Result<(V, Option<anyhow::Error>)> {
    // A missing illustration can prevent binding an entire draft. In that
    // case still expose the independent recording queue, but never treat
    // the reduced draft as a valid script for review or assembly.
    match story(item, false) {
        Ok(b) => Ok((b, None)),
        Err(e) if item["scenes"].is_array() => {
            let mut audio_only = json!({"title":item["title"],"project":item["project"],
                "voice":item["voice"],"voiceProfile":item["voiceProfile"],"narration":item["narration"]});
            audio_only["scenes"] = V::Array(
                arr(&item["scenes"])
                    .iter()
                    .map(|s| {
                        json!({"id":s["id"], "silent":s["silent"], "acting":s["acting"],
                    "audio":s["audio"], "text":s["text"], "seconds":s["seconds"]})
                    })
                    .collect(),
            );
            let voice = compose::draft(audio_only).with_context(|| format!("{e:#}"))?;
            Ok((voice, Some(e)))
        }
        Err(e) => Err(e),
    }
}

pub fn report(item: &V, scene: &str) -> Result<V> {
    snapshot(item, scene, false)
}
pub(super) fn dashboard(item: &V) -> Result<V> {
    snapshot(item, "", true)
}
fn snapshot(item: &V, scene: &str, with_rows: bool) -> Result<V> {
    let (b, bind_error) = resolve(item)?;
    let base = media(&b)?;
    let jobs = voice::in_flight(txt(&b["id"]))?;
    let scenes = arr(&b["scenes"]);
    ensure!(
        scene.is_empty() || scenes.iter().any(|s| s["id"] == scene),
        "找不到幕号 {scene}"
    );
    let mut blockers = Vec::new();
    let mut timeline = V::Null;
    let mut pending = BTreeSet::new();
    let mut meta = V::Null;
    let gates = match bind_error {
        Some(e) => Err(e),
        None => compose::compile(&b, true).and_then(|(t, missing)| {
            timeline = t;
            pending.extend(missing);
            gate(&b, &base, &timeline)
        }),
    };
    let review = match gates {
        Ok((r, m)) => {
            meta = m;
            if r == "pending" {
                blockers.push("当前稿尚无有效准备检查签收".to_owned());
            }
            r
        }
        Err(e) => {
            blockers.push(format!("{e:#}"));
            "blocked"
        }
    };
    let open = matches!(review, "accepted" | "notRequired");
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut parallel = BTreeMap::<&str, Vec<&str>>::new();
    let mut audit = listen::Audit::new(&b, &base)?;
    let mut listening = Listening::default();
    let mut rows = Vec::new();
    let video = human::VideoChecks::new(&b)?;
    let mut video_rejected = 0usize;
    let mut recheck = 0usize;
    let mut video_passed = 0usize;
    let mut detail = V::Null;
    for (i, s) in scenes.iter().enumerate() {
        let id = txt(&s["id"]);
        let mut audio = sound(&b, s, &base)
            .unwrap_or_else(|e| json!({"state":"repair","reason":format!("{e:#}")}));
        if audio["state"] == "record" {
            if let Some(job) = Path::new(txt(&audio["file"]))
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|k| jobs.get(k))
            {
                audio = merge(&audio, job);
            }
        }
        // If a background take finished during the scan, keep the snapshot
        // conservative until a new compilation picks up its actual timing.
        let mut receipt = V::Null;
        let (state, task) = match txt(&audio["state"]) {
            "record" => ("record", "record"),
            "queued" => ("queued", "queued"),
            "recording" => ("recording", "recording"),
            "repair" => ("repair", "repairAudio"),
            "silent" => ("silent", if open { "timeSilent" } else { "prepareArt" }),
            "timeline" => (
                "timeline",
                if open { "checkTimeline" } else { "prepareArt" },
            ),
            "ready" => {
                let (result, lane) = listening.route(audit.inspect(i), open);
                receipt = result;
                if pending.contains(id) {
                    ("refresh", "refresh")
                } else {
                    ("ready", lane)
                }
            }
            _ => ("repair", "repairAudio"),
        };
        *counts.entry(state).or_default() += 1;
        let preview = if open && matches!(state, "ready" | "timeline" | "silent") {
            video.card(id, txt(&receipt["stamp"]))?
        } else {
            V::Null
        };
        if preview["state"] == "passed" {
            video_passed += 1;
        }
        if preview["state"] == "rejected" {
            video_rejected += 1;
        }
        if yes(&preview["recheck"]) {
            recheck += 1;
        }
        if with_rows {
            let reason = audio["reason"].as_str().unwrap_or(txt(&receipt["reason"]));
            rows.push(json!({"id":id,"text":compose::lines(s).join(""),"state":state,
              "audioStamp":receipt["stamp"],"byHand":receipt["byHand"],"videoStamp":preview["stamp"],
              "video":txt(&preview["state"]),"videoNote":txt(&preview["note"]),"listening":txt(&receipt["state"]),"reviewer":txt(&receipt["reviewer"]),
              "rhythm":txt(&receipt["rhythm"]),"quality":txt(&receipt["quality"]),"reason":reason,
              "duration":audio["fileSeconds"].as_f64().map(|len|receipt["toSec"].as_f64().unwrap_or(len)-num(&receipt["fromSec"],0.))}));
        }
        if scene.is_empty() {
            // These are independent lanes. Preparing static art does not
            // depend on narration, while animation needs the signed review.
            if !open && task != "prepareArt" {
                parallel.entry("prepareArt").or_default().push(id);
            }
            parallel.entry(task).or_default().push(id);
        } else if id == scene {
            detail = json!({"id":id,"order":i+1,"audio":audio,"next":task,
                "art":if open {"reviewGateOpen"} else {"prepareArt"}});
            if !receipt.is_null() {
                detail["listening"] = receipt;
            }
            if !timeline.is_null() {
                detail["parts"] = json!(shot_parts(&timeline, i));
                detail["sky"] = timeline["shots"][i]["sky"].clone();
            }
            if let Some(chapter) = arr(&meta["chapters"]).get(i) {
                detail["duration"] = chapter["duration"].clone();
                detail["provisional"] = json!(!pending.is_empty());
            }
        }
    }
    let mut outstanding = false;
    for (key, note) in [
        ("record", "待录音"),
        ("queued", "已排队"),
        ("recording", "正在录音"),
        ("repair", "台词或音轨异常"),
        ("refresh", "录音刚更新，请重查"),
    ] {
        if let Some(n) = counts.get(key) {
            outstanding = true;
            blockers.push(format!("{n} 幕{note}"));
        }
    }
    let mut join = listening.handoff(review, outstanding, &mut blockers);
    let required = yes(&b["humanVideoReview"]);
    join["videoPassed"] = json!(video_passed);
    join["videoRejected"] = json!(video_rejected);
    join["videoRequired"] = json!(required);
    join["videoRecheck"] = json!(recheck);
    let video_ok =
        video_rejected == 0 && recheck == 0 && (!required || video_passed == scenes.len());
    join["canBuildAfterProof"] = json!(video_ok && yes(&join["canMix"]));
    if !video_ok {
        blockers.push(format!(
            "分段视频审核已通过 {video_passed}/{}，驳回 {video_rejected}，须复查 {recheck}，完成后方可制书",
            scenes.len()
        ));
        if yes(&join["canMix"]) {
            join["next"] = json!("可做混音校样，制书前请处理分段视频审核");
        }
    }
    let mut out = json!({"project":b["id"],"total":scenes.len(),"voice":counts,"review":review,
        "listening":{"pending":listening.pending,"passed":listening.passed,
            "rejected":listening.rejected,"repair":listening.repair},
        "blockers":blockers,"join":join});
    if with_rows {
        if review=="accepted" {
            out["approvalStamp"]=get(&path(txt(&b["id"]))?.join("准备检查/accepted.json"))?["stamp"].clone();
        }
        out["rows"] = json!(rows);
        out["title"] = b["title"].clone();
    }
    if !meta.is_null() {
        out["timing"] = json!({"seconds":meta["seconds"],"frames":meta["frames"],
            "provisional":!pending.is_empty()});
    }
    if scene.is_empty() {
        out["parallel"] = json!(parallel);
    } else {
        out["scene"] = detail;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_and_mix_require_both_reviews() {
        for (review, state, lane, allowed) in [
            ("accepted", "pending", "listen", false),
            ("accepted", "rejected", "retake", false),
            ("accepted", "unknown", "repairAudio", false),
            ("pending", "passed", "prepareArt", false),
            ("accepted", "passed", "align", true),
        ] {
            let mut totals = Listening::default();
            let (_, task) = totals.route(Ok(json!({"state":state})), review == "accepted");
            assert_eq!(task, lane);
            assert_eq!(
                totals.handoff(review, false, &mut vec![])["canMix"],
                allowed
            );
            assert_eq!(totals.handoff(review, true, &mut vec![])["canMix"], false);
        }
        let mut totals = Listening::default();
        totals.route(Ok(json!({"state":"passed"})), true);
        let (receipt, task) = totals.route(Err(anyhow!("记录损坏")), true);
        assert_eq!(task, "repairAudio");
        assert_eq!(receipt["state"], "repair");
        assert_eq!((totals.passed, totals.repair), (1, 1));
        assert_eq!(
            totals.handoff("accepted", false, &mut vec![])["canMix"],
            false
        );
    }

    #[test]
    fn inspect_only_current_audio_and_never_queue_imports() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        let b = json!({"id":"panel"});
        let line = json!({"id":"s1","text":"悄悄地。"});
        let before = sound(&b, &line, base)?;
        assert_eq!(before["state"], "record");
        assert_eq!(fs::read_dir(base)?.count(), 0);
        let p = base.join(txt(&before["file"]));
        fs::create_dir_all(p.parent().unwrap())?;
        let mut writer = hound::WavWriter::create(
            &p,
            hound::WavSpec {
                channels: 1,
                sample_rate: 24000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        writer.write_sample(1200i16)?;
        writer.finalize()?;
        assert_eq!(sound(&b, &line, base)?["state"], "ready");
        assert_eq!(
            sound(&b, &merge(&line, &json!({"acting":"快"})), base)?["state"],
            "record"
        );
        assert!(sound(&b, &json!({"audio":"missing.wav"}), base).is_err());
        assert_eq!(sound(&b, &json!({"silent":true}), base)?["state"], "silent");
        assert_eq!(
            sound(&json!({"master":{}}), &line, base)?["state"],
            "timeline"
        );
        Ok(())
    }

    #[test]
    fn missing_art_keeps_voice_lane_and_does_not_authorize_assembly() -> Result<()> {
        let item = json!({"project":"test-crew-draft","title":"排练","decor":false,
            "scenes":[{"id":"a","text":"米米。","actors":["@missing-crew-part-46f9"]},
                      {"id":"b","text":"嘘。","silent":true}]});
        let full = report(&item, "")?;
        assert_eq!(full["review"], "blocked");
        assert_eq!(full["parallel"]["record"], json!(["a"]));
        assert_eq!(full["parallel"]["prepareArt"], json!(["a", "b"]));
        assert_eq!(
            full["listening"],
            json!({"pending":0,"passed":0,"rejected":0,"repair":0})
        );
        assert_eq!(full["join"]["canMix"], false);
        let one = report(&item, "b")?;
        assert_eq!(one["scene"]["audio"]["state"], "silent");
        assert_eq!(one["total"], 2);
        assert!(one["parallel"].is_null());
        assert!(report(&item, "zzz").is_err());
        Ok(())
    }
}
