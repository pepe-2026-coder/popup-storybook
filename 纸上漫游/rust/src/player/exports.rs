//! One export per player. Requests select a book by its session key, never by a path.
use super::*;
#[path = "../video.rs"]
mod video;

#[derive(Default, Clone)]
pub struct Exports(Arc<Mutex<State>>);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_only_the_matching_job() {
        let jobs = Exports::default();
        assert_eq!(jobs.status()["state"], "idle");
        {
            let mut s = jobs.0.lock().unwrap();
            s.id = "current".into();
            s.running = true;
            s.result = json!({"state":"running"});
        }
        assert!(jobs.control("export-cancel", "previous").is_err());
        assert!(!jobs.0.lock().unwrap().cancel);
        assert!(jobs.control("export-open", "current").is_err());
        assert!(jobs.control("export-cancel", "current").is_ok());
        assert!(jobs.0.lock().unwrap().cancel);
    }
    #[test]
    fn native_output_aspects() {
        for (short, long) in [(720, 1280), (1080, 1920), (1440, 2560)] {
            let mut spec = video::Video {
                short,
                tall: false,
                rate: 0,
                cc: true,
            };
            assert_eq!(spec.dimensions(), (long, short));
            spec.tall = true;
            assert_eq!(spec.dimensions(), (short, long));
        }
    }
}
#[derive(Default)]
struct State {
    running: bool,
    cancel: bool,
    id: String,
    result: V,
    started: Option<std::time::Instant>,
    folder: Option<PathBuf>,
}
fn encoder() -> Result<PathBuf> {
    let app = std::env::current_exe()?;
    let dir = app.parent().context("播放器路径错误")?;
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    // Resolve relative to the application, never relative to a book being opened.
    [dir.join("bin").join(name), dir.join(name)]
        .into_iter()
        .find(|p| p.is_file())
        .context("缺少视频编码器，请完整解压播放器并保留 bin 目录。仍可另存 PBook。")
}
struct Task {
    source: PathBuf,
    decoder: Arc<Decoder>,
    out: PathBuf,
    format: String,
    mode: String,
    short: i32,
    cc: bool,
    encoding: String,
}
impl Task {
    fn run(&self, manager: &Exports) -> Result<PathBuf> {
        let title = txt(&self.decoder.manifest["title"]);
        let _meter=if self.format=="mp4"{meter::start(txt(&self.decoder.manifest["project"]),"playerExport")}else{None};
        let suffix = if self.format == "mp4" && self.encoding == "hevc" {
            "-HEVC"
        } else {
            ""
        };
        let folder = archive::fresh(&self.out, title, suffix)
            .context("无法创建导出文件夹，请检查目录写入权限")?;
        let work = tempfile::tempdir_in(&self.out)?;
        let mut monitor = (self.format=="mp4").then(||video::Monitor::new(&self.decoder.manifest));
        if self.format == "pbook" {
            let copy = work
                .path()
                .join(self.source.file_name().context("书包文件名无效")?);
            fs::copy(&self.source, &copy)?;
            ensure!(
                archive::verify(&copy, None)? == self.decoder.manifest,
                "原书已变动，请重新打开后导出"
            );
        } else {
            let exe = encoder()?;
            let views: &[bool] = match self.mode.as_str() {
                "wide" => &[false],
                "tall" => &[true],
                _ => &[false, true],
            };
            for (index, &tall) in views.iter().enumerate() {
                let kind = if tall { "竖屏" } else { "横屏" };
                let spec = video::Video {
                    tall,
                    short: self.short,
                    rate: 0,
                    cc: self.cc,
                };
                let plan = spec.plan(&exe, &self.encoding, 0)?;
                let file = spec.encode(&self.decoder, &exe, work.path(), plan, |progress| {
                    if let Some(ref mut m)=monitor { m.update(tall, plan, progress); }
                    let mut state = manager.0.lock().unwrap();
                    ensure!(!state.cancel, "已取消");
                    let result = &mut state.result;
                    match progress {
                        video::Progress::Mixing => {
                            result["encoder"] = json!(plan.encoder.label());
                            result["workers"] = json!(plan.workers);
                            result["phase"] = json!(format!("正在准备{kind}音轨"));
                            result["etaSeconds"] = V::Null;
                        }
                        video::Progress::Encoding {
                            done,
                            total,
                            eta_seconds,
                        } => {
                            if done == 0 {
                                result["phase"] = json!(format!(
                                    "{kind}编码 · {} · {} 线程绘制",
                                    plan.encoder.label(),
                                    plan.workers
                                ));
                            }
                            result["percent"] =
                                json!((index * total + done) * 100 / (total * views.len()));
                            result["etaSeconds"] = json!(eta_seconds);
                        }
                        video::Progress::Verifying => {
                            result["phase"] = json!(format!("正在校验{kind}音画"));
                            result["percent"] = json!(((index + 1) * 100 / views.len()).min(99));
                            result["etaSeconds"] = V::Null;
                        }
                    }
                    Ok(())
                })?;
                fs::rename(
                    file,
                    work.path().join(format!("{title}-{kind}{suffix}.mp4")),
                )?;
            }
        }
        let mut state = manager.0.lock().unwrap();
        ensure!(!state.cancel, "已取消");
        ensure!(!folder.exists(), "目标已被其他任务使用，请重试");
        fs::rename(work.path(), &folder)?;
        if let Some(ref mut m)=monitor { m.finish(); }
        state.folder = Some(folder.clone());
        Ok(folder)
    }
}
impl Exports {
    pub fn running(&self) -> bool {
        self.0.lock().unwrap().running
    }
    pub fn status(&self) -> V {
        let state = self.0.lock().unwrap();
        if state.result.is_null() {
            json!({"state":"idle"})
        } else {
            let mut value = state.result.clone();
            if let Some(start) = state.started {
                value["elapsedSeconds"] = json!(start.elapsed().as_secs());
            }
            value
        }
    }
    pub fn start(&self, reader: &Reader, opts: &V) -> Result<V> {
        let k = txt(&opts["key"]);
        ensure!(k == reader.selected, "当前绘本已切换，请重新选择");
        let decoder = reader.decoder.clone().context("请先打开绘本")?;
        let source = reader.books.get(k).context("未找到书包")?.clone();
        let format = txt(&opts["format"]);
        let mode = txt(&opts["mode"]);
        let short = opts["short"].as_i64().unwrap_or(1080);
        let encoding = opts["encoder"].as_str().unwrap_or("auto");
        ensure!(matches!(format, "pbook" | "mp4"), "请选择书包或 MP4");
        if format == "mp4" {
            ensure!(
                matches!(encoding, "auto" | "nvenc" | "hevc" | "qsv" | "cpu"),
                "编码器无效"
            );
            ensure!(
                matches!(mode, "wide" | "tall" | "both") && matches!(short, 720 | 1080 | 1440),
                "画幅或清晰度无效"
            );
            ensure!(
                mode == "wide" || decoder.manifest["trail"] == true,
                "这本书没有竖屏版"
            );
            encoder()?;
        }
        let out = reader
            .library
            .parent()
            .context("书架路径错误")?
            .join("导出");
        let title = txt(&decoder.manifest["title"]).to_owned();
        archive::label(&title)?;
        let task = Task {
            decoder,
            source,
            out,
            format: format.into(),
            mode: mode.into(),
            short: short as i32,
            cc: opts["cc"] != false,
            encoding: encoding.into(),
        };
        let id = format!("{:016x}", rand::random::<u64>());
        let initial = json!({"id":id,"state":"running","title":title,"format":format,"percent":0,"phase":if format=="mp4"{"正在准备音轨"}else{"正在复制书包"}});
        let mut state = self.0.lock().unwrap();
        ensure!(!state.running, "已有导出任务");
        *state = State {
            running: true,
            started: Some(std::time::Instant::now()),
            id,
            result: initial.clone(),
            ..Default::default()
        };
        let manager = self.clone();
        let job = std::thread::Builder::new()
            .name("pbook-export".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task.run(&manager)))
                        .unwrap_or_else(|_| Err(anyhow!("导出中断，未写入成品")));
                let mut state = manager.0.lock().unwrap();
                state.running = false;
                if let Some(start) = state.started.take() {
                    state.result["elapsedSeconds"] = json!(start.elapsed().as_secs());
                }
                state.result["etaSeconds"] = V::Null;
                match result {
                    Ok(folder) => {
                        state.result["state"] = json!("done");
                        state.result["folder"] = json!(folder);
                        state.result["percent"] = json!(100);
                    }
                    Err(_) if state.cancel => state.result["state"] = json!("cancelled"),
                    Err(e) => {
                        state.result["state"] = json!("failed");
                        state.result["error"] = json!(format!("{e:#}"));
                    }
                }
            });
        if let Err(e) = job {
            *state = State::default();
            return Err(e.into());
        }
        Ok(initial)
    }
    pub fn control(&self, op: &str, id: &str) -> Result<V> {
        let mut state = self.0.lock().unwrap();
        ensure!(!id.is_empty() && state.id == id, "没有匹配的导出任务");
        if op == "export-cancel" {
            if state.running && state.folder.is_none() {
                state.cancel = true;
                state.result["phase"] = json!("正在取消");
                state.result["etaSeconds"] = V::Null;
            }
        } else {
            let folder = state
                .folder
                .as_ref()
                .filter(|p| p.is_dir())
                .context("导出文件夹不存在")?;
            #[cfg(windows)]
            {
                let os = PathBuf::from(std::env::var_os("SystemRoot").context("找不到系统目录")?);
                Command::new(os.join("explorer.exe")).arg(folder).spawn()?;
            }
            #[cfg(not(windows))]
            Command::new("xdg-open").arg(folder).spawn()?;
        }
        Ok(state.result.clone())
    }
}
