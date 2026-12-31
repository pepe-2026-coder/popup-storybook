use pbook_core::{archive, audio, json, Result};

#[cfg(windows)]
#[test]
fn opus_voice_preserves_timeline_and_odd_sample_counts() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut story = json!({"title":"旁白切点","fps":24,"wideOnly":true,"compactVoice":true,
        "narration":[{"file":"b.wav","at":0.25},{"file":"a.wav","at":1.3},{"file":"b.wav","at":2.5}],
        "assets":{},"skies":{},"shots":[{"duration":4}]});
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 24000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let pieces = [("a.wav", 24001u32), ("b.wav", 21471)];
    for (name, n) in pieces {
        let mut w = hound::WavWriter::create(dir.join(name), spec)?;
        for i in 0..n {
            w.write_sample(((i as f32 * 0.11).sin() * 5000.) as i16)?;
        }
        w.finalize()?;
    }
    let (timeline, manifest) = audio::plan(&story, dir)?;
    std::fs::create_dir(dir.join("thumbs"))?;
    std::fs::write(dir.join("cover.jpg"), b"cover")?;
    std::fs::write(dir.join("thumbs/wide-0.jpg"), b"thumb")?;
    let out = dir.join("opus.pbook");
    archive::pack(dir, dir, &out, manifest.clone(), &timeline, &story)?;
    let extracted = dir.join("roundtrip");
    let m = archive::verify(&out, Some(&extracted))?;
    assert_eq!(m["voiceStorage"]["samples"], json!([24001, 21471]));
    for (name, n) in pieces {
        let mut wav = hound::WavReader::open(extracted.join(name))?;
        assert_eq!(wav.spec(), spec);
        assert_eq!(wav.duration(), n);
        assert!(wav
            .samples::<i16>()
            .any(|x| x.unwrap().unsigned_abs() > 3000));
    }
    assert_eq!(
        audio::plan(&timeline, &extracted)?.1["frames"],
        manifest["frames"]
    );
    story["compactVoice"] = json!(false);
    let pcm = dir.join("pcm.pbook");
    archive::pack(dir, dir, &pcm, manifest, &timeline, &story)?;
    assert!(archive::verify(&pcm, None)?["voiceStorage"].is_null());
    Ok(())
}

#[test]
fn thirty_minutes_round_trip_and_extra_frame_rejected() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut story = json!({"title":"长卷边界","fps":24,"assets":{},"skies":{},"shots":[
        {"duration":900}, {"duration":900}
    ]});
    let (timeline, manifest) = audio::plan(&story, dir)?;
    assert_eq!(manifest["frames"], 43_200);
    assert_eq!(manifest["chapters"][1]["start"], 900.0);
    std::fs::create_dir(dir.join("thumbs"))?;
    std::fs::write(dir.join("cover.jpg"), b"cover")?;
    for mode in ["wide", "tall"] {
        for shot in 0..2 {
            std::fs::write(dir.join(format!("thumbs/{mode}-{shot}.jpg")), b"thumb")?;
        }
    }
    let out = dir.join("long.pbook");
    archive::pack(dir, dir, &out, manifest, &timeline, &story)?;
    assert_eq!(archive::verify(&out, None)?["seconds"], 1800.0);
    story["wideOnly"] = json!(true);
    let (wide, details) = audio::plan(&story, dir)?;
    let horizontal = dir.join("wide.pbook");
    archive::pack(dir, dir, &horizontal, details, &wide, &story)?;
    let checked = archive::verify(&horizontal, None)?;
    assert_eq!(checked["wideOnly"], true);
    assert_eq!(checked["trail"], false);
    assert!(checked["files"]["thumbs/tall-0.jpg"].is_null());
    assert!(checked["files"]["thumbs/wide-1.jpg"].is_string());
    story["shots"][1]["duration"] = json!(900.0 + 1.0 / 24.0);
    assert!(audio::plan(&story, dir).is_err());
    Ok(())
}
