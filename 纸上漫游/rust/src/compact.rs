//! Optional Windows speech storage. Timeline paths, sample counts and FX stay unchanged.
use super::*;
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::io::{BufReader, BufWriter, Read, Write};
use std::process::Command;

pub const KEY: &str = "narration.opus";
const RATE: u64 = 24000;
const PAD: u64 = RATE / 8;
const LIMIT: u64 = MAX_BOOK_SECONDS as u64 * RATE;
const SPEC: WavSpec = WavSpec {
    channels: 1,
    sample_rate: RATE as u32,
    bits_per_sample: 16,
    sample_format: SampleFormat::Int,
};

fn tool() -> Result<Command> {
    let exe = root()?.join("bin/ffmpeg.exe");
    ensure!(
        cfg!(windows) && exe.is_file(),
        "紧凑旁白需要 Windows 公共播放器和 bin/ffmpeg.exe"
    );
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args([
        "-nostdin",
        "-loglevel",
        "error",
        "-xerror",
        "-protocol_whitelist",
        "file",
    ]);
    Ok(cmd)
}

// Order comes exclusively from the validated timeline, never from archive metadata.
pub fn paths(t: &V) -> Result<Vec<String>> {
    let mut files = Vec::new();
    for part in many(&t["narration"]) {
        let path = txt(&part["file"]);
        archive::safe(path)?;
        ensure!(path.to_ascii_lowercase().ends_with(".wav"), "讲述需 WAV");
        files.push(path.to_owned());
    }
    files.sort();
    files.dedup();
    ensure!(
        (1..=180).contains(&files.len()),
        "紧凑旁白需要 1 到 180 段讲述"
    );
    Ok(files)
}

pub fn encode(base: &Path, paths: &[String]) -> Result<(V, Vec<u8>)> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("speech.raw");
    let output = tmp.path().join(KEY);
    let mut raw = BufWriter::new(fs::File::create_new(&input)?);
    let mut sizes = Vec::new();
    let mut total = 0;
    for name in paths {
        let mut wav = WavReader::open(archive::exists(base, name)?)?;
        ensure!(
            wav.spec() == SPEC,
            "紧凑旁白仅接受 24 kHz、单声道、16 位 PCM 讲述 {name}"
        );
        let n = wav.duration() as u64;
        total += n;
        ensure!(n > 0 && total <= LIMIT, "紧凑旁白时长越界");
        sizes.push(n);
        for sample in wav.samples::<i16>() {
            raw.write_all(&sample?.to_le_bytes())?;
        }
        // Protect both sides of each cut from codec pre-echo.
        raw.write_all(&[0; (PAD * 2) as usize])?;
    }
    raw.flush()?;
    drop(raw);
    let result = tool()?
        .args(["-f", "s16le", "-ar", "24000", "-ac", "1", "-i"])
        .arg(input)
        .args([
            "-map_metadata",
            "-1",
            "-c:a",
            "libopus",
            "-application",
            "audio",
            "-b:a",
            "32k",
            "-vbr",
            "on",
            "-compression_level",
            "10",
            "-f",
            "opus",
        ])
        .arg(&output)
        .output()?;
    ensure!(
        result.status.success(),
        "压缩讲述失败 {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok((
        json!({"codec":"opus32-v1","samples":sizes}),
        fs::read(output)?,
    ))
}

pub fn samples(info: &V, count: usize) -> Result<Vec<u64>> {
    let list = arr(&info["samples"]);
    ensure!(
        info["codec"] == "opus32-v1" && list.len() == count,
        "紧凑旁白清单不匹配"
    );
    let mut total = 0;
    list.iter()
        .map(|x| {
            let n = x.as_u64().context("讲述采样数")?;
            ensure!(n > 0 && n <= LIMIT - total, "紧凑旁白采样数越界");
            total += n;
            Ok(n)
        })
        .collect()
}

pub fn decode(dir: &Path, paths: &[String], sizes: &[u64], bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.starts_with(b"OggS") && paths.len() == sizes.len(),
        "紧凑旁白格式错误"
    );
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join(KEY);
    let output = tmp.path().join("speech.raw");
    fs::write(&input, bytes)?;
    let expected = (sizes.iter().sum::<u64>() + PAD * sizes.len() as u64) * 2;
    let result = tool()?
        .args(["-f", "ogg", "-c:a", "libopus", "-threads", "1", "-i"])
        .arg(input)
        .args([
            "-map", "0:a:0", "-vn", "-sn", "-dn", "-f", "s16le", "-ar", "24000", "-ac", "1", "-fs",
        ])
        .arg((expected + 8192).to_string())
        .arg(&output)
        .output()?;
    ensure!(
        result.status.success() && output.metadata()?.len() == expected,
        "解码旁白失败或长度不符"
    );
    let mut raw = BufReader::new(fs::File::open(output)?);
    for (name, &count) in paths.iter().zip(sizes) {
        let file = dir.join(name);
        fs::create_dir_all(file.parent().context("讲述目录")?)?;
        let mut wav = WavWriter::new(BufWriter::new(fs::File::create_new(file)?), SPEC)?;
        let mut v = [0; 2];
        for _ in 0..count {
            raw.read_exact(&mut v)?;
            wav.write_sample(i16::from_le_bytes(v))?;
        }
        wav.finalize()?;
        raw.read_exact(&mut [0; (PAD * 2) as usize])?;
    }
    Ok(())
}
