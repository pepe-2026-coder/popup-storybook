//! Integration checks use an isolated app home. Never touch the public shelf.
use pbook_core::{archive, audio, get, json, Result, V};
use std::{fs, path::Path, process::Command};
fn invoke(home: &Path, args: &[&str], ok: bool) -> Result<V> {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let paths = std::env::join_paths(std::iter::once(app.join("bin")).chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ))?;
    let out = Command::new(env!("CARGO_BIN_EXE_pbook-editor"))
        .env("PATH", paths)
        .env("PBOOK_HOME", home)
        .env("PBOOK_TTS_MODEL", home.join("no-model"))
        .current_dir(home)
        .args(args)
        .output()?;
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    if !ok {
        assert!(!out.stderr.is_empty() || !out.stdout.is_empty(), "{args:?}");
        return Ok(
            json!({"error":format!("{}{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr))}),
        );
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}
#[test]
fn failed_take_recovery_and_cache_identity() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let p = tmp.path();
    let script = json!({"project":"partial","title":"录音测试","scenes":[
        {"id":"s1","text":"短句。"},{"id":"s2","text":"另一句长台词。"},
        {"id":"s3","text":"静音","silent":true},{"id":"s4","text":"已有","audio":"import.wav"}]});
    fs::write(p.join("test.json"), serde_json::to_vec(&script)?)?;
    let cmd = ["record", "test.json", "--workers", "2", "--wait"];
    invoke(p, &cmd, false)?;
    let status = invoke(p, &["status", "partial", "--details"], true)?;
    assert_eq!(status["state"], "failed");
    assert_eq!(status["total"], 2);
    assert_eq!(status["failed"].as_array().unwrap().len(), 2);
    let f = p
        .join("工程/partial/jobs")
        .join(format!("{}.json", status["job"].as_str().unwrap()));
    let spec = get(&f)?;
    assert_eq!(spec["scenes"], json!(["s1", "s2"]));
    for i in 0..2 {
        let key = spec["takes"][i]["id"].as_str().unwrap();
        let path = p.join("素材/讲述/partial").join(format!("{key}.wav"));
        let mut w = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 24000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        w.write_sample(120i16)?;
        w.finalize()?;
        if i == 0 {
            invoke(p, &cmd, false)?;
            let retry = invoke(p, &["status", "partial"], true)?;
            assert_eq!(retry["cachedTakes"], 1);
            assert_eq!(retry["failed"][0]["scene"], "s2");
        }
    }
    let cached = invoke(
        p,
        &["record", "test.json", "--workers", "1", "--wait"],
        true,
    )?;
    assert_eq!(cached["cached"], true);
    assert_eq!(cached["ready"], 2);
    invoke(p, &["record", "test.json", "--workers", "5"], false)?;
    Ok(())
}

#[test]
fn unreviewed_and_recalled_takes_block_mixing() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let media = home.join("素材");
    fs::create_dir_all(&media)?;
    let wav = media.join("silent.wav");
    let write = |value: i16| -> Result<()> {
        let mut w = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: 24000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for _ in 0..48000 {
            w.write_sample(value)?;
        }
        w.finalize()?;
        Ok(())
    };
    write(0)?;
    let mut b = json!({"project":"voice-test","title":"听审测试","scenes":[
        {"id":"a","audio":"silent.wav","text":"你好。"},
        {"id":"b","audio":"silent.wav","text":"再见。"},
        {"id":"z","silent":true,"text":"停一下。"}]});
    let script = home.join("test.json");
    fs::write(&script, serde_json::to_vec(&b)?)?;
    let card = invoke(home, &["listen", "test.json", "a"], true)?;
    let stamp = card["stamp"].as_str().unwrap();
    assert_eq!(card["state"], "pending");
    assert!(!home.join("工程/voice-test/配音听审").exists());
    let proof = ["proof", "test.json", "--mix", "--scene", "a"];
    let err = invoke(home, &proof, false)?;
    assert!(
        err["error"].as_str().unwrap().contains("待听 2 幕"),
        "{err}"
    );
    invoke(
        home,
        &[
            "listen",
            "test.json",
            "a",
            "--stamp",
            stamp,
            "--decision",
            "pass",
        ],
        false,
    )?;
    let mut args = [
        "listen",
        "test.json",
        "a",
        "--stamp",
        stamp,
        "--decision",
        "reject",
        "--reviewer",
        "test",
        "--rhythm",
        "全段静音无法判断停顿",
        "--quality",
        "整段无声请修复缺失音轨",
    ];
    assert_eq!(invoke(home, &args, true)?["state"], "rejected");
    args[6] = "pass";
    invoke(home, &args, false)?;
    let board = invoke(home, &["crew", "test.json"], true)?;
    assert_eq!(board["listening"]["pending"], 1);
    assert_eq!(board["listening"]["rejected"], 1);
    assert_eq!(board["parallel"]["listen"], json!(["b"]));
    assert_eq!(board["parallel"]["retake"], json!(["a"]));
    assert_eq!(board["join"]["canMix"], false);
    assert!(invoke(home, &proof, false)?["error"]
        .as_str()
        .unwrap()
        .contains("退回 1 幕"));
    write(1)?;
    let next = invoke(home, &["listen", "test.json", "a"], true)?;
    assert_ne!(next["stamp"], stamp);
    assert_eq!(next["state"], "pending");
    invoke(home, &args, false)?;
    b["scenes"][0]["text"] = json!("新台词");
    fs::write(&script, serde_json::to_vec(&b)?)?;
    assert_ne!(
        invoke(home, &["listen", "test.json", "a"], true)?["stamp"],
        next["stamp"]
    );
    b["narration"] = json!("silent.wav");
    b["scenes"] =
        json!([{"id":"a","seconds":0.99,"text":"一。"},{"id":"b","seconds":1,"text":"二。"}]);
    fs::write(&script, serde_json::to_vec(&b)?)?;
    let part = invoke(home, &["listen", "test.json", "b"], true)?;
    assert_eq!(part["fromSec"], 1.);
    assert_eq!(part["toSec"], 2.);
    Ok(())
}

#[test]
#[ignore = "needs NVIDIA HEVC NVENC and the public ffmpeg executable"]
fn hevc_native_export() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let p = tmp.path();
    fs::create_dir_all(p.join("thumbs"))?;
    let frame = include_bytes!("../assets/back.jpg");
    for name in ["cover.jpg", "thumbs/wide-0.jpg", "sky.jpg"] {
        fs::write(p.join(name), frame)?;
    }
    let script = json!({"title":"HEVC校验","wideOnly":true,"fps":24,"assets":{},"skies":{"bg":"sky.jpg"},
        "shots":[{"sky":"bg","duration":1.5,"layers":[]}]});
    let (timeline, manifest) = audio::plan(&script, p)?;
    fs::create_dir_all(p.join("工程/HEVC校验"))?;
    let output = p.join("sample.pbook");
    archive::pack(p, p, &output, manifest, &timeline, &script)?;
    let cmd = [
        "export",
        "sample.pbook",
        "--mode",
        "wide",
        "--short",
        "1080",
        "--progress",
        "--encoder",
        "hevc",
    ];
    let first = invoke(p, &cmd, true)?;
    assert_eq!(first["encoding"]["wide"]["encoder"], "hevc_nvenc");
    let mov = fs::read(first["files"]["wide"].as_str().unwrap())?;
    assert!(mov.windows(4).any(|q| q == b"hvc1"));
    assert_eq!(first["encoding"]["wide"]["bytes"], mov.len());
    let video = get(&p.join("工程/HEVC校验/视频进度.json"))?;
    assert_eq!(video["phase"], "done");
    assert_eq!(video["done"], 36);
    assert_eq!(video["view"], "wide");
    assert_eq!(invoke(p, &cmd, true)?["cached"], true);
    Ok(())
}
