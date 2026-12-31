//! Read-only list scheduling. A worker can do one job at a time across all
//! roles. Unclaimed jobs share one lane per role until someone takes them.
use super::*;
use std::collections::BTreeMap;

fn positive(v: &V) -> Option<f64> {
    v.as_f64().filter(|x| *x > 0. && x.is_finite())
}

fn measured(task: &V) -> Option<f64> {
    // Never treat cumulative time from multiple attempts as one clean take.
    positive(&task["actualSec"]).or_else(|| {
        if task["status"] == "done" && task["attempts"] == 1 {
            positive(&task["spentSec"])
        } else {
            None
        }
    })
}

fn median(sorted: &[f64]) -> Option<f64> {
    let n = sorted.len();
    if n == 0 {
        return None;
    }
    Some(sorted[(n - 1) / 2] * 0.5 + sorted[n / 2] * 0.5)
}

fn elapsed(t: &V, now: u64) -> f64 {
    let prior = math(t, "attemptSec", 0.).max(0.);
    if t["status"] == "running" {
        let wall = t["startedAt"]
            .as_u64()
            .map_or(0, |start| now.saturating_sub(start));
        prior + wall as f64
    } else {
        prior
    }
}

#[derive(Default)]
struct Job {
    lane: usize,
    duration: f64,
    priority: u8,
    ready_after: f64,
    finish: f64,
    previous: Option<usize>,
    children: Vec<usize>,
    pending: usize,
    scheduled: bool,
    unknown: bool,
}

