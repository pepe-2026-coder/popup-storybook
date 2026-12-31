//! Common rendering and encoding for the two applications. No editor projects are needed.
use pbook_core::*;
use skia_safe as sk;
#[path="video_monitor.rs"]
mod monitor;
pub use monitor::Monitor;
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Instant,
};

pub fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    Nvenc,
    Hevc,
    Qsv,
    Cpu,
}
impl Encoder {
    pub fn name(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Hevc => "hevc_nvenc",
            Self::Qsv => "h264_qsv",
            Self::Cpu => "libx264",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Nvenc => "NVIDIA NVENC",
            Self::Hevc => "NVIDIA HEVC",
            Self::Qsv => "Intel QSV",
            Self::Cpu => "CPU x264",
        }
    }
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Nvenc => &[
                "-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", "17", "-b:v", "0", "-bf", "3",
            ],
            // Encode the original BGRA frames directly. No H.264 intermediate.
            Self::Hevc => &[
                "-preset",
                "p6",
                "-tune",
                "hq",
                "-rc",
                "vbr",
                "-cq",
                "26",
                "-b:v",
                "0",
                "-rc-lookahead",
                "32",
                "-bf",
                "4",
                "-b_ref_mode",
                "middle",
                "-multipass",
                "fullres",
                "-g",
                "120",
                "-tag:v",
                "hvc1",
            ],
            Self::Qsv => &["-preset", "medium", "-global_quality", "17"],
            Self::Cpu => &["-preset", "veryfast", "-crf", "17"],
        }
    }
    fn select(request: &str, mut probe: impl FnMut(Self) -> bool) -> Result<Self> {
        let options: &[Self] = match request {
            "nvenc" => &[Self::Nvenc],
            "hevc" => &[Self::Hevc],
            "qsv" => &[Self::Qsv],
            "cpu" => &[Self::Cpu],
            "auto" => &[Self::Nvenc, Self::Qsv, Self::Cpu],
            _ => bail!("编码器请选择 auto、nvenc、hevc、qsv 或 cpu"),
        };
        for &enc in options {
            if enc == Self::Cpu || probe(enc) {
                return Ok(enc);
            }
        }
        if request == "hevc" {
            bail!("HEVC 硬件试编失败。请检查 NVIDIA 显卡、驱动和 FFmpeg 的 hevc_nvenc 支持，或改用 H.264 自动模式")
        }
        bail!(
            "{} 硬件试编失败，请检查驱动或选择自动模式",
            options[0].label()
        )
    }
}

