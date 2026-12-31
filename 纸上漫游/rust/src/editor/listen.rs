//! Per-scene listening receipts. The reviewer listens outside the editor.
//! A synthesized file, a successful decode and a passed review are distinct.
use super::*;
use std::collections::HashMap;
use std::time::SystemTime;

pub(super) struct Audit<'a> {
    book: &'a V,
    base: &'a Path,
    folder: PathBuf,
    files: HashMap<PathBuf, (String, f64)>,
}
impl<'a> Audit<'a> {
    pub(super) fn new(book: &'a V, base: &'a Path) -> Result<Self> {
        Ok(Self {
            book,
            base,
            folder: path(txt(&book["id"]))?.join("配音听审"),
            files: HashMap::new(),
        })
    }
    fn receipt(&self, card: &V) -> PathBuf {
        self.folder.join(format!("{}.json", txt(&card["stamp"])))
    }
    pub(super) fn inspect(&mut self, i: usize) -> Result<V> {
        let b = self.book;
        let scenes = arr(&b["scenes"]);
        let s = scenes.get(i).context("找不到幕号")?;
        ensure!(
            !b["master"].is_object() && !yes(&s["silent"]),
            "本幕没有独立待审配音"
        );
        let track = b["narration"].as_str();
        let rel = if let Some(file) = track {
            file.to_owned()
        } else {
            compose::speech(b, s)?
        };
        let file = archive::exists(self.base, &rel)?;
        if !self.files.contains_key(&file) {
            if track.is_none() && !s["audio"].is_string() {
                ensure!(voice::take_ready(&file), "本幕录音不完整，请补录");
            }
            let len = audio::length(&file)?;
            self.files
                .insert(file.clone(), (digest(&fs::read(&file)?), len));
        }
        let (hash, len) = &self.files[&file];
        let (start, end) = if track.is_some() {
            // Keep the continuous narration in step with compose::compile.
            let duration = |scene: &V| -> Result<f64> {
                let sec = (scene["seconds"]
                    .as_f64()
                    .context("整轨需逐幕指定 seconds")?
                    * 24.
                    - 1e-8)
                    .ceil()
                    / 24.;
                ensure!((0.5..=180.).contains(&sec), "请核对整轨分幕时长");
                Ok(sec)
            };
            let start = scenes[..i].iter().map(duration).sum::<Result<f64>>()?;
            (start, (start + duration(s)?).min(*len))
        } else {
            (0., *len)
        };
        ensure!(end > start, "本幕没有可听审的声音");
        let text = compose::lines(s);
        let stamp = digest(&serde_json::to_vec(&json!([
            "listen-v1",
            b["id"],
            s["id"],
            text,
            txt(&s["acting"]),
            rel,
            hash,
            start,
            end
        ]))?);
        let mut card = json!({"project":b["id"],"scene":s["id"],"state":"pending",
            "stamp":stamp,"text":text,"acting":s["acting"],"file":file,"fromSec":start,"toSec":end});
        let receipt = self.receipt(&card);
        if receipt.try_exists()? {
            let saved = get(&receipt)?;
            ensure!(
                saved["stamp"] == stamp
                    && saved["scene"] == s["id"]
                    && saved["project"] == b["id"]
                    && matches!(txt(&saved["state"]), "passed" | "rejected"),
                "听审单与当前配音不符"
            );
            validate(&saved, yes(&saved["byHand"]))?;
            for field in [
                "reviewer",
                "rhythm",
                "quality",
                "state",
                "reviewedAt",
                "byHand",
                "note",
            ] {
                card[field] = saved[field].clone();
            }
        }
        Ok(card)
    }
    pub(super) fn decide(&mut self, i: usize, a: &V, manual: bool) -> Result<V> {
        let decision = txt(&a["decision"]);
        // Two reviewers can listen in parallel. Serialize only the decision
        // for the same scene, so a concurrent pass cannot erase a rejection.
        let _guard = if !decision.is_empty() {
            let scene = self.book["scenes"].get(i).context("找不到幕号")?;
            fs::create_dir_all(&self.folder)?;
            let key = digest(txt(&scene["id"]).as_bytes());
            let f = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(self.folder.join(format!("{key}.lock")))?;
            f.lock()?;
            Some(f)
        } else {
            None
        };
        let mut card = self.inspect(i)?;
        if decision.is_empty() {
            ensure!(
                ["reviewer", "rhythm", "quality", "stamp"]
                    .iter()
                    .all(|k| txt(&a[*k]).is_empty()),
                "填写听审单请指定 pass 或 reject"
            );
            return Ok(card);
        }
        ensure!(
            a["stamp"] == card["stamp"],
            "听审编号已变化，请重新取得本幕音频并完整复听"
        );
        if !manual {
            validate(a, false)?;
        }
        card["state"] = match decision {
            "pass" => {
                ensure!(
                    card["state"] != "rejected",
                    "这版配音已退回，请修正配音并重新实听"
                );
                json!("passed")
            }
            "reject" => json!("rejected"),
            _ => bail!("听审决定仅支持 pass 或 reject"),
        };
        card["reviewer"] = json!(txt(&a["reviewer"]).trim());
        if manual {
            card["byHand"] = json!(true);
            card["note"] = json!(txt(&a["note"]).trim());
            card["rhythm"] = json!("人工听审");
            card["quality"] = card["note"].clone();
        } else {
            card["byHand"] = json!(false);
            card["note"] = V::Null;
            for key in ["rhythm", "quality"] {
                card[key] = json!(txt(&a[key]).trim());
            }
        }
        validate(&card, manual)?;
        card["reviewedAt"] = json!(SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs());
        save(&self.receipt(&card), &serde_json::to_vec_pretty(&card)?)?;
        Ok(card)
    }
}
fn validate(a: &V, manual: bool) -> Result<()> {
    ensure!(
        !txt(&a["reviewer"]).trim().is_empty(),
        "需要实际听审的审核员标识"
    );
    let rhythm = txt(&a["rhythm"]).trim();
    let quality = txt(&a["quality"]).trim();
    if manual {
        ensure!(
            a["state"] == "passed" || !txt(&a["note"]).trim().is_empty(),
            "驳回时请填写原因"
        );
        return Ok(());
    }
    ensure!(
        rhythm.chars().count() >= 6 && quality.chars().count() >= 6 && rhythm != quality,
        "请分别记录本幕语速、断句和停顿，以及发音、台词与音质的实听结果，退回时注明位置和修正建议"
    );
    Ok(())
}
pub(super) fn call(item: &V, a: &V) -> Result<V> {
    let (b, _) = crew::resolve(item)?;
    let id = txt(&a["scene"]);
    let i = arr(&b["scenes"])
        .iter()
        .position(|s| s["id"] == id)
        .context("听审请指定一个有效幕号")?;
    let base = media(&b)?;
    let id=txt(&b["id"]);
    if !txt(&a["decision"]).is_empty(){
        studio::guard(id)?;
        if let Some(plan)=studio::existing(id)?{
            ensure!(plan["brief"]["review"]!="human","本项目要求人工实听，请用看板审核");
            let reviewer=txt(&a["reviewer"]).trim();
            ensure!(["voice","edit"].iter().all(|&role| !arr(&plan["brief"]["team"][role]).iter().any(|v|v==reviewer)),"听审须独立于配音和剪辑");
        }
    }
    let receipt=Audit::new(&b, &base)?.decide(i, a, false)?;
    if !txt(&a["decision"]).is_empty()&&path(id)?.join(studio::FILE).is_file(){studio::show(id)?;}
    Ok(receipt)
}
pub(super) fn enforce(b: &V, base: &Path) -> Result<()> {
    // Restores refer to an already published timeline, not new voice takes.
    if b["master"].is_object() {
        return Ok(());
    }
    let mut audit = Audit::new(b, base)?;
    let mut pending = vec![];
    let mut rejected = vec![];
    for (i, s) in arr(&b["scenes"]).iter().enumerate() {
        if yes(&s["silent"]) {
            continue;
        }
        let id = txt(&s["id"]);
        let card = audit
            .inspect(i)
            .with_context(|| format!("幕 {id} 配音尚不可用"))?;
        match txt(&card["state"]) {
            "passed" => (),
            "rejected" => rejected.push(id),
            _ => pending.push(id),
        }
    }
    ensure!(pending.is_empty() && rejected.is_empty(),
        "配音听审未通过。待听 {} 幕 [{}]，退回 {} 幕 [{}]。用 crew 查看进度，由审核员逐幕 listen 实听，退回的修正后复听",
        pending.len(),pending.join(", "),rejected.len(),rejected.join(", "));
    Ok(())
}
