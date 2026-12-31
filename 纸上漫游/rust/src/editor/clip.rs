//! Private, single-shot review movie. The caller checks art and listening
//! receipts before rendering. Nothing here records or accepts a review.
use super::*;
use std::{io::Cursor, process::Stdio};

const HEIGHT: i32 = 360;
const WIDTH: i32 = HEIGHT * 16 / 9;
const RATE: usize = 48_000;

struct Window {
    first: usize,
    frames: usize,
    fps: usize,
}

impl Window {
    fn new(r: &render::Renderer, index: usize) -> Result<Self> {
        let shot = arr(&r.b["shots"]).get(index).context("预览幕序号越界")?;
        let first = math(shot, "_first", 0.) as usize;
        let frames = math(shot, "_frames", 0.) as usize;
        let fps = math(&r.m, "fps", 0.) as usize;
        ensure!(
            fps > 0 && frames > 0 && first + frames <= math(&r.m, "frames", 0.) as usize,
            "预览幕时间范围无效"
        );
        Ok(Self { first, frames, fps })
    }

    // Keep duration exactly frames/fps even for an odd number of 24 fps frames.
    // Each output tick samples the closest frame on the full movie clock.
    fn count(&self) -> usize {
        (self.frames * 12).div_ceil(self.fps).min(self.frames)
    }
    fn frame(&self, tick: usize) -> usize {
        let count = self.count();
        self.first + (tick * self.frames + count / 2) / count
    }
    fn framerate(&self) -> String {
        format!("{}/{}", self.count() * self.fps, self.frames)
    }

    // Read the actual WAV header and round both absolute endpoints as in
    // audio::mix, so adjacent shots share an exact sample boundary.
    fn pcm<'a>(&self, wav: &'a [u8]) -> Result<&'a [u8]> {
        let mut reader = hound::WavReader::new(Cursor::new(wav))?;
        let spec = reader.spec();
        ensure!(
            spec.sample_rate as usize == RATE
                && spec.channels == 2
                && spec.bits_per_sample == 16
                && spec.sample_format == hound::SampleFormat::Int,
            "预览需要 48kHz 双声道 16 位混音"
        );
        let sample = |f: usize| (f as f64 / self.fps as f64 * RATE as f64).round() as u32;
        let (a, z) = (sample(self.first), sample(self.first + self.frames));
        ensure!(a < z && z <= reader.duration(), "预览幕超出混音长度");
        reader.seek(a)?;
        let pos = reader.into_inner().position() as usize;
        wav.get(pos..pos + (z - a) as usize * 4)
            .context("混音数据不完整")
    }
}

fn preview(b: &V, base: &Path, index: usize) -> Result<V> {
    let scenes = arr(&b["scenes"]);
    let selected = scenes.get(index).context("预览幕序号越界")?;
    // compile(..., true) supplies timing placeholders for missing TTS.
    // Other shots with imported takes still in transit need the same treatment.
    let mut draft = std::borrow::Cow::Borrowed(b);
    if !b["master"].is_object() && !b["narration"].is_string() {
        for (i, scene) in scenes.iter().enumerate() {
            if i != index && !yes(&scene["silent"]) {
                if let Some(file) = scene["audio"].as_str() {
                    archive::safe(file)?;
                    if !base.join(file).try_exists()? {
                        draft.to_mut()["scenes"][i]["silent"] = json!(true);
                    }
                }
            }
        }
    }
    let (timeline, pending) = compose::compile(&draft, true)?;
    ensure!(
        !pending.iter().any(|id| id == txt(&selected["id"])),
        "本幕配音尚未就绪，无法进行有声审核"
    );
    Ok(timeline)
}