pub(super) fn estimate(tasks: &[V], now: u64) -> V {
    let mut history: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut roles = json!({});
    let mut samples = 0;
    for t in tasks {
        let role = txt(&t["role"]);
        let row = history.entry(role).or_default();
        if let Some(sec) = measured(t) {
            row.push(sec);
            samples += 1;
        }
    }
    for (&role, times) in &mut history {
        times.sort_by(f64::total_cmp);
        roles[role] = json!({"samples":times.len(),"medianSec":median(times)});
    }

    let mut index = HashMap::new();
    let mut lanes = HashMap::new();
    let mut jobs: Vec<Job> = (0..tasks.len()).map(|_| Job::default()).collect();
    let mut overdue = vec![];
    let mut baselines = 0;
    let mut invalid = false;
    for (i, t) in tasks.iter().enumerate() {
        let id = txt(&t["id"]);
        if id.is_empty() || index.insert(id, i).is_some() {
            invalid = true;
        }
        let job = &mut jobs[i];
        job.priority = match txt(&t["status"]) {
            "done" => {
                job.scheduled = true;
                continue;
            }
            "running" => 0,
            "assigned" => 1,
            "ready" => 2,
            "waiting" => 3,
            _ => {
                invalid = true;
                4
            }
        };
        let role = txt(&t["role"]);
        let agent = txt(&t["assignee"]).trim();
        let key = if agent.is_empty() {
            (false, role)
        } else {
            (true, agent)
        };
        let next = lanes.len();
        job.lane = *lanes.entry(key).or_insert(next);
        let times = &history[role];
        let observed = measured(t).or_else(|| median(times));
        let baseline = positive(&t["estimateSec"]);
        baselines += usize::from(observed.is_none() && baseline.is_some());
        let expected = observed.or(baseline);
        let spent = elapsed(t, now);
        if let Some(total) = expected {
            if total > spent {
                job.duration = total - spent;
                continue;
            }
            overdue.push(id);
            // Once the expected finish has passed, use only historical runs
            // longer than the current one. Never declare a running job done.
            let longer = &times[times.partition_point(|&s| s <= spent)..];
            if let Some(revised) = median(longer) {
                job.duration = revised - spent;
                continue;
            }
        }
        job.unknown = true;
    }

    let mut ready = vec![];
    for (i, t) in tasks.iter().enumerate() {
        if jobs[i].scheduled {
            continue;
        }
        for dep in arr(&t["deps"]) {
            match index.get(txt(dep)).copied() {
                Some(d) if jobs[d].scheduled => continue,
                Some(d) => jobs[d].children.push(i),
                None => invalid = true,
            }
            jobs[i].pending += 1;
        }
        if jobs[i].pending == 0 {
            ready.push(i);
        }
    }

    // Pick the earliest *feasible* start. Queuing a future join too early
    // would leave an idle gap in a lane that could do other work meanwhile.
    let mut last: Vec<Option<usize>> = vec![None; lanes.len()];
    let mut tail = None;
    let mut end = 0.;
    while !ready.is_empty() {
        let start = |i: usize| {
            let j = &jobs[i];
            j.ready_after
                .max(last[j.lane].map_or(0., |p| jobs[p].finish))
        };
        let pos = (0..ready.len())
            .min_by(|&a, &b| {
                let (i, j) = (ready[a], ready[b]);
                start(i)
                    .total_cmp(&start(j))
                    .then_with(|| jobs[i].priority.cmp(&jobs[j].priority))
                    .then_with(|| i.cmp(&j))
            })
            .unwrap();
        let i = ready.swap_remove(pos);
        let finish = start(i) + jobs[i].duration;
        let lane = jobs[i].lane;
        if let Some(p) = last[lane] {
            if jobs[p].finish > jobs[i].ready_after {
                jobs[i].previous = Some(p);
            }
        }
        jobs[i].scheduled = true;
        jobs[i].finish = finish;
        last[lane] = Some(i);
        for next in std::mem::take(&mut jobs[i].children) {
            let child = &mut jobs[next];
            if finish > child.ready_after {
                child.ready_after = finish;
                child.previous = Some(i);
            }
            child.pending -= 1;
            if child.pending == 0 {
                ready.push(next);
            }
        }
        if finish > end {
            end = finish;
            tail = Some(i);
        }
    }
    let mut critical = vec![];
    while let Some(i) = tail {
        critical.push(&tasks[i]["id"]);
        tail = jobs[i].previous;
    }
    critical.reverse();
    let mut unknown = vec![];
    let mut blocked = vec![];
    for (i, j) in jobs.iter().enumerate() {
        if j.unknown || !j.scheduled {
            unknown.push(&tasks[i]["id"]);
        }
        if !j.scheduled {
            blocked.push(&tasks[i]["id"]);
        }
    }
    let known = end.ceil() as u64;
    let complete = !tasks.is_empty() && !invalid && unknown.is_empty() && end.is_finite();
    let remaining = complete.then_some(known);
    let finish = remaining.and_then(|n| now.checked_add(n));
    json!({
        "remainingSec":remaining,"knownSec":known,"finishAt":finish,
        "samples":samples,"roles":roles,"baselines":baselines,
        "unknown":unknown,"overdue":overdue,"blocked":blocked,
        "invalid":invalid || !blocked.is_empty(),"critical":critical,
        "basis":"优先用本任务上次有效耗时，再用同岗位实测中位数，缺实测才用基线。扣除本轮已耗时，超时后仅参考更长的实测。按依赖汇合，同人串行，未派工按岗位排队。knownSec 和关键路径仅计可排程的已知耗时，缺依据或依赖异常时不报完成时间。"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumed_task_counts_prior_attempt_time_and_prefers_observations() {
        let t = json!([
            {"id":"past","role":"配","status":"done","actualSec":20},
            {"id":"now","role":"配","status":"running","attemptSec":6,"startedAt":96,"estimateSec":60}
        ]);
        let result = estimate(arr(&t), 100);
        assert_eq!(result["remainingSec"], 10);
        assert_eq!(result["baselines"], 0);
    }

    #[test]
    fn shares_worker_across_roles_and_joins_independent_lanes() {
        let t = json!([
            {"id":"a","role":"画","status":"running","assignee":"甲","estimateSec":15,"startedAt":95},
            {"id":"b","role":"验","status":"assigned","assignee":"甲","estimateSec":7},
            {"id":"c","role":"配","status":"ready","estimateSec":6},
            {"id":"d","role":"配","status":"ready","estimateSec":9},
            {"id":"e","role":"剪","status":"waiting","estimateSec":3,"deps":["b","d"]}
        ]);
        let x = estimate(arr(&t), 100);
        assert_eq!(x["remainingSec"], 20);
        assert_eq!(x["finishAt"], 120);
        assert_eq!(x["critical"], json!(["a", "b", "e"]));
        assert_eq!(x["baselines"], 5);
    }

    #[test]
    fn dependencies_do_not_reserve_idle_workers() {
        let t = json!([
            {"id":"a","role":"配","status":"ready","estimateSec":15},
            {"id":"b","role":"听","status":"waiting","estimateSec":5,"deps":["a"]},
            {"id":"c","role":"听","status":"ready","estimateSec":4}
        ]);
        assert_eq!(estimate(arr(&t), 0)["remainingSec"], 20);
    }

    #[test]
    fn measures_median_and_handles_overruns_with_no_fabricated_eta() {
        let mut t = json!([
            {"id":"s1","role":"配","status":"done","actualSec":10},
            {"id":"s2","role":"配","status":"done","actualSec":30},
            {"id":"s3","role":"配","status":"done","attempts":2,"spentSec":120},
            {"id":"x","role":"配","status":"running","attemptSec":23,"spentSec":90}
        ]);
        let x = estimate(arr(&t), 100);
        assert_eq!(x["remainingSec"], 7);
        assert_eq!(x["samples"], 2);
        assert_eq!(x["overdue"], json!(["x"]));
        t[3]["attemptSec"] = json!(33);
        let y = estimate(arr(&t), 100);
        assert!(y["remainingSec"].is_null() && y["finishAt"].is_null());
        assert_eq!(y["unknown"], json!(["x"]));
    }

    #[test]
    fn partial_missing_and_cyclic_graphs_have_no_finish_time() {
        let t = json!([
            {"id":"x","role":"配","status":"ready"},
            {"id":"y","role":"剪","status":"waiting","estimateSec":4,"deps":["x"]},
            {"id":"a","role":"画","status":"waiting","estimateSec":10,"deps":["b"]},
            {"id":"b","role":"画","status":"waiting","estimateSec":5,"deps":["a"]},
            {"id":"z","role":"画","status":"waiting","estimateSec":5,"deps":["gone"]}
        ]);
        let result = estimate(arr(&t), 100);
        assert_eq!(result["knownSec"], 4);
        assert_eq!(result["unknown"], json!(["x", "a", "b", "z"]));
        assert!(result["finishAt"].is_null());
        assert!(estimate(&[], 100)["remainingSec"].is_null());
        assert_eq!(
            estimate(&[json!({"id":"ok","status":"done"})], 100)["remainingSec"],
            0
        );
    }
}
