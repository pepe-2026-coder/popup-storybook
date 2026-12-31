//! Best-effort whole-device telemetry. Separate append-only journals let
//! independent editor processes overlap without locking the project draft.
use super::*;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Write},
    process::{Child, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use std::{process::Command, time::Instant};

const INTERVAL: u64 = 2;
const SCOPE: &str =
    "NVIDIA GPU 0 整卡读数，包含其他应用。引擎秒数为可观测阶段的墙钟并集，不含人工时间。";

fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn directory(project: &str) -> Result<PathBuf> {
    let folder = root()?.join("工程").join(archive::label(project)?);
    ensure!(folder.is_dir(), "工程不在本机");
    Ok(folder.join("制片").join("计量"))
}

fn command() -> Command {
    let mut cmd = Command::new("nvidia-smi");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args([
        "--id=0",
        "--query-gpu=name,utilization.gpu,memory.used,memory.total",
        "--format=csv,noheader,nounits",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    cmd
}

fn parse(line: &str) -> Option<V> {
    // Split from the numeric end to preserve names containing punctuation.
    let mut values = line.rsplitn(4, ',').map(str::trim);
    let total = values.next()?.parse::<u64>().ok();
    let memory = values.next()?.parse::<u64>().ok();
    let gpu = values.next()?.parse::<u64>().ok().filter(|n| *n <= 100);
    let device = values.next()?;
    if device.is_empty() || (gpu.is_none() && memory.is_none()) {
        return None;
    }
    Some(json!({"device":device,"gpuPct":gpu,"vramMiB":memory,"vramTotalMiB":total}))
}

fn stop(child: &mut Child) {
    if child.kill().is_ok() {
        let _ = child.wait();
    } else {
        let _ = child.try_wait();
    }
}

pub fn probe() -> V {
    // The explicit device command is bounded. No production job waits for it.
    let read = || -> Option<V> {
        let mut child = command().spawn().ok()?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(exit)) if exit.success() => break,
                Ok(None) if start.elapsed() < Duration::from_secs(2) => {
                    thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    stop(&mut child);
                    return None;
                }
            }
        }
        let mut line = String::new();
        BufReader::new(child.stdout.take()?)
            .read_line(&mut line)
            .ok()?;
        parse(&line)
    };
    let sample = read();
    let mut result = json!({"available":sample.is_some(),"scope":SCOPE,"intervalSec":INTERVAL,
        "device":null,"gpuPct":null,"vramMiB":null,"vramTotalMiB":null});
    if let Some(value) = sample {
        for key in ["device", "gpuPct", "vramMiB", "vramTotalMiB"] {
            result[key] = value[key].clone();
        }
    }
    result
}

fn record(file: &mut File, event: &V) -> Result<()> {
    let mut row = serde_json::to_vec(event)?;
    row.push(b'\n');
    file.write_all(&row)?;
    Ok(())
}

#[must_use = "保留计量句柄直到当前生产阶段结束"]
pub struct Guard {
    child: Option<Child>,
    shutdown: mpsc::Sender<()>,
    file: File,
    started: Instant,
    start_ms: u64,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let end = self
            .start_ms
            .saturating_add(self.started.elapsed().as_millis() as u64);
        let _ = self.shutdown.send(());
        if let Some(child) = self.child.as_mut() {
            stop(child);
        }
        let _ = record(&mut self.file, &json!({"endMs":end}));
    }
}

