//! Browser review of one version of one scene. Previews never publish, and
//! a change of audio, text or approved picture invalidates stale decisions.
use super::*;

pub(super) struct VideoChecks {
    dir: PathBuf,
    revision: String,
    required: bool,
}
impl VideoChecks {
    pub fn new(b: &V) -> Result<Self> {
        let dir = path(txt(&b["id"]))?;
        let approval = get(&dir.join("准备检查/accepted.json")).unwrap_or(V::Null);
        let revision = if review::required(b) {
            txt(&approval["stamp"]).to_owned()
        } else {
            digest(&serde_json::to_vec(b)?)
        };
        Ok(Self {
            dir: dir.join("视频审核"),
            revision,
            required: yes(&b["humanVideoReview"]),
        })
    }
    fn key(&self, id: &str, audio: &str) -> String {
        digest(&serde_json::to_vec(&json!(["clip-1", self.revision, id, audio])).unwrap())
    }
    fn receipt(&self, stamp: &str) -> PathBuf {
        self.dir.join(format!("{stamp}.json"))
    }
    fn recall(&self, id: &str) -> PathBuf {
        self.dir
            .join(format!("复查-{}.json", digest(id.as_bytes())))
    }
    pub fn card(&self, id: &str, audio: &str) -> Result<V> {
        let key = self.key(id, audio);
        let p = self.receipt(&key);
        if !p.try_exists()? {
            let recall = self.recall(id);
            let recheck = recall.try_exists()? && get(&recall)?["state"] == "rejected";
            return Ok(json!({"stamp":key,"state":"pending","recheck":recheck}));
        }
        let entry = get(&p)?;
        ensure!(
            entry["stamp"] == key
                && entry["scene"] == id
                && matches!(txt(&entry["state"]), "passed" | "rejected"),
            "本幕视频审核单无效"
        );
        Ok(entry)
    }
    fn save(&self, card: &V, a: &V) -> Result<()> {
        let id = txt(&card["id"]);
        let stamp = self.key(id, txt(&card["audio"]["stamp"]));
        ensure!(
            card["video"]["stamp"] == stamp && a["stamp"] == stamp,
            "视频版本已变，请重新看片"
        );
        let result = json!({"stamp":stamp,"scene":id,"note":a["note"],"reviewer":a["reviewer"],
            "state":if a["decision"]=="pass"{"passed"}else{"rejected"},
            "reviewedAt":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()});
        let bytes = serde_json::to_vec_pretty(&result)?;
        save(&self.receipt(&stamp), &bytes)?;
        save(&self.recall(id), &bytes)
    }
}
pub(super) fn enforce(b: &V, base: &Path) -> Result<()> {
    let video = VideoChecks::new(b)?;
    if !video.required && !video.dir.exists() {
        return Ok(());
    }
    let mut audit = listen::Audit::new(b, base)?;
    let mut blocked = Vec::new();
    for (i, s) in arr(&b["scenes"]).iter().enumerate() {
        let id = txt(&s["id"]);
        let sound = if b["master"].is_object() || yes(&s["silent"]) {
            V::Null
        } else {
            audit.inspect(i)?
        };
        let card = video.card(id, txt(&sound["stamp"]))?;
        if card["state"] == "rejected"
            || yes(&card["recheck"])
            || (video.required && card["state"] != "passed")
        {
            blocked.push(id);
        }
    }
    ensure!(
        blocked.is_empty(),
        "下列幕的视频审核未通过，请在制片看板处理后再制书 [{}]",
        blocked.join(", ")
    );
    Ok(())
}
fn review_card(b: &V, base: &Path, i: usize) -> Result<(V, V)> {
    let s = &b["scenes"][i];
    let id = txt(&s["id"]);
    let silent = yes(&s["silent"]) || b["master"].is_object();
    let sound = if silent {
        V::Null
    } else {
        listen::Audit::new(b, base)?
            .inspect(i)
            .unwrap_or_else(|e| json!({"reason":format!("{e:#}")}))
    };
    let ready = sound["stamp"].is_string();
    let mut audio = json!({"available":ready,"reason":if silent{"本幕无独立配音"}else{txt(&sound["reason"])},
        "stamp":sound["stamp"],"state":sound["state"],"reviewer":sound["reviewer"]});
    audio["note"] = if sound["note"].is_string() {
        sound["note"].clone()
    } else {
        json!([txt(&sound["rhythm"]), txt(&sound["quality"])]
            .join(" ")
            .trim())
    };
    let video = (|| -> Result<V> {
        let (t, _) = compose::compile(b, true)?;
        review::enforce(b, &t, base)?;
        ensure!(silent || ready, "本幕尚未录音");
        let mut card = VideoChecks::new(b)?.card(id, txt(&sound["stamp"]))?;
        card["available"] = json!(true);
        card["canPass"] = json!(silent || sound["state"] == "passed");
        Ok(card)
    })()
    .unwrap_or_else(|e| json!({"available":false,"reason":format!("{e:#}")}));
    Ok((
        json!({"id":id,"text":compose::lines(s).join(""),"audio":audio,"video":video}),
        sound,
    ))
}
fn segment(sound: &V) -> Result<Vec<u8>> {
    let file = Path::new(txt(&sound["file"]));
    let from = num(&sound["fromSec"], 0.);
    let to = num(&sound["toSec"], 0.);
    if from == 0. && (audio::length(file)? - to).abs() < 1e-6 {
        return Ok(fs::read(file)?);
    }
    let mut cmd = Command::new(movie::ffmpeg()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let work = tempfile::tempdir()?;
    let out = work.path().join("part.wav");
    let result = cmd
        .args([
            "-nostdin",
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-ss",
            &from.to_string(),
            "-i",
        ])
        .arg(file)
        .args(["-t", &(to - from).to_string(), "-c:a", "pcm_s16le"])
        .arg(&out)
        .output()?;
    ensure!(result.status.success(), "无法提取本幕配音");
    Ok(fs::read(out)?)
}
pub(super) fn handle(item: &V, a: &V, action: &str) -> Result<(&'static str, Vec<u8>)> {
    let (b, bind) = crew::resolve(item)?;
    ensure!(a["project"] == b["id"], "工程已切换，请重新打开审核");
    let index = arr(&b["scenes"])
        .iter()
        .position(|s| s["id"] == a["scene"])
        .context("找不到该幕")?;
    let base = media(&b)?;
    let (mut card, sound) = review_card(&b, &base, index)?;
    if bind.is_some() {
        card["video"] = json!({"available":false,"reason":"请先完成画面准备检查"});
    }
    let response = |v: &V| -> Result<(&'static str, Vec<u8>)> {
        Ok(("application/json; charset=utf-8", serde_json::to_vec(v)?))
    };
    let kind = match action {
        "review" => return response(&card),
        "audio" => "audio",
        "clip" => "video",
        "decision" => txt(&a["kind"]),
        _ => bail!("请求无效"),
    };
    ensure!(
        matches!(kind, "audio" | "video")
            && yes(&card[kind]["available"])
            && card[kind]["stamp"] == a["stamp"],
        "当前版本不可用或已更新，请重开本幕复核"
    );
    match action {
        "audio" => Ok(("audio/wav", segment(&sound)?)),
        "clip" => {
            // This is a private context preview for a reviewer, never an edit handoff.
            let work = tempfile::tempdir()?;
            let out = work.path().join("scene.mp4");
            clip::render(&b, index, &out)?;
            Ok(("video/mp4", fs::read(out)?))
        }
        _ => {
            ensure!(
                matches!(txt(&a["decision"]), "pass" | "reject"),
                "请选择通过或驳回"
            );
            ensure!(!txt(&a["reviewer"]).trim().is_empty(), "请填写审核人");
            ensure!(
                a["decision"] == "pass" || !txt(&a["note"]).trim().is_empty(),
                "请填写驳回原因"
            );
            if kind == "audio" {
                listen::Audit::new(&b, &base)?.decide(index, a, true)?;
            } else {
                ensure!(
                    a["decision"] != "pass" || yes(&card["video"]["canPass"]),
                    "请先听完并通过本幕配音，再通过视频"
                );
                VideoChecks::new(&b)?.save(&card, a)?;
            }
            let (mut new_card, _) = review_card(&b, &base, index)?;
            if bind.is_some() {
                new_card["video"] = card["video"].clone();
            }
            response(&new_card)
        }
    }
}
