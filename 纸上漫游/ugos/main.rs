//! Read-only NAS service. No editor, upload, export or path-by-name endpoints.
use pbook_core::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};

const JSON: &str = "application/json; charset=utf-8";
type Answer = (&'static str, Vec<u8>);
struct Book {
    path: PathBuf,
    revision: String,
}
#[derive(Default)]
struct Shelf {
    items: HashMap<String, Book>,
    meta: HashMap<String, V>,
}
fn root_file(root: &Path, path: &Path) -> Result<()> {
    ensure!(
        path.symlink_metadata()?.is_file() && path.canonicalize()?.starts_with(root),
        "不是书架内的文件"
    );
    Ok(())
}
impl Shelf {
    fn scan(&mut self, root: &Path) -> Result<Vec<u8>> {
        let mut walk = vec![(root.to_owned(), 0)];
        let mut next = Shelf::default();
        let mut seen = 0;
        let mut skipped = 0;
        while let Some((dir, depth)) = walk.pop() {
            let files = match fs::read_dir(&dir) {
                Ok(files) => files,
                Err(e) if depth == 0 => return Err(e.into()),
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                if name.starts_with(['.', '@', '#']) || name == "lost+found" {
                    continue;
                }
                let Ok(typ) = f.file_type() else { continue };
                let p = f.path();
                if typ.is_dir() && depth < 24 {
                    if p.canonicalize().is_ok_and(|v| v.starts_with(root)) {
                        walk.push((p, depth + 1))
                    }
                    continue;
                }
                if !typ.is_file() || !name.to_ascii_lowercase().ends_with(".pbook") {
                    continue;
                }
                seen += 1;
                ensure!(seen <= 15000, "请选择更具体的绘本目录");
                let Ok(meta) = f.metadata() else { continue };
                let rel = p.strip_prefix(root)?;
                let key = archive::digest(rel.to_string_lossy().replace('\\', "/").as_bytes())
                    [..32]
                    .to_owned();
                let rev = format!("{}-{:?}", meta.len(), meta.modified().ok());
                let data = if self.items.get(&key).is_some_and(|b| b.revision == rev) {
                    self.meta[&key].clone()
                } else {
                    let Some(m) = archive::read_entry(&p, "manifest.json")
                        .ok()
                        .and_then(|raw| serde_json::from_slice::<V>(&raw).ok())
                        .filter(|m| {
                            m["format"] == "pbook"
                                && m["version"] == "1.0"
                                && m["title"].is_string()
                        })
                    else {
                        skipped += 1;
                        continue;
                    };
                    let album = if depth == 0 {
                        String::new()
                    } else {
                        rel.iter().next().unwrap().to_string_lossy().into_owned()
                    };
                    json!({"key":key,"album":album,"title":m["title"],"file":name,"series":m["series"],
                       "episode":m["episode"],"seconds":m["seconds"],"count":arr(&m["chapters"]).len(),"voice":m["voice"],
                       "version":archive::digest(rev.as_bytes())[..12]})
                };
                next.items.insert(
                    key.clone(),
                    Book {
                        path: p,
                        revision: rev,
                    },
                );
                next.meta.insert(key, data);
            }
        }
        *self = next;
        Ok(serde_json::to_vec(
            &json!({"books":self.meta.values().collect::<Vec<_>>(),"skipped":skipped}),
        )?)
    }
}
struct OpenBook {
    decoder: Decoder,
    audio: Mutex<HashMap<bool, Arc<Vec<u8>>>>,
}
struct State {
    root: PathBuf,
    password: String,
    token: String,
    failed: Mutex<VecDeque<Instant>>,
    shelf: Mutex<Shelf>,
    cache: Mutex<VecDeque<(String, Arc<OpenBook>)>>,
}
impl State {
    fn open(&self, key: &str, path: &Path) -> Result<Arc<OpenBook>> {
        let mut data = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(idx) = data.iter().position(|v| v.0 == key) {
            let v = data.remove(idx).unwrap();
            let d = v.1.clone();
            data.push_back(v);
            return Ok(d);
        }
        if data.len() >= 2 {
            data.pop_front();
        }
        let item = Arc::new(OpenBook {
            decoder: Decoder::open(path)?,
            audio: Mutex::new(HashMap::new()),
        });
        data.push_back((key.into(), item.clone()));
        Ok(item)
    }
    fn serve(&self, ep: &str, args: &str) -> Result<Answer> {
        if ep == "books" {
            let result = self
                .shelf
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .scan(&self.root)?;
            return Ok((JSON, result));
        }
        ensure!(
            matches!(ep, "detail" | "cover" | "frame" | "thumb" | "audio"),
            "无效请求"
        );
        let params: HashMap<_, _> = form_urlencoded::parse(args.as_bytes())
            .into_owned()
            .collect();
        let arg = |name: &str| params.get(name).map(String::as_str).unwrap_or("");
        let key = arg("k");
        let (p, ver) = {
            let s = self.shelf.lock().unwrap_or_else(|e| e.into_inner());
            let b = s.items.get(key).context("书架已更新，请刷新")?;
            (b.path.clone(), format!("{}-{}", key, b.revision))
        };
        root_file(&self.root, &p)?;
        if ep == "cover" {
            return Ok(("image/jpeg", archive::read_entry(&p, "cover.jpg")?));
        }
        let book = self.open(&ver, &p)?;
        let d = &book.decoder;
        let tall = arg("mode") == "tall";
        match ep {
            "detail" => Ok((JSON, serde_json::to_vec(&d.detail())?)),
            "frame" => {
                let short = match arg("short") {
                    "360" => 360,
                    "540" => 540,
                    "720" | "" => 720,
                    "900" => 900,
                    "1080" => 1080,
                    _ => bail!("画质无效"),
                };
                let f: usize = arg("f").parse()?;
                ensure!(
                    (f as u64) < d.manifest["frames"].as_u64().unwrap_or(0),
                    "帧号越界"
                );
                Ok(("image/jpeg", d.frame(f, tall, short, arg("cc") != "0")?))
            }
            "thumb" => Ok(("image/jpeg", d.thumb(arg("n").parse()?, tall)?)),
            "audio" => {
                let t = tall && !arr(&d.engine.b["trail"]["skipFx"]).is_empty();
                let mut clips = book.audio.lock().unwrap_or_else(|e| e.into_inner());
                if !clips.contains_key(&t) {
                    clips.insert(t, Arc::new(d.wav(t)?));
                }
                Ok(("audio/wav", clips[&t].as_ref().clone()))
            }
            _ => unreachable!(),
        }
    }
}
fn header<'a>(r: &'a Request, key: &'static str) -> &'a str {
    r.headers()
        .iter()
        .find(|h| h.field.equiv(key))
        .map(|h| h.value.as_str())
        .unwrap_or("")
}
fn reply(r: Request, mut code: u16, mime: &str, mut body: Vec<u8>, cookie: Option<&str>) {
    let mut fields=vec![("Content-Type",mime.to_string()),("Cache-Control","private, no-store".to_string()),
        ("X-Content-Type-Options","nosniff".into()),("Referrer-Policy","no-referrer".into()),
        ("Content-Security-Policy","default-src 'self'; img-src 'self' blob:; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'".into())];
    if let Some(c) = cookie {
        fields.push((
            "Set-Cookie",
            format!(
                "paperwalk={c}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}",
                if c.is_empty() { 0 } else { 2592000 }
            ),
        ))
    }
    if mime == "audio/wav" {
        fields.push(("Accept-Ranges", "bytes".to_owned()));
        let len = body.len();
        if let Some((x, y)) = header(&r, "Range")
            .strip_prefix("bytes=")
            .and_then(|s| s.split_once('-'))
        {
            let start = if x.is_empty() {
                len.saturating_sub(y.parse().unwrap_or(0))
            } else {
                x.parse().unwrap_or(len)
            };
            let end = if x.is_empty() {
                len - 1
            } else {
                y.parse().unwrap_or(len - 1).min(len - 1)
            };
            if start > end {
                code = 416;
                body.clear();
                fields.push(("Content-Range", format!("bytes */{len}")))
            } else {
                code = 206;
                fields.push(("Content-Range", format!("bytes {start}-{end}/{len}")));
                body.truncate(end + 1);
                body.drain(..start);
            }
        }
    }
    let mut response = Response::from_data(body).with_status_code(code);
    for (k, v) in fields {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            response.add_header(h)
        }
    }
    let _ = r.respond(response);
}
fn handle(state: &State, mut req: Request) {
    let request = req.url().trim_start_matches('/').to_owned();
    let (ep, args) = request.split_once('?').unwrap_or((&request, ""));
    let fail = |r, code, text: &str| {
        reply(
            r,
            code,
            JSON,
            json!({"error":text}).to_string().into_bytes(),
            None,
        )
    };
    if req.method() == &Method::Post {
        if header(&req, "X-Paperwalk") != "1" {
            return fail(req, 403, "请求不符");
        }
        if ep == "logout" {
            return reply(req, 200, JSON, b"{}".to_vec(), Some(""));
        }
        if ep != "login" || !matches!(req.body_length(), Some(1..=256)) {
            return fail(req, 400, "请输入访问码");
        }
        let mut raw = Vec::new();
        if req.as_reader().read_to_end(&mut raw).is_err() {
            return fail(req, 400, "无法读取请求");
        }
        let mut failed = state.failed.lock().unwrap_or_else(|e| e.into_inner());
        failed.retain(|t| t.elapsed() < Duration::from_secs(30));
        if failed.len() >= 10 {
            return fail(req, 429, "请稍后再试");
        }
        if raw != state.password.as_bytes() {
            failed.push_back(Instant::now());
            return fail(req, 403, "访问码不正确");
        }
        return reply(req, 200, JSON, b"{}".to_vec(), Some(&state.token));
    }
    if req.method() != &Method::Get {
        return fail(req, 405, "只读书架");
    }
    let asset: Option<(&str, &[u8])> = match ep {
        "" | "index.html" => Some(("text/html; charset=utf-8", include_bytes!("index.html"))),
        "nas.js" => Some((
            "application/javascript; charset=utf-8",
            include_bytes!("nas.js"),
        )),
        "nas.css" => Some(("text/css; charset=utf-8", include_bytes!("nas.css"))),
        "mark.svg" => Some((
            "image/svg+xml",
            include_bytes!("../rust/src/player/mark.svg"),
        )),
        _ => None,
    };
    if let Some((mime, bytes)) = asset {
        return reply(req, 200, mime, bytes.to_vec(), None);
    }
    if !header(&req, "Cookie")
        .split(';')
        .any(|c| c.trim().strip_prefix("paperwalk=") == Some(&state.token))
    {
        return fail(req, 401, "请先输入书架访问码");
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| state.serve(ep, args))) {
        Ok(Ok((mime, data))) => reply(req, 200, mime, data, None),
        Ok(Err(e)) => {
            eprintln!("{}: {e}", ep.chars().take(20).collect::<String>());
            fail(
                req,
                400,
                if ep == "books" {
                    "书架目录不可读，请检查文件夹映射和权限"
                } else {
                    "读取失败，请刷新书架或检查书包"
                },
            )
        }
        Err(_) => fail(req, 500, "无法解码此绘本"),
    }
}
fn run() -> Result<()> {
    let password = std::env::var("PBOOK_PIN").unwrap_or_default();
    ensure!(
        (6..=80).contains(&password.chars().count()) && password != "CHANGE_ME",
        "请设置 6 至 80 位独立书架访问码 PBOOK_PIN"
    );
    let root = PathBuf::from(std::env::var_os("PBOOK_LIBRARY").unwrap_or_else(|| "/books".into()))
        .canonicalize()?;
    ensure!(
        root.is_dir() && root.parent().is_some(),
        "请选择单独的绘本目录"
    );
    let mut shelf = Shelf::default();
    shelf.scan(&root)?;
    let state = Arc::new(State {
        root,
        password,
        token: format!(
            "{:032x}{:032x}",
            rand::random::<u128>(),
            rand::random::<u128>()
        ),
        shelf: Mutex::new(shelf),
        cache: Mutex::new(VecDeque::new()),
        failed: Mutex::new(VecDeque::new()),
    });
    let addr = std::env::var("PBOOK_BIND").unwrap_or_else(|_| "0.0.0.0:19871".into());
    let srv = Arc::new(Server::http(&addr).map_err(|e| anyhow!("{e}"))?);
    println!(
        "Paperwalk {} {}",
        env!("CARGO_PKG_VERSION"),
        srv.server_addr()
    );
    let n = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(3, 6));
    for _ in 0..n {
        let (server, app) = (srv.clone(), state.clone());
        std::thread::spawn(move || {
            for r in server.incoming_requests() {
                handle(&app, r)
            }
        });
    }
    loop {
        std::thread::park()
    }
}
fn main() {
    entry(run)
}
