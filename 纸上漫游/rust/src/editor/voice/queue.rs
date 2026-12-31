//! Per-scene recording queue. Neither completion order nor runtime choices
//! participate in speech identity or timeline assembly.
use super::*;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

pub const MAX: usize = 4;
pub fn validate(workers: usize, mode: &str) -> Result<()> {
    ensure!(workers <= MAX, "配音并行数应为 0 至 {MAX}");
    ensure!(matches!(mode, "" | "cpu" | "gpu"), "配音设备为 cpu 或 gpu");
    Ok(())
}
fn capacity(cpus: usize, request: usize) -> (usize, usize) {
    let automatic = if cpus >= 8 { 2 } else { 1 };
    let width = if request == 0 { automatic } else { request };
    (width, automatic.max(width))
}
fn priority(takes: &[V], cached: &[bool]) -> Vec<usize> {
    let mut pending: Vec<usize> = (0..takes.len()).filter(|&i| !cached[i]).collect();
    pending.sort_by_key(|&i| std::cmp::Reverse(txt(&takes[i]["text"]).chars().count()));
    pending
}
fn seconds(s: Instant) -> f64 {
    (s.elapsed().as_secs_f64() * 1000.).round() / 1000.
}
fn progress(path: &Path, state: &mut V, start: Instant) -> Result<()> {
    state["elapsedSec"] = json!(seconds(start));
    save(
        &path.with_extension("progress"),
        &serde_json::to_vec(state)?,
    )
}
pub fn usable(path: &Path) -> bool {
    audio::length(path).is_ok()
        && hound::WavReader::open(path).is_ok_and(|r| {
            let bytes = r.spec().bits_per_sample.div_ceil(8) as u64 * r.len() as u64;
            path.metadata().is_ok_and(|m| m.len() >= bytes + 44)
        })
}
fn permits(root: &Path, count: usize, limit: usize) -> Result<Vec<fs::File>> {
    fs::create_dir_all(root)?;
    let mut result = Vec::new();
    for n in 0..limit {
        if let Some(lock) = job_lock(&root.join(format!("voice-{n}")))? {
            result.push(lock);
            if result.len() == count {
                break;
            }
        }
    }
    Ok(result)
}

