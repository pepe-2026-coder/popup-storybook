//! Each test has its own project, assets and request files. No model or approvals.
use pbook_core::{json, Result, V};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

struct Studio(TempDir);

impl Studio {
    fn invoke(&self, args: &[&str], success: bool) -> Result<V> {
        let home = self.0.path();
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let paths = std::env::join_paths(std::iter::once(app.join("bin")).chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
        ))?;
        let out = Command::new(env!("CARGO_BIN_EXE_pbook-editor"))
            .current_dir(home)
            .env("PATH", paths)
            .env("PBOOK_HOME", home)
            .env("PBOOK_TTS_MODEL", home.join("no-model"))
            .args(args)
            .output()?;
        assert_eq!(out.status.success(), success, "{args:?} {out:?}");
        if success {
            return Ok(serde_json::from_slice(&out.stdout)?);
        }
        let error = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!error.trim().is_empty(), "{args:?}");
        Ok(V::String(error))
    }

    fn request(&self, mut req: V, success: bool) -> Result<V> {
        if req["op"] != "plan" {
            req["project"] = json!("test");
        }
        let file = tempfile::Builder::new()
            .prefix("request-")
            .suffix(".json")
            .tempfile_in(self.0.path())?
            .into_temp_path();
        fs::write(&file, serde_json::to_vec(&req)?)?;
        self.invoke(
            &["studio", file.file_name().unwrap().to_str().unwrap()],
            success,
        )
    }

    fn send(&self, req: V) -> Result<V> {
        self.request(req, true)
    }

    fn proposed() -> Result<Self> {
        let studio = Self(tempfile::tempdir()?);
        let board = studio.send(json!({"op":"plan","brief":{
            "project":"test","title":"测试","audience":"2至3岁","story":"小鱼出门找朋友，一起回家。",
            "format":"wide","minutes":3,"style":"矢量","voice":"讲述","delivery":"书包","review":"agent",
            "scenes":[{"id":"s1","label":"开头"},{"id":"s2","label":"结尾"}],
            "team":{"writer":["甲","乙"],"art":["丙"],"listen":["丁"],"voice":["戊"]}
        }}))?;
        assert_eq!(board["status"], "proposed");
        assert_eq!(board["revision"], 1);
        assert_eq!(board["tasks"], json!([]));
        Ok(studio)
    }

    fn confirm(&self) -> Result<V> {
        self.send(json!({"op":"confirm","revision":1,"who":"测试用户","note":"同意本次方案"}))
    }

    fn show(&self) -> Result<V> {
        self.send(json!({"op":"show"}))
    }
}

fn task<'a>(board: &'a V, role: &str, scene: &str) -> &'a V {
    board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["role"] == role && t["scene"] == scene)
        .unwrap_or_else(|| panic!("Missing {scene}/{role} in {board}"))
}

fn submit(t: &V, output: &str) -> V {
    json!({"op":"submit","task":t["id"],"rev":t["rev"],"who":t["assignee"],"output":output})
}

#[test]
fn proposal_blocks_work_and_recording_until_current_revision_is_confirmed() -> Result<()> {
    let studio = Studio::proposed()?;
    studio.request(json!({"op":"take","who":"甲"}), false)?;
    studio.request(
        json!({"op":"confirm","revision":2,"who":"测试用户","note":"非当前方案"}),
        false,
    )?;
    let script = json!({"project":"test","title":"测试","wideOnly":true,
        "scenes":[{"id":"s1","text":"你好。"},{"id":"s2","text":"回家啦。"}]});
    let home = studio.0.path();
    fs::write(home.join("test.json"), serde_json::to_vec(&script)?)?;
    let err = studio.invoke(&["record", "test.json", "--wait"], false)?;
    assert!(err.as_str().unwrap().contains("确认"), "{err}");
    assert!(!home.join("工程/test/jobs").exists());
    let still_proposed = studio.show()?;
    assert_eq!(still_proposed["status"], "proposed");
    assert_eq!(still_proposed["tasks"], json!([]));

    let board = studio.confirm()?;
    for scene in ["s1", "s2"] {
        assert!(matches!(
            task(&board, "writer", scene)["status"].as_str(),
            Some("ready" | "assigned")
        ));
        for role in ["art", "voice", "listen"] {
            assert_eq!(task(&board, role, scene)["status"], "waiting");
        }
    }
    Ok(())
}

