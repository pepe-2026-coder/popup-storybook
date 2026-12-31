#![cfg_attr(windows, windows_subsystem = "windows")]
use pbook_core::*;
mod exports;
use std::sync::{mpsc, Arc, Mutex};
struct Frame {
    decoder: Arc<Decoder>,
    f: usize,
    tall: bool,
    short: i32,
    cc: bool,
}
fn pool() -> mpsc::SyncSender<(Request, Frame)> {
    let (tx, rx) = mpsc::sync_channel::<(Request, Frame)>(12);
    let rx = Arc::new(Mutex::new(rx));
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 6));
    for _ in 0..workers {
        let rx = rx.clone();
        std::thread::spawn(move || loop {
            let pair = rx.lock().unwrap().recv();
            let Ok((r, j)) = pair else { break };
            let data = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                j.decoder.frame(j.f, j.tall, j.short, j.cc)
            }))
            .unwrap_or_else(|_| Err(anyhow!("无法解码此帧")));
            send(r, data.map(|v| ("image/jpeg", v)));
        });
    }
    tx
}
use std::{
    io::{Read, Write},
    net::Ipv4Addr,
    process::Command,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};

struct Reader {
    library: PathBuf,
    books: HashMap<String, PathBuf>,
    selected: String,
    decoder: Option<Arc<Decoder>>,
    wav: HashMap<bool, Vec<u8>>,
    host: String,
    prefix: String,
    external: Option<PathBuf>,
    exports: exports::Exports,
}
fn header(r: &Request, key: &'static str) -> String {
    r.headers()
        .iter()
        .find(|h| h.field.equiv(key))
        .map(|h| h.value.as_str().to_owned())
        .unwrap_or_default()
}
fn key(p: &Path) -> String {
    archive::digest(p.to_string_lossy().as_bytes())[..24].into()
}
impl Reader {
    fn books(&mut self) -> Result<V> {
        let mut paths = vec![];
        if let Some(p) = &self.external {
            paths.push(p.clone());
        }
        if self.library.is_dir() {
            for item in fs::read_dir(&self.library)?.flatten() {
                let p = item.path();
                if p.extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("pbook"))
                    && item.file_type()?.is_file()
                    && !paths.contains(&p)
                {
                    paths.push(p);
                }
            }
        }
        let mut rows = vec![];
        self.books.clear();
        paths.sort();
        let mut known = std::collections::HashSet::new();
        for p in paths {
            let Ok(buf) = archive::read_entry(&p, "manifest.json") else {
                continue;
            };
            let Ok(m) = serde_json::from_slice::<V>(&buf) else {
                continue;
            };
            if m["format"] != "pbook" || m["version"] != "1.0" {
                continue;
            }
            let Ok(meta) = p.metadata() else { continue };
            if !known.insert((archive::digest(&buf), meta.len())) {
                continue;
            }
            let changed = meta
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            let k = key(&p);
            rows.push(json!({"key":k,"size":meta.len(),"modified":changed,"series":m["series"],"episode":m["episode"],"title":m["title"],"book":p.file_name().unwrap().to_string_lossy(),"seconds":m["seconds"],"count":arr(&m["chapters"]).len(),"voice":m["voice"]}));
            self.books.insert(k, p);
        }
        rows.sort_by_key(|v| {
            (
                v["series"].is_null(),
                txt(&v["series"]).to_owned(),
                v["episode"].as_u64().unwrap_or_default(),
            )
        });
        Ok(V::Array(rows))
    }
    fn route(
        &mut self,
        r: &mut Request,
        job: &mut Option<Frame>,
    ) -> Result<(&'static str, Vec<u8>)> {
        ensure!(header(r, "Host") == self.host, "仅限本机访问");
        let raw = r
            .url()
            .strip_prefix(&self.prefix)
            .context("无效会话")?
            .to_owned();
        let (ep, args) = raw.split_once('?').unwrap_or((&raw, ""));
        let query: HashMap<_, _> = form_urlencoded::parse(args.as_bytes())
            .into_owned()
            .collect();
        let param = |s: &str| query.get(s).map(String::as_str).unwrap_or_default();
        let data = |v: V| -> Result<_> {
            Ok(("application/json; charset=utf-8", serde_json::to_vec(&v)?))
        };
        if r.method() == &Method::Post {
            ensure!(
                matches!(ep, "import" | "export" | "export-cancel" | "export-open")
                    && header(r, "Origin") == format!("http://{}", self.host)
                    && header(r, "X-PBook") == "1",
                "仅允许来自本机播放页的请求"
            );
            let n = r.body_length().context("文件大小未知")?;
            if ep != "import" {
                ensure!((1..=2048).contains(&n), "请求长度无效");
                let mut raw = vec![0; n];
                r.as_reader().read_exact(&mut raw)?;
                let opts: V = serde_json::from_slice(&raw)?;
                if ep == "export" {
                    return data(self.exports.start(self, &opts)?);
                }
                return data(self.exports.control(ep, txt(&opts["id"]))?);
            }
            ensure!(n > 0 && n <= 550 << 20, "文件过大");
            fs::create_dir_all(&self.library)?;
            let mut tmp = tempfile::NamedTempFile::new_in(&self.library)?;
            ensure!(
                std::io::copy(&mut r.as_reader().take(n as u64), &mut tmp)? == n as u64,
                "文件不完整"
            );
            let meta = archive::verify(tmp.path(), None)?;
            // A new title may have arrived on disk while the player was open.
            self.books()?;
            let dest = archive::fresh(&self.library, txt(&meta["title"]), ".pbook")?;
            let hash = archive::digest(&fs::read(tmp.path())?);
            for (id, file) in &self.books {
                if file.metadata().is_ok_and(|m| m.len() == n as u64)
                    && archive::digest(&fs::read(file)?) == hash
                {
                    return data(json!({"key":id}));
                }
            }
            tmp.persist_noclobber(&dest)?;
            let k = key(&dest);
            self.books.insert(k.clone(), dest);
            return data(json!({"key":k}));
        }
        ensure!(r.method() == &Method::Get, "请求错误");
        match ep {
            "" | "index.html" => {
                return Ok((
                    "text/html; charset=utf-8",
                    include_bytes!("index.html").to_vec(),
                ))
            }
            "app.js" => {
                return Ok((
                    "application/javascript; charset=utf-8",
                    include_bytes!("app.js").to_vec(),
                ))
            }
            "style.css" => {
                return Ok((
                    "text/css; charset=utf-8",
                    include_bytes!("style.css").to_vec(),
                ))
            }
            "mark.svg" => return Ok(("image/svg+xml", include_bytes!("mark.svg").to_vec())),
            "books" => return data(self.books()?),
            "export-status" => return data(self.exports.status()),
            "ping" => return data(json!({})),
            _ => {}
        }
        let k = param("k");
        let tall = param("mode") == "tall";
        let p = self.books.get(k).context("找不到绘本")?;
        if ep == "cover" {
            return Ok(("image/jpeg", archive::read_entry(p, "cover.jpg")?));
        }
        ensure!(
            matches!(ep, "detail" | "thumb" | "frame" | "audio"),
            "无此播放指令"
        );
        if self.selected != k {
            let d = Decoder::open(p)?;
            self.decoder = Some(Arc::new(d));
            self.selected = k.into();
            self.wav.clear();
        }
        let d = self.decoder.as_ref().context("未选择绘本")?;
        match ep {
            "detail" => data(d.detail()),
            "thumb" => Ok(("image/jpeg", d.thumb(param("n").parse()?, tall)?)),
            "frame" => {
                let short = match param("short") {
                    "" | "1080" => 1080,
                    "900" => 900,
                    "720" => 720,
                    "540" => 540,
                    "1440" => 1440,
                    _ => bail!("不支持此分辨率"),
                };
                *job = Some(Frame {
                    decoder: d.clone(),
                    f: param("f").parse()?,
                    tall,
                    short,
                    cc: param("cc") != "0",
                });
                Ok(("image/jpeg", vec![]))
            }
            "audio" => {
                let mode = tall && !arr(&d.engine.b["trail"]["skipFx"]).is_empty();
                if !self.wav.contains_key(&mode) {
                    self.wav.insert(mode, d.wav(mode)?);
                }
                Ok(("audio/wav", self.wav[&mode].clone()))
            }
            _ => bail!("无此接口"),
        }
    }
}
fn send(r: Request, answer: Result<(&'static str, Vec<u8>)>) {
    let (mut status, mime, mut bytes) = match answer {
        Ok((m, v)) => (200, m, v),
        Err(e) => (
            400,
            "application/json; charset=utf-8",
            json!({"error":e.to_string()}).to_string().into_bytes(),
        ),
    };
    let mut headers = vec![
        ("Content-Type", mime.to_string()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Referrer-Policy", "no-referrer".into()),
        ("Cache-Control", "private, no-store".into()),
    ];
    if mime == "audio/wav" {
        headers.push(("Accept-Ranges", "bytes".into()));
        let range = header(&r, "Range");
        if let Some((a, b)) = range.strip_prefix("bytes=").and_then(|s| s.split_once('-')) {
            let len = bytes.len();
            let first = a.parse::<usize>().unwrap_or(0);
            let last = b.parse::<usize>().unwrap_or(len - 1).min(len - 1);
            if first <= last {
                status = 206;
                headers.push(("Content-Range", format!("bytes {first}-{last}/{len}")));
                bytes = bytes[first..=last].to_vec()
            } else {
                status = 416;
                bytes.clear();
            }
        }
    }
    let mut resp = Response::from_data(bytes).with_status_code(status);
    for (k, v) in headers {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h)
        }
    }
    let _ = r.respond(resp);
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let adjacent = std::env::current_exe()?.with_file_name("书架");
    let mut library = if adjacent.is_dir() {
        adjacent
    } else {
        root()?.join("书架")
    };
    let input = args
        .iter()
        .find(|x| !x.is_empty() && !x.starts_with("--"))
        .cloned()
        .unwrap_or_default();
    let mut external = None;
    let mut init = String::new();
    if !input.is_empty() {
        let p = PathBuf::from(&input);
        let selected = if p.is_file() {
            let abs = std::path::absolute(&p)?;
            if let Some(dir) = abs
                .parent()
                .filter(|p| p.file_name().is_some_and(|n| n == "书架"))
            {
                library = dir.to_owned();
            }
            if abs.parent() != Some(&library) {
                external = Some(abs.clone());
            }
            abs
        } else {
            let name = if input.ends_with(".pbook") {
                input.clone()
            } else {
                format!("{input}.pbook")
            };
            library.join(archive::label(&name)?)
        };
        ensure!(selected.is_file(), "未找到绘本 {input}");
        init = key(&selected)
    }
    let server = Server::http((Ipv4Addr::LOCALHOST, 0)).map_err(|e| anyhow!("{e}"))?;
    let host = server.server_addr().to_string();
    let prefix = format!("/{:032x}/", rand::random::<u128>());
    let mode = if args.iter().any(|s| s == "--tall") {
        "tall"
    } else {
        "wide"
    };
    let url = format!("http://{host}{prefix}?k={init}&mode={mode}");
    let mut reader = Reader {
        library,
        books: HashMap::new(),
        decoder: None,
        selected: String::new(),
        wav: HashMap::new(),
        host,
        prefix,
        external,
        exports: exports::Exports::default(),
    };
    reader.books()?;
    // Explorer launches do not have a console. A command-line host can still capture the URL.
    let _ = writeln!(std::io::stdout(), "{url}");
    let _ = std::io::stdout().flush();
    let open = !args.iter().any(|s| s == "--no-open");
    if open {
        let edge = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap_or_default())
            .join("Microsoft/Edge/Application/msedge.exe");
        if !edge.exists()
            || Command::new(edge)
                .arg(format!("--app={url}"))
                .arg("--window-size=1380,900")
                .spawn()
                .is_err()
        {
            Command::new("explorer.exe").arg(&url).spawn()?;
        }
    }
    let mut last = Instant::now();
    let tx = pool();
    while !open || reader.exports.running() || last.elapsed() < Duration::from_secs(240) {
        if let Some(mut r) = server.recv_timeout(Duration::from_secs(2))? {
            last = Instant::now();
            let mut job = None;
            let data = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                reader.route(&mut r, &mut job)
            }))
            .unwrap_or_else(|_| Err(anyhow!("无法解码此绘本")));
            if let Some(j) = job {
                if let Err(err) = tx.try_send((r, j)) {
                    let (req, _) = match err {
                        mpsc::TrySendError::Full(v) | mpsc::TrySendError::Disconnected(v) => v,
                    };
                    send(req, Err(anyhow!("渲染队列已满")));
                }
                continue;
            }
            if data.as_ref().is_ok_and(|(m, _)| *m == "audio/wav") {
                std::thread::spawn(move || send(r, data));
            } else {
                send(r, data)
            }
        }
    }
    Ok(())
}
fn main() {
    if let Err(err) = run() {
        #[cfg(windows)]
        if !std::env::args().any(|arg| arg == "--no-open") {
            #[link(name = "user32")]
            extern "system" {
                fn MessageBoxW(
                    owner: usize,
                    text: *const u16,
                    caption: *const u16,
                    style: u32,
                ) -> i32;
            }
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
            let msg = wide(&format!(
                "启动失败。请先将压缩包完整解压，并保留同级书架文件夹。\n\n{err:#}"
            ));
            let title = wide("绘本播放器");
            // Both UTF-16 buffers are NUL terminated and live through the synchronous call.
            unsafe {
                MessageBoxW(0, msg.as_ptr(), title.as_ptr(), 0x10);
            }
        }
        let _ = writeln!(std::io::stderr(), "{}", json!({"error":format!("{err:#}")}));
        std::process::exit(1);
    }
}