pub(super) fn run(dir: &Path, task: &Path, spec: &V, request: usize) -> Result<V> {
    let start = Instant::now();
    let mode = device("")?["device"].clone();
    let gpu = mode == "gpu";
    let base = root()?;
    let takes = arr(&spec["takes"]);
    let cpus = thread::available_parallelism().map_or(4, |c| c.get());
    let (width, limit) = capacity(cpus, request);
    let slots = base.join("工程/.索引/配音并发");
    let mut state = json!({"state":"running","phase":"queued","device":mode,"workers":0,
        "requested":request,"total":takes.len(),"active":{},"failed":[],"recorded":0,
        "audioSec":0.0,"events":[]});
    progress(task, &mut state, start)?;
    let paths = takes
        .iter()
        .map(|t| -> Result<PathBuf> { Ok(dir.join(format!("{}.wav", label(txt(&t["id"]))?))) })
        .collect::<Result<Vec<_>>>()?;
    let (leases, pending) = loop {
        let cached: Vec<_> = paths.iter().map(|p| usable(p)).collect();
        let pending = priority(takes, &cached);
        if pending.is_empty() {
            break (vec![], pending);
        }
        let leases = permits(&slots, width.min(pending.len()), limit)?;
        if !leases.is_empty() {
            break (leases, pending);
        }
        thread::sleep(Duration::from_millis(300));
    };
    let lanes = leases.len();
    let threads = (cpus / lanes.max(1)).clamp(1, 6);
    state["workers"] = json!(lanes);
    state["threadsPerWorker"] = json!(threads);
    state["cachedTakes"] = json!(takes.len() - pending.len());
    state["phase"] = json!("recording");
    state["queueSec"] = json!(seconds(start));
    progress(task, &mut state, start)?;
    let shared = Mutex::new(state);
    let cursor = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<()> {
        let mut jobs = vec![];
        for (lane, permit) in leases.into_iter().enumerate() {
            let lane = (lane + 1).to_string();
            let state = &shared;
            let cursor = &cursor;
            let pending = &pending;
            let paths = &paths;
            let base = &base;
            let lane_name = format!("narration-{lane}");
            let record_lane = move || -> Result<()> {
                let _slot = permit;
                let mut engine = None;
                while let Some(&index) = pending.get(cursor.fetch_add(1, Ordering::Relaxed)) {
                    let t = &takes[index];
                    let scene = spec["scenes"]
                        .get(index)
                        .and_then(V::as_str)
                        .unwrap_or(txt(&t["id"]));
                    let path = &paths[index];
                    let since = seconds(start);
                    {
                        let mut s = state.lock().map_err(|_| anyhow!("录音状态中断"))?;
                        s["active"][&lane] = json!({"scene":scene,"sinceSec":since});
                        progress(task, &mut s, start)?;
                    }
                    let mut acquired = None;
                    let mut load_sec = 0.;
                    let output = (|| -> Result<Option<f64>> {
                        // Different partial and full batches can share a take.
                        let guard = fs::OpenOptions::new()
                            .create(true)
                            .truncate(false)
                            .read(true)
                            .write(true)
                            .open(path.with_extension("wav.lock"))?;
                        guard.lock()?;
                        acquired = Some(seconds(start));
                        if usable(path) {
                            return Ok(None);
                        }
                        if engine.is_none() {
                            let loading = Instant::now();
                            engine = Some(engine::Engine::load(
                                engine::Pack::locate(base),
                                gpu,
                                threads,
                            )?);
                            load_sec = seconds(loading);
                        }
                        render_take(dir, t, engine.as_mut().unwrap(), gpu).map(Some)
                    })();
                    let mut s = state.lock().map_err(|_| anyhow!("录音状态中断"))?;
                    s["active"].as_object_mut().unwrap().remove(&lane);
                    let mut event = json!({"scene":scene,"lane":lane,"start":since,"end":seconds(start),
                        "acquired":acquired,"modelLoadSec":load_sec});
                    let init_failed = output.is_err() && engine.is_none();
                    match output {
                        Ok(Some(len)) => {
                            event["audioSec"] = json!(len);
                            s["recorded"] = json!(s["recorded"].as_u64().unwrap() + 1);
                            let ms = ((s["audioSec"].as_f64().unwrap() + len) * 1000.).round();
                            s["audioSec"] = json!(ms / 1000.);
                        }
                        Ok(None) => {
                            event["cached"] = json!(true);
                            s["cachedTakes"] = json!(s["cachedTakes"].as_u64().unwrap() + 1);
                        }
                        Err(e) => {
                            let error = json!({"scene":scene,"reason":format!("{e:#}")});
                            s["failed"].as_array_mut().unwrap().push(error);
                            event["failed"] = json!(true);
                        }
                    }
                    s["events"].as_array_mut().unwrap().push(event);
                    progress(task, &mut s, start)?;
                    if init_failed {
                        break;
                    }
                }
                Ok(())
            };
            jobs.push(
                thread::Builder::new()
                    .name(lane_name)
                    .spawn_scoped(scope, record_lane)?,
            );
        }
        for j in jobs {
            j.join().map_err(|_| anyhow!("配音线程中断"))??
        }
        Ok(())
    })?;
    let mut state = shared.into_inner().map_err(|_| anyhow!("录音状态中断"))?;
    let ready = paths.iter().filter(|p| usable(p)).count();
    state["ready"] = json!(ready);
    if ready == takes.len() {
        state["state"] = json!("done");
    } else {
        state["state"] = json!("failed");
        let first = &state["failed"][0];
        state["reason"] = json!(format!(
            "缺少 {} 幕录音。{} {}。重提同一稿可续录",
            takes.len() - ready,
            txt(&first["scene"]),
            txt(&first["reason"])
        ));
    }
    state["phase"] = state["state"].clone();
    state["elapsedSec"] = json!(seconds(start));
    Ok(state)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plan_keeps_timeline_and_skips_cached() {
        let takes = json!([{"text":"短"},{"text":"已完成的长台词"},{"text":"一个长句"}]);
        assert_eq!(priority(arr(&takes), &[false, true, false]), vec![2, 0]);
        assert_eq!(capacity(20, 0), (2, 2));
        assert_eq!(capacity(4, 0), (1, 1));
        assert!(validate(5, "cpu").is_err());
    }
    #[test]
    fn rejects_truncated_recording() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("take.wav");
        let mut audio = wav(&[0.1; 300])?;
        fs::write(&path, &audio)?;
        assert!(usable(&path));
        audio.truncate(48);
        fs::write(&path, audio)?;
        assert!(!usable(&path));
        Ok(())
    }

    #[test]
    fn shared_slots_released_on_exit() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let locks = permits(tmp.path(), 2, 2)?;
        assert_eq!(locks.len(), 2);
        assert!(permits(tmp.path(), 2, 2)?.is_empty());
        drop(locks);
        assert_eq!(permits(tmp.path(), 1, 2)?.len(), 1);
        Ok(())
    }
}