pub fn start(project: &str, stage: &str) -> Option<Guard> {
    let dir = directory(project).ok()?;
    fs::create_dir_all(&dir).ok()?;
    let start_ms = millis();
    let started = Instant::now();
    // No user-provided name is part of the log filename. Each record is
    // appended with one write; an interrupted final line can be skipped.
    let tmp = tempfile::Builder::new()
        .prefix(&format!("{start_ms}-"))
        .suffix(".jsonl")
        .tempfile_in(dir)
        .ok()?;
    let (created, name) = tmp.keep().ok()?;
    drop(created);
    let mut file = fs::OpenOptions::new().append(true).open(name).ok()?;
    record(&mut file, &json!({"stage":stage,"startMs":start_ms})).ok()?;
    let mut log = file.try_clone().ok()?;
    let (shutdown, rx) = mpsc::channel();
    // One low-frequency streaming query, not a new process for every frame.
    let mut child = command().arg("-l").arg(INTERVAL.to_string()).spawn().ok();
    let stdout = child.as_mut().and_then(|p| p.stdout.take());
    let guard = Guard {
        child,
        shutdown,
        file,
        started,
        start_ms,
    };
    let _ = thread::Builder::new()
        .name("pbook-meter".into())
        .spawn(move || {
            let at = || start_ms.saturating_add(started.elapsed().as_millis() as u64);
            if let Some(out) = stdout {
                for line in BufReader::new(out)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                        return;
                    }
                    if let Some(mut row) = parse(&line) {
                        row["atMs"] = json!(at());
                        let _ = record(&mut log, &row);
                    }
                }
            }
            // GPU telemetry may be unavailable on this computer. Preserve an
            // engine heartbeat so an interrupted job cannot accrue time forever.
            while let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_secs(4))
            {
                let _ = record(&mut log, &json!({"atMs":at()}));
            }
        });
    Some(guard)
}

#[derive(Default)]
struct Values {
    count: u64,
    sum: f64,
    peak: Option<u64>,
}

impl Values {
    fn add(&mut self, x: u64) {
        self.count += 1;
        self.sum += x as f64;
        self.peak = Some(self.peak.unwrap_or(0).max(x));
    }
    fn avg(&self) -> Option<f64> {
        (self.count > 0).then(|| (self.sum * 10. / self.count as f64).round() / 10.)
    }
}

#[derive(Default)]
struct Stats {
    intervals: Vec<(u64, u64)>,
    active: usize,
    interrupted: usize,
    samples: usize,
    gpu: Values,
    memory: Values,
}

impl Stats {
    fn add_sample(&mut self, sample: &V) {
        let gpu = sample["gpuPct"].as_u64();
        let memory = sample["vramMiB"].as_u64();
        if gpu.is_some() || memory.is_some() {
            self.samples += 1;
        }
        if let Some(pct) = gpu {
            self.gpu.add(pct);
        }
        if let Some(mib) = memory {
            self.memory.add(mib);
        }
    }

    fn report(mut self) -> V {
        self.intervals.sort_unstable();
        let mut end = 0;
        let mut duration = 0;
        for &(a, z) in &self.intervals {
            duration += z.saturating_sub(a.max(end));
            end = end.max(z);
        }
        let engine = (!self.intervals.is_empty()).then_some(duration as f64 / 1000.);
        json!({"runs":self.intervals.len(),"active":self.active,"interrupted":self.interrupted,
            "engineSec":engine,"samples":self.samples,"gpuSamples":self.gpu.count,
            "gpuAvgPct":self.gpu.avg(),"gpuPeakPct":self.gpu.peak,
            "vramSamples":self.memory.count,"vramAvgMiB":self.memory.avg(),"vramPeakMiB":self.memory.peak})
    }
}

