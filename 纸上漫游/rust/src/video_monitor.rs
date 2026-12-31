//! One small live status file per project shared by the editor and the player.
//! Telemetry must never fail an export or write to a portable player's shelf.
use super::*;
use std::time::SystemTime;

pub struct Monitor {
    state: V,
    path: Option<PathBuf>,
    start: Instant,
    last: Option<Instant>,
}
impl Monitor {
    pub fn new(manifest: &V) -> Self {
        let project = manifest["project"]
            .as_str()
            .unwrap_or(txt(&manifest["title"]));
        let path = root()
            .ok()
            .zip(archive::label(project).ok())
            .and_then(|(dir, name)| {
                let folder = dir.join("工程").join(name);
                folder.is_dir().then(|| folder.join("视频进度.json"))
            });
        Self {
            path,
            start: Instant::now(),
            state: json!({}),
            last: None,
        }
    }
    fn save(&mut self, phase: &str) {
        let Some(path) = self.path.as_ref() else {
            return;
        };
        self.state["phase"] = json!(phase);
        self.state["elapsedSec"] = json!(self.start.elapsed().as_secs());
        self.state["updatedAt"] = json!(SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs());
        self.last = Some(Instant::now());
        let _ = archive::save(path, self.state.to_string().as_bytes());
    }
    pub fn update(&mut self, tall: bool, plan: Plan, stage: Progress) {
        if self.path.is_none() {
            return;
        }
        let phase = match stage {
            Progress::Mixing => {
                self.state = json!({"view":if tall {"tall"}else{"wide"},"encoder":plan.encoder.label(),"workers":plan.workers});
                "mixing"
            }
            Progress::Encoding {
                done,
                total,
                eta_seconds,
            } => {
                if done != 0
                    && done < total
                    && self.last.is_some_and(|t| t.elapsed().as_millis() < 1000)
                {
                    return;
                }
                self.state["done"] = json!(done);
                self.state["total"] = json!(total);
                self.state["etaSeconds"] = json!(eta_seconds);
                "encoding"
            }
            Progress::Verifying => {
                // No more frames are pending after the encoder has drained.
                // Short exports may finish between two throttled updates.
                self.state["done"] = self.state["total"].clone();
                self.state["etaSeconds"] = V::Null;
                "verifying"
            }
        };
        self.save(phase)
    }
    pub fn finish(&mut self) {
        self.save("done");
        self.path = None;
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        if self.path.is_some() && self.last.is_some() {
            self.state["etaSeconds"] = V::Null;
            self.save("failed");
        }
    }
}