#[test]
fn parallel_writers_handoff_and_rework_preserve_usage_and_ownership() -> Result<()> {
    let studio = Studio::proposed()?;
    studio.confirm()?;
    let first = studio.send(json!({"op":"take","who":"甲"}))?;
    let a = &first["claimed"];
    let both = studio.send(json!({"op":"take","who":"乙"}))?;
    let b = &both["claimed"];
    assert_ne!(a["id"], b["id"]);
    assert_ne!(a["scene"], b["scene"]);
    for (t, who) in [(a, "甲"), (b, "乙")] {
        assert_eq!(t["role"], "writer");
        assert_eq!(t["assignee"], who);
        assert_eq!(
            task(&both, "writer", t["scene"].as_str().unwrap())["status"],
            "running"
        );
    }
    let scene = a["scene"].as_str().unwrap();
    let other = b["scene"].as_str().unwrap();
    let id = &a["id"];
    studio.request(json!({"op":"take","task":id,"who":"乙"}), false)?;
    let progress = json!({"op":"progress","task":id,"who":"甲","rev":a["rev"],
        "note":"已写首句，待补停顿","inputTokens":100,"outputTokens":20});
    let updating = studio.send(progress.clone())?;
    let revision = &task(&updating, "writer", scene)["rev"];
    assert_ne!(revision, &a["rev"]);
    studio.request(progress, false)?;
    studio.request(
        json!({"op":"release","task":id,"who":"乙","rev":revision,"note":"冒领交接"}),
        false,
    )?;
    let released = studio.send(json!({"op":"release","task":id,"who":"甲","rev":revision,
        "note":"已写首句，交接给下一位编剧"}))?;
    let free = task(&released, "writer", scene);
    assert_ne!(free["rev"], *revision);
    assert_ne!(free["status"], "running");
    studio.send(submit(b, "另一幕台词定稿"))?;
    let resumed = studio.send(json!({"op":"take","task":id,"who":"乙"}))?;
    let claimed = &resumed["claimed"];
    assert_eq!(claimed["id"], *id);
    assert_eq!(claimed["assignee"], "乙");
    assert!(
        claimed["checkpoint"].to_string().contains("已写首句"),
        "{claimed}"
    );
    studio.request(submit(a, "过期版本"), false)?;
    let delivery = submit(claimed, "补好停顿后的台词");
    let complete = studio.send(delivery.clone())?;
    let done = task(&complete, "writer", scene);
    assert_eq!(done["status"], "done");
    assert_eq!(complete["stats"]["done"], 2);
    studio.request(delivery, false)?;
    studio.request(submit(done, "重复交稿"), false)?;

    let change =
        json!({"op":"return","task":id,"rev":done["rev"],"who":"用户","note":"结尾加一句邀请"});
    let returned = studio.send(change.clone())?;
    studio.request(change, false)?;
    assert_ne!(task(&returned, "writer", scene)["status"], "done");
    assert_eq!(task(&returned, "writer", other)["status"], "done");
    assert_eq!(task(&returned, "voice", scene)["status"], "waiting");
    assert_eq!(task(&returned, "art", scene)["status"], "waiting");
    let saved = studio.show()?;
    let stats = &saved["stats"];
    assert_eq!(stats["done"], 1);
    assert_eq!(stats["reworks"], 1);
    assert_eq!(stats["inputTokens"], 100);
    assert_eq!(stats["outputTokens"], 20);
    Ok(())
}

#[test]
fn voice_and_independent_listening_require_evidence_beyond_submission() -> Result<()> {
    let studio = Studio::proposed()?;
    let board = studio.confirm()?;
    let writer = task(&board, "writer", "s1");
    let start = studio.send(json!({"op":"take","who":writer["assignee"],"task":writer["id"]}))?;
    let ready = studio.send(submit(&start["claimed"], "你好。"))?;
    for role in ["art", "voice"] {
        assert!(matches!(
            task(&ready, role, "s1")["status"].as_str(),
            Some("ready" | "assigned")
        ));
        assert_eq!(task(&ready, role, "s2")["status"], "waiting");
    }
    let voice = task(&ready, "voice", "s1");
    let recording = studio.send(json!({"op":"take","task":voice["id"],"who":"戊"}))?;
    studio.request(submit(&recording["claimed"], "缺少录音文件"), false)?;
    assert_eq!(task(&studio.show()?, "listen", "s1")["status"], "waiting");

    // A silent import exercises the pending queue. Never issue a listening receipt.
    let media = studio.0.path().join("素材");
    fs::create_dir_all(&media)?;
    let mut wav = hound::WavWriter::create(
        media.join("test.wav"),
        hound::WavSpec {
            channels: 1,
            sample_rate: 24000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for _ in 0..24000 {
        wav.write_sample(0i16)?;
    }
    wav.finalize()?;
    let bound = studio.send(
        json!({"op":"bind","item":{"title":"测试","project":"test","wideOnly":true,
        "scenes":[{"id":"s1","text":"你好。","audio":"test.wav"},{"id":"s2","text":"第二幕。"}]}}),
    )?;
    assert_eq!(task(&bound, "voice", "s1")["status"], "done");
    let listen = task(&bound, "listen", "s1");
    let pending = studio.send(json!({"op":"take","task":listen["id"],"who":"丁"}))?;
    let audition = &pending["claimed"];
    assert_eq!(audition["role"], "listen");
    assert_eq!(audition["assignee"], "丁");
    studio.request(submit(audition, "没有听审单"), false)?;
    assert_ne!(task(&studio.show()?, "listen", "s1")["status"], "done");
    assert!(!studio.0.path().join("工程/test/配音听审").exists());
    Ok(())
}