fn summarize(directory: Option<&Path>, since_ms: u64, now: u64) -> V {
    let mut total = Stats::default();
    let mut stages: BTreeMap<String, Stats> = BTreeMap::new();
    let mut device = V::Null;
    let mut capacity = V::Null;
    let mut latest = 0;
    let files = directory.and_then(|p| fs::read_dir(p).ok());
    for entry in files.into_iter().flatten().flatten() {
        let file = entry.path();
        if file.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok(f) = File::open(&file) else { continue };
        let mut rows = BufReader::new(f)
            .lines()
            .map_while(std::result::Result::ok)
            .filter_map(|line| serde_json::from_str::<V>(&line).ok());
        let Some(header) = rows.next() else { continue };
        let Some(start) = header["startMs"].as_u64() else {
            continue;
        };
        let mut end = None;
        let mut last = start;
        let mut samples = vec![];
        for row in rows {
            if let Some(ms) = row["endMs"].as_u64() {
                end = Some(ms);
                break;
            }
            if let Some(ms) = row["atMs"].as_u64() {
                last = last.max(ms);
                if ms >= since_ms && ms <= now {
                    samples.push(row);
                }
            }
        }
        let active = end.is_none() && now.saturating_sub(last) <= 8000;
        let stop = end.unwrap_or(if active { now } else { last }).min(now);
        let begin = start.max(since_ms);
        if stop < begin {
            continue;
        }
        let stage = stages.entry(txt(&header["stage"]).to_owned()).or_default();
        for stat in [&mut total, &mut *stage] {
            stat.intervals.push((begin, stop));
            stat.active += usize::from(active);
            stat.interrupted += usize::from(!active && end.is_none());
        }
        for sample in samples {
            let ms = sample["atMs"].as_u64().unwrap_or(0);
            if ms > stop {
                continue;
            }
            if ms >= latest && sample["device"].is_string() {
                device = sample["device"].clone();
                capacity = sample["vramTotalMiB"].clone();
                latest = ms;
            }
            total.add_sample(&sample);
            stage.add_sample(&sample);
        }
    }
    let mut report = total.report();
    report["scope"] = json!(SCOPE);
    report["device"] = device;
    report["vramTotalMiB"] = capacity;
    report["intervalSec"] = json!(INTERVAL);
    report["stages"] = json!({});
    for (name, stats) in stages {
        report["stages"][name] = stats.report();
    }
    report
}

pub fn summary(project: &str, since: u64) -> V {
    summarize(
        directory(project).ok().as_deref(),
        since.saturating_mul(1000),
        millis(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_and_partial_device_responses() {
        let m = parse("NVIDIA GeForce RTX 4070 SUPER, 0, 3260, 12282").unwrap();
        assert_eq!(m["gpuPct"], 0);
        assert_eq!(m["vramMiB"], 3260);
        let missing = parse("GPU, [N/A], 110, 1024").unwrap();
        assert!(missing["gpuPct"].is_null());
        assert!(parse("No devices were found").is_none());
    }

    #[test]
    fn clips_at_since_and_merges_overlapping_stages() -> Result<()> {
        let temp = tempfile::tempdir()?;
        for (stage, start, stop, value) in [("tts", 1000, 7000, 30), ("build", 5000, 9000, 60)] {
            let mut file = File::create(temp.path().join(format!("{stage}.jsonl")))?;
            record(&mut file, &json!({"stage":stage,"startMs":start}))?;
            record(&mut file, &json!({"atMs":start,"gpuPct":90,"vramMiB":1000}))?;
            record(
                &mut file,
                &json!({"atMs":stop-1,"gpuPct":value,"vramMiB":4000}),
            )?;
            record(&mut file, &json!({"endMs":stop}))?;
        }
        let r = summarize(Some(temp.path()), 3000, 10000);
        assert_eq!(r["engineSec"], 6.);
        assert_eq!(r["stages"]["tts"]["engineSec"], 4.);
        assert_eq!(r["stages"]["build"]["engineSec"], 4.);
        assert_eq!(r["samples"], 3);
        assert_eq!(r["gpuAvgPct"], 60.);
        assert_eq!(r["gpuPeakPct"], 90);
        assert_eq!(r["vramPeakMiB"], 4000);
        Ok(())
    }

    #[test]
    fn missing_metrics_and_crashed_process_do_not_invent_usage() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let empty = summarize(Some(temp.path()), 0, 50000);
        assert!(empty["engineSec"].is_null());
        let mut file = File::create(temp.path().join("lost.jsonl"))?;
        record(&mut file, &json!({"stage":"export","startMs":1000}))?;
        record(&mut file, &json!({"atMs":4500}))?;
        file.write_all(b"{")?;
        let active = summarize(Some(temp.path()), 0, 5000);
        assert_eq!(active["active"], 1);
        let lost = summarize(Some(temp.path()), 0, 50000);
        assert_eq!(lost["engineSec"], 3.5);
        assert_eq!(lost["interrupted"], 1);
        assert!(lost["gpuAvgPct"].is_null() && lost["vramPeakMiB"].is_null());
        Ok(())
    }
}
