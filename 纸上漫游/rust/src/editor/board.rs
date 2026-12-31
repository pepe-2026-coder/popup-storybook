//! Local production board. The browser can select an existing
//! project, never an arbitrary file. Only the launcher may pin a draft.
use super::*;
use std::{
    net::Ipv4Addr,
    time::{Duration, SystemTime},
};
use tiny_http::{Header, Method, Request, Response, Server};

#[derive(Clone)]
struct Source {
    initial: String,
    file: Option<PathBuf>,
}
fn modified(path: &Path) -> SystemTime {
    path.metadata()
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}
fn choices() -> Result<Vec<String>> {
    let folder = root()?.join("工程");
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || label(&name).is_err() || !p.is_dir() {
            continue;
        }
        let updated = [
            studio::FILE,
            "draft.json",
            "timeline.json",
            "配音听审",
            "jobs",
            "视频进度.json",
            "准备检查",
        ]
        .iter()
        .map(|suffix| modified(&p.join(suffix)))
        .max()
        .unwrap_or(SystemTime::UNIX_EPOCH);
        if updated > SystemTime::UNIX_EPOCH
            && (p.join(studio::FILE).is_file()
                || p.join("draft.json").is_file()
                || p.join("timeline.json").is_file()
                || p.join("jobs").is_dir())
        {
            list.push((updated, name))
        }
    }
    list.sort_unstable_by(|a, b| b.cmp(a));
    Ok(list.into_iter().map(|e| e.1).collect())
}
impl Source {
    fn open(input: &str) -> Result<Self> {
        if input.to_lowercase().ends_with(".json") {
            let path = PathBuf::from(input).canonicalize()?;
            let draft = get(&path)?;
            let (b, _) = crew::resolve(&draft)?;
            return Ok(Self {
                initial: txt(&b["id"]).into(),
                file: Some(path),
            });
        }
        if !input.is_empty() {
            label(input)?;
        }
        Ok(Self {
            initial: input.into(),
            file: None,
        })
    }
    fn item(&self, id: &str, job: &V) -> Result<(V, &'static str)> {
        let dir = path(id)?;

        if let Some(s) = studio::existing(id)? {
            ensure!(!s["item"].is_null(), "分镜尚未登记");
            return Ok((s["item"].clone(), "制片全稿"));
        }
        if let Some(file) = self.file.as_ref().filter(|_| id == self.initial) {
            return Ok((get(file)?, "分镜稿"));
        }
        if dir.join("draft.json").is_file() || dir.join("timeline.json").is_file() {
            return Ok((json!(id), "工程"));
        }
        let name = label(txt(&job["job"]))?;
        let spec = get(&dir.join("jobs").join(format!("{name}.json")))?;
        ensure!(
            spec["script"].is_object(),
            "仅有旧录音任务，请用 board 指定完整分镜文件查看逐幕状态"
        );
        Ok((spec["script"].clone(), "最近录音批次"))
    }
    fn data(&self, key: &str) -> Result<V> {
        let mut options = choices()?;
        if self.file.is_some() && !options.contains(&self.initial) {
            options.insert(0, self.initial.clone());
        }
        if options.is_empty() {
            return Ok(json!({"projects":[],"project":"","board":null,"job":null,"video":null}));
        }
        let id = if !key.is_empty() {
            key
        } else if !self.initial.is_empty() {
            &self.initial
        } else {
            &options[0]
        };
        ensure!(options.iter().any(|s| s == id), "请重新选择工程");
        let dir = path(id)?;
        let job = latest(&dir)?;
        let video = get(&dir.join("视频进度.json")).unwrap_or(V::Null);
        let mut out = json!({"human":true,"projects":options,"project":id,"job":job,"video":video});
        if dir.join(studio::FILE).is_file() {
            let (s, frame) = studio::board(id)?;
            out["title"] = s["title"].clone();
            out["source"] = json!(if frame.is_null() {
                "制片方案"
            } else {
                "制片全稿"
            });
            out["board"] = frame;
            out["studio"] = s;
            return Ok(out);
        }
        let result = self.item(id, &job).and_then(|(item, source)| {
            out["source"] = json!(source);
            let board = crew::dashboard(&item)?;
            ensure!(board["project"] == id, "分镜的工程名已变，请重新打开看板");
            out["title"] = board["title"].clone();
            out["board"] = board;
            Ok(())
        });
        if let Err(e) = result {
            out["error"] = json!(format!("{e:#}"));
        }
        Ok(out)
    }
}
fn route(
    req: &mut Request,
    source: &Source,
    host: &str,
    prefix: &str,
) -> Result<(&'static str, Vec<u8>)> {
    ensure!(
        (req.method() == &Method::Get || req.method() == &Method::Post)
            && req
                .headers()
                .iter()
                .any(|h| h.field.equiv("Host") && h.value.as_str() == host),
        "仅支持本地读取"
    );
    let url = req.url().to_owned();
    let suffix = url.strip_prefix(prefix).context("访问地址无效")?;
    let (path, query) = suffix.split_once('?').unwrap_or((suffix, ""));
    let write = matches!(path, "decision" | "studio");
    ensure!(write == (*req.method() == Method::Post), "请求方式不正确");
    if matches!(path, "review" | "audio" | "clip" | "decision" | "studio" | "rig-lab") {
        let payload = if write {
            let header = |name: &'static str| {
                req.headers()
                    .iter()
                    .find(|h| h.field.equiv(name))
                    .map(|h| h.value.as_str())
                    .unwrap_or("")
            };
            ensure!(
                header("Origin") == format!("http://{host}")
                    && header("X-PBook") == "1"
                    && header("Content-Type").starts_with("application/json"),
                "只能在本机审核窗口提交"
            );
            let size = req.body_length().context("缺少请求长度")?;
            ensure!(size <= 16_384, "审核意见太长");
            let mut bytes = vec![0; size];
            req.as_reader().read_exact(&mut bytes)?;
            serde_json::from_slice::<V>(&bytes)?
        } else {
            let mut args = json!({});
            for (k, v) in form_urlencoded::parse(query.as_bytes()) {
                args[k.as_ref()] = json!(v);
            }
            args
        };
        let id = txt(&payload["project"]);
        ensure!(
            (source.file.is_some() && source.initial == id) || choices()?.iter().any(|s| s == id),
            "无此工程"
        );
        if path == "studio" {
            ensure!(
                matches!(txt(&payload["op"]), "confirm" | "return") && payload["who"] == "用户",
                "仅支持用户确认或退回"
            );
            return Ok((
                "application/json; charset=utf-8",
                serde_json::to_vec(&studio::call(&payload)?)?,
            ));
        }
        if write {
            studio::guard(id)?;
            if payload["kind"] == "audio" {
                if let Some(s) = studio::existing(id)? {
                    let reviewer = txt(&payload["reviewer"]).trim();
                    ensure!(
                        ["voice", "edit"]
                            .iter()
                            .all(|&role| !arr(&s["brief"]["team"][role])
                                .iter()
                                .any(|v| v == reviewer)),
                        "听审人须独立于配音和剪辑"
                    );
                }
            }
        }
        let job = latest(&super::path(id)?)?;
        let (item, _) = source.item(id, &job)?;
        if path == "rig-lab" {
            return Ok(("text/html; charset=utf-8", html::lab_page(&item, false)?.into_bytes()));
        }
        let response = human::handle(&item, &payload, path)?;
        if write && super::path(id)?.join(studio::FILE).is_file() {
            studio::show(id)?;
        }
        return Ok(response);
    }
    match path {
        "" => Ok((
            "text/html; charset=utf-8",
            include_bytes!("board.html").to_vec(),
        )),
        "rig-lab.js" => Ok(("text/javascript; charset=utf-8", include_bytes!("rig_lab.js").to_vec())),
        "graphic.js" => Ok(("text/javascript; charset=utf-8", include_bytes!("graphic.js").to_vec())),
        "board.js" => Ok((
            "text/javascript; charset=utf-8",
            include_bytes!("board.js").to_vec(),
        )),
        "state" => {
            let key = form_urlencoded::parse(query.as_bytes())
                .find(|v| v.0 == "project")
                .map(|v| v.1.into_owned())
                .unwrap_or_default();
            Ok((
                "application/json; charset=utf-8",
                serde_json::to_vec(&source.data(&key)?)?,
            ))
        }
        _ => bail!("请从制片看板入口打开"),
    }
}
pub(super) fn serve(input: &str, open: bool) -> Result<()> {
    let source = Source::open(input)?;
    let server = Server::http((Ipv4Addr::LOCALHOST, 0)).map_err(|e| anyhow!("{e}"))?;
    let host = server.server_addr().to_string();
    let prefix = format!("/{:032x}/", rand::random::<u128>());
    let url = format!("http://{host}{prefix}");
    println!("{url}");
    std::io::stdout().flush()?;
    if open {
        #[cfg(windows)]
        Command::new("explorer.exe").arg(&url).spawn()?;
    }

    let (tx, rx) = std::sync::mpsc::sync_channel::<Request>(1);
    let worker = (source.clone(), host.clone(), prefix.clone());
    std::thread::spawn(move || {
        while let Ok(req) = rx.recv() {
            reply(req, &worker.0, &worker.1, &worker.2)
        }
    });
    let mut last = Instant::now();
    while last.elapsed() < Duration::from_secs(900) {
        let Some(req) = server.recv_timeout(Duration::from_secs(2))? else {
            continue;
        };
        if req.url().starts_with(&prefix) {
            last = Instant::now()
        }
        if req.url().starts_with(&format!("{prefix}clip?")) {
            if let Err(e) = tx.try_send(req) {
                let req = match e {
                    std::sync::mpsc::TrySendError::Full(r)
                    | std::sync::mpsc::TrySendError::Disconnected(r) => r,
                };
                let _ = req.respond(
                    Response::from_string(r#"{"error":"预览正在生成，请稍后重试"}"#)
                        .with_status_code(429),
                );
            }
        } else {
            reply(req, &source, &host, &prefix)
        }
    }
    Ok(())
}
fn reply(mut req: Request, source: &Source, host: &str, prefix: &str) {
    let (code, mime, body) = match route(&mut req, source, host, prefix) {
        Ok((mime, body)) => (200, mime, body),
        Err(e) => (
            400,
            "application/json",
            json!({"error":format!("{e:#}")}).to_string().into_bytes(),
        ),
    };
    let lab = req.url().strip_prefix(prefix).and_then(|s| s.split('?').next()) == Some("rig-lab");
    let mut reply = Response::from_data(body).with_status_code(code);
    for (k,v) in [("Content-Type",mime),("Cache-Control","no-store"),("X-Content-Type-Options","nosniff"),("Referrer-Policy","no-referrer"),("Content-Security-Policy","default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; media-src blob: 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")] {
            let policy;
            let value = if lab && k == "Content-Security-Policy" {
                policy = v.replace("script-src 'self'", "script-src 'self' 'wasm-unsafe-eval'");
                &policy
            } else { v };
            reply.add_header(Header::from_bytes(k.as_bytes(),value.as_bytes()).unwrap());
        }

    let _ = req.respond(reply);
}