#[derive(Clone, Copy)]
pub struct Plan {
    pub encoder: Encoder,
    pub workers: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum Progress {
    Mixing,
    Encoding {
        done: usize,
        total: usize,
        eta_seconds: Option<u64>,
    },
    Verifying,
}

// Estimate only the current view's remaining rendering and encoding time.
// Audio, probing and validation have different costs and are timed separately.
fn encoding_eta(done: usize, total: usize, elapsed: f64) -> Option<u64> {
    if done == 0 || done >= total || elapsed < 1.0 {
        return None;
    }
    Some((elapsed * (total - done) as f64 / done as f64).ceil() as u64)
}

// Two reusable BGRA buffers per lane. Draw independently, write in presentation
// order. Dropping the lanes on error releases every worker before scope joins.
fn ordered_frames(
    count: usize,
    workers: usize,
    bytes: usize,
    draw: impl Fn(usize, &mut [u8]) -> Result<()> + Sync,
    mut send: impl FnMut(usize, &[u8]) -> Result<()>,
) -> Result<()> {
    ensure!(
        count > 0 && (1..=16).contains(&workers),
        "无效的帧数或并行数"
    );
    let lanes = workers.min(count);
    thread::scope(|scope| -> Result<()> {
        let mut pool = Vec::with_capacity(lanes);
        for lane in 0..lanes {
            let (tx, jobs) = mpsc::channel::<(usize, Vec<u8>)>();
            let (out, rx) = mpsc::channel();
            let draw = &draw;
            thread::Builder::new()
                .name(format!("paint-{lane}"))
                .spawn_scoped(scope, move || {
                    for (i, mut pixels) in jobs {
                        let result = draw(i, &mut pixels).map(|()| pixels);
                        if out.send(result).is_err() {
                            break;
                        }
                    }
                })?;
            for index in [lane, lane + lanes] {
                if index < count {
                    tx.send((index, vec![0; bytes]))
                        .map_err(|_| anyhow!("绘制线程中断"))?;
                }
            }
            pool.push((tx, rx));
        }
        for i in 0..count {
            let (tx, rx) = &pool[i % lanes];
            let pixels = rx.recv().context("收帧失败")??;
            send(i, &pixels)?;
            let next = i + 2 * lanes;
            if next < count {
                tx.send((next, pixels))
                    .map_err(|_| anyhow!("绘制线程中断"))?;
            }
        }
        Ok(())
    })
}

pub struct Video {
    pub tall: bool,
    pub short: i32,
    pub rate: i32,
    pub cc: bool,
}
impl Video {
    pub fn plan(&self, exe: &Path, request: &str, workers: usize) -> Result<Plan> {
        ensure!(workers <= 16, "绘制线程数应为 0 至 16");
        let (w, h) = self.dimensions();
        // Listing encoders alone cannot tell us if the driver can open a session.
        let encoder = Encoder::select(request, |enc| {
            command(exe)
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("color=s={w}x{h}:r=24"),
                    "-frames:v",
                    "1",
                    "-c:v",
                    enc.name(),
                ])
                .args(enc.args())
                .args(["-pix_fmt", "yuv420p", "-f", "null", "-"])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })?;
        let cpus = thread::available_parallelism().map_or(1, |n| n.get());
        let workers = if workers == 0 {
            let cap = if encoder == Encoder::Cpu { 6 } else { 8 };
            (cpus / 2).clamp(1, cap)
        } else {
            workers
        };
        Ok(Plan { encoder, workers })
    }
    pub fn dimensions(&self) -> (i32, i32) {
        let long = self.short * 16 / 9;
        if self.tall {
            (self.short, long)
        } else {
            (long, self.short)
        }
    }

    pub fn encode(
        &self,
        decoder: &Decoder,
        exe: &Path,
        temp: &Path,
        plan: Plan,
        mut report: impl FnMut(Progress) -> Result<()>,
    ) -> Result<PathBuf> {
        let Self {
            tall,
            short,
            rate,
            cc,
        } = *self;
        ensure!(
            [540, 720, 1080, 1440].contains(&short) && [0, 24, 30].contains(&rate),
            "不支持此分辨率或帧率"
        );
        let r = &decoder.engine;
        let fps = math(&r.m, "fps", 24.) as i32;
        let frames = math(&r.m, "frames", 0.) as usize;
        ensure!(frames > 0 && fps > 0, "时间轴无效");
        let view = if tall { "tall" } else { "wide" };
        let (w, h) = self.dimensions();
        report(Progress::Mixing)?;
        let audio = temp.join("mix.wav");
        fs::write(&audio, decoder.wav(tall)?)?;
        let mp4 = temp.join(format!("{view}.mp4"));
        let start = Instant::now();
        report(Progress::Encoding {
            done: 0,
            total: frames,
            eta_seconds: None,
        })?;
        let mut proc = command(exe)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "bgra",
                "-s",
                &format!("{w}x{h}"),
                "-r",
                &fps.to_string(),
                "-i",
                "pipe:0",
                "-i",
            ])
            .arg(&audio)
            .args(["-c:v", plan.encoder.name()])
            .args(plan.encoder.args())
            .args([
                "-pix_fmt",
                "yuv420p",
                "-r",
                &if rate == 0 { fps } else { rate }.to_string(),
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
            ])
            .arg(&mp4)
            .stdin(Stdio::piped())
            .spawn()
            .context("无法启动 FFmpeg 编码器")?;
        let mut pipe = proc.stdin.take().context("无法启动编码器")?;
        let result = ordered_frames(
            frames,
            plan.workers,
            (w * h * 4) as usize,
            |i, pixels| {
                let info = sk::ImageInfo::new_n32_premul((w, h), None);
                let mut canvas = r.paint(i, tall, short, cc)?;
                ensure!(
                    canvas.read_pixels(&info, pixels, w as usize * 4, (0, 0)),
                    "读帧失败"
                );
                Ok(())
            },
            |i, pixels| {
                if i > 0 {
                    report(Progress::Encoding {
                        done: i,
                        total: frames,
                        eta_seconds: encoding_eta(i, frames, start.elapsed().as_secs_f64()),
                    })?;
                }
                pipe.write_all(pixels).with_context(|| {
                    format!(
                        "{} 写入第 {} 帧失败，请检查编码器和磁盘空间",
                        plan.encoder.label(),
                        i + 1
                    )
                })
            },
        );
        drop(pipe);
        if result.is_err() {
            let _ = proc.kill();
        }
        let status = proc.wait()?;
        result?;
        ensure!(
            status.success(),
            "{} 视频编码失败，请检查磁盘空间和驱动",
            plan.encoder.label()
        );
        report(Progress::Verifying)?;
        ensure!(
            command(exe)
                .args(["-nostdin", "-v", "error", "-xerror", "-i"])
                .arg(&mp4)
                .args(["-map", "0:v", "-map", "0:a", "-f", "null", "-"])
                .status()?
                .success(),
            "音视频复核失败"
        );

        fs::remove_file(audio)?;
        Ok(mp4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hevc_is_opt_in_and_never_silently_substituted() {
        assert_eq!(
            Encoder::select("auto", |e| e == Encoder::Hevc).unwrap(),
            Encoder::Cpu
        );
        let hevc = Encoder::select("hevc", |_| true).unwrap();
        assert_eq!(hevc.name(), "hevc_nvenc");
        assert!(hevc.args().windows(2).any(|a| a == ["-tag:v", "hvc1"]));
        assert!(hevc.args().windows(2).any(|a| a == ["-cq", "26"]));
        assert!(Encoder::select("hevc", |e| e != Encoder::Hevc).is_err());
    }
    #[test]
    fn eta_omits_warmup_and_validation() {
        assert_eq!(encoding_eta(0, 100, 20.), None);
        assert_eq!(encoding_eta(5, 100, 0.25), None);
        assert_eq!(encoding_eta(25, 100, 2.25), Some(7));
        assert_eq!(encoding_eta(100, 100, 20.), None);
    }
    #[test]
    fn encoder_fallback_and_strict_selection() {
        assert_eq!(Encoder::select("auto", |_| true).unwrap(), Encoder::Nvenc);
        assert_eq!(
            Encoder::select("auto", |e| e == Encoder::Qsv).unwrap(),
            Encoder::Qsv
        );
        assert_eq!(Encoder::select("auto", |_| false).unwrap(), Encoder::Cpu);
        assert_eq!(Encoder::select("cpu", |_| panic!()).unwrap(), Encoder::Cpu);
        assert!(Encoder::select("nvenc", |_| false).is_err());
        assert!(Encoder::select("bad", |_| true).is_err());
    }
    #[test]
    fn parallel_order_last_batch_and_cancellation() {
        for n in [1, 2, 7, 8, 15, 16, 17, 67] {
            let mut collected = vec![];
            ordered_frames(
                n,
                8,
                1,
                |i, p| {
                    p[0] = i as u8;
                    Ok(())
                },
                |_, p| {
                    collected.push(p[0]);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(collected, (0..n as u8).collect::<Vec<_>>());
        }
        assert!(ordered_frames(10_000, 4, 8, |_, _| Ok(()), |_, _| bail!("取消")).is_err());
        assert!(ordered_frames(10_000, 4, 8, |_, _| bail!("绘制失败"), |_, _| Ok(())).is_err());
    }
}