fn pipe_frames(r: &render::Renderer, window: &Window, mut pipe: impl Write) -> Result<()> {
    let info = skia_safe::ImageInfo::new_n32_premul((WIDTH, HEIGHT), None);
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    for tick in 0..window.count() {
        let frame = window.frame(tick);
        let mut canvas = r.paint(frame, false, HEIGHT, true)?;
        ensure!(
            canvas.read_pixels(&info, &mut pixels, WIDTH as usize * 4, (0, 0)),
            "读取预览第 {frame} 帧失败"
        );
        pipe.write_all(&pixels).context("写入预览帧失败")?;
    }
    Ok(())
}

pub(super) fn render(b: &V, index: usize, dest: &Path) -> Result<()> {
    let base = media(b)?;
    let timeline = preview(b, &base, index)?;
    check(&timeline, &base)?;
    let r = render::Renderer::new(&timeline, &base)?;
    let window = Window::new(&r, index)?;
    let temp = tempfile::tempdir_in(dest.parent().context("缺少预览临时目录")?)?;
    let audio = temp.path().join("scene.pcm");
    let mp4 = temp.path().join("scene.mp4");
    let log = temp.path().join("ffmpeg.log");
    // Preserve the original transitions, room tone, music ducking and effect
    // tails. Only this shot's stereo samples are written to temporary storage.
    fs::write(&audio, window.pcm(&audio::mix(&r.b, &r.m, &base, false)?)?)?;

    let mut cmd = Command::new(movie::ffmpeg()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args(["-nostdin", "-hide_banner", "-v", "error", "-xerror"])
        .args(["-f", "rawvideo", "-pix_fmt", "bgra", "-s"])
        .arg(format!("{WIDTH}x{HEIGHT}"))
        .arg("-framerate")
        .arg(window.framerate())
        .args([
            "-i", "pipe:0", "-f", "s16le", "-ar", "48000", "-ac", "2", "-i",
        ])
        .arg(&audio)
        .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "libx264"])
        .args([
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-threads:v",
            "2",
            "-pix_fmt",
            "yuv420p",
        ])
        .args([
            "-c:a",
            "aac",
            "-ar",
            "48000",
            "-b:a",
            "128k",
            "-movflags",
            "+faststart",
        ])
        .arg(&mp4)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(fs::File::create(&log)?)
        .spawn()
        .context("无法启动预览编码器 FFmpeg")?;
    let result = child
        .stdin
        .take()
        .context("缺少 FFmpeg 输入管道")
        .and_then(|pipe| pipe_frames(&r, &window, pipe));
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    if !status.success() || result.is_err() {
        let bytes = fs::read(log).unwrap_or_default();
        let detail = String::from_utf8_lossy(&bytes);
        let message = format!("单幕预览编码失败 ({status}) {}", detail.trim());
        if let Err(error) = result {
            return Err(error.context(message));
        }
        bail!("{message}");
    }
    ensure!(mp4.metadata()?.len() > 0, "单幕预览文件为空");
    fs::rename(mp4, dest).context("写入单幕预览失败")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_duration_keeps_shot_boundaries() {
        let window = Window {
            first: 144,
            frames: 469,
            fps: 24,
        };
        assert_eq!(window.count(), 235);
        assert_eq!(window.framerate(), "5640/469");
        assert_eq!(window.frame(0), 144);
        assert_eq!(window.frame(window.count() - 1), 611);
        assert!((0..window.count()).all(|t| (144..613).contains(&window.frame(t))));
    }

    #[test]
    fn pcm_starts_and_stops_at_absolute_frame_ticks() -> Result<()> {
        let mut wav = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(
            &mut wav,
            hound::WavSpec {
                channels: 2,
                sample_rate: RATE as u32,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for i in 0..6000i16 {
            writer.write_sample(i)?;
            writer.write_sample(-i)?;
        }
        writer.finalize()?;
        let window = Window {
            first: 1,
            frames: 1,
            fps: 24,
        };
        let pcm = window.pcm(wav.get_ref())?;
        assert_eq!(pcm.len(), 2000 * 4);
        assert_eq!(&pcm[..2], &2000i16.to_le_bytes());
        assert_eq!(&pcm[pcm.len() - 2..], &(-3999i16).to_le_bytes());
        Ok(())
    }
}
