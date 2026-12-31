//! Local drawing studio and native vector asset registration.
use super::*;
use skia_safe as sk;
use std::{net::Ipv4Addr, time::Duration};
use tiny_http::{Header, Method, Request, Response, Server};

use pbook_core::vector::{path, Drawing, MAX_BYTES};
const EXAMPLE: &str = include_str!("vector/example.json");

fn boolean(v: &V) -> Result<V> {
    let op = match txt(&v["op"]) {
        "union" => sk::PathOp::Union,
        "intersect" => sk::PathOp::Intersect,
        "difference" => sk::PathOp::Difference,
        "xor" => sk::PathOp::XOR,
        _ => bail!("未知布尔运算"),
    };
    let items = arr(&v["paths"]);
    ensure!((2..=32).contains(&items.len()), "请选择 2 到 32 个闭合图形");
    let mut result = sk::Path::new();
    let mut nodes = 0;
    for (i, raw) in items.iter().enumerate() {
        let d = txt(raw);
        ensure!(
            d.split('M').skip(1).all(|s| s.trim_end().ends_with('Z')),
            "请先闭合路径"
        );
        let next = path(d)?;
        nodes += next.count_points();
        ensure!(nodes <= 6000, "布尔运算节点过多，请分批处理");
        result = if i == 0 {
            next
        } else {
            result.op(&next, op).context("轮廓计算失败，原图保留")?
        };
        ensure!(result.count_points() <= 16000, "结果过于复杂，请分批处理");
    }
    ensure!(!result.is_empty(), "结果为空，原图保留");
    let d = result.to_svg();
    path(&d)?;
    Ok(json!({"d":d}))
}

fn png(doc: &V, trim: bool) -> Result<Vec<u8>> {
    let im = render::cutout(Drawing::new(doc)?.preview()?, &V::Null, trim)?;
    #[allow(deprecated)]
    let data = im
        .encode_to_data(sk::EncodedImageFormat::PNG)
        .context("PNG 编码失败")?;
    Ok(data.as_bytes().to_vec())
}

fn drafts(dir: &Path, op: &str, a: &V) -> Result<V> {
    match op {
        "list" => {
            if !dir.exists() {
                return Ok(json!([]));
            }
            let mut rows = vec![];
            for f in fs::read_dir(dir)?.flatten() {
                let p = f.path();
                if p.extension().is_some_and(|e| e == "json") && f.file_type()?.is_file() {
                    rows.push((
                        f.metadata()?.modified()?,
                        p.file_stem().unwrap().to_string_lossy().into_owned(),
                    ));
                }
            }
            rows.sort_by(|a, b| b.0.cmp(&a.0));
            Ok(json!(rows
                .into_iter()
                .map(|(_, name)| name)
                .collect::<Vec<_>>()))
        }
        "read" => {
            let file = format!("{}.json", label(txt(&a["name"]))?);
            let p = archive::exists(dir, &file)?;
            ensure!(p.metadata()?.len() <= MAX_BYTES as u64, "画稿过大");
            let doc = get(&p)?;
            Drawing::new(&doc)?;
            Ok(doc)
        }
        "save" => {
            let doc = &a["doc"];
            Drawing::new(doc)?;
            let bytes = serde_json::to_vec(doc)?;
            let name = txt(&doc["name"]);
            let file = archive::fresh(dir, name, ".json")?;
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            tmp.write_all(&bytes)?;
            tmp.persist_noclobber(&file)?;
            Ok(json!({"name":file.file_stem().unwrap().to_string_lossy(),"file":file}))
        }
        _ => bail!("未知画稿操作"),
    }
}

pub fn action(op: &str, a: &V) -> Result<V> {
    match op {
        "list" | "read" | "save" => drafts(&root()?.join("素材/矢量画稿"), op, a),
        "example" => Ok(serde_json::from_str(EXAMPLE)?),
        "boolean" => boolean(a),
        "search" => vault::find(&[
            "find".into(),
            txt(&a["query"]).into(),
            "--type".into(),
            "vector".into(),
            "--limit".into(),
            "12".into(),
        ]),
        "source" => {
            let base = root()?.join("素材");
            let id = label(txt(&a["id"]).trim_start_matches('@'))?;
            let item = compose::item(&base, id)?;
            let file = txt(&item["file"]);
            ensure!(file.ends_with(".pvec"), "该素材没有矢量路径");
            let doc = get(&archive::exists(&base, file)?)?;
            Drawing::new(&doc)?;
            if let Some(layer) = a["layer"].as_str().filter(|s| !s.is_empty()) {
                let layers = arr(&doc["layers"]);
                return layers
                    .iter()
                    .find(|l| l["name"] == layer)
                    .or_else(|| layer.parse::<usize>().ok().and_then(|i| layers.get(i)))
                    .cloned()
                    .context("找不到图层");
            }
            Ok(doc)
        }
        "register" => {
            let doc = &a["doc"];
            let id = label(
                a["id"]
                    .as_str()
                    .unwrap_or(txt(&doc["name"]))
                    .trim_start_matches('@'),
            )?;
            let kind = a["kind"].as_str().unwrap_or("部件");
            ensure!(
                matches!(kind, "部件" | "道具" | "人物" | "动物" | "背景"),
                "素材类别不支持"
            );
            Drawing::new(doc)?.visible()?;
            let bytes = serde_json::to_vec(doc)?;
            let file = format!("馆藏/objects/{}.pvec", digest(&bytes));
            let dest = root()?.join("素材").join(&file);
            if !dest.exists() {
                save(&dest, &bytes)?;
            }
            vault::asset(
                "register",
                &json!({"id":id,"title":id,"file":file,"kind":kind,
                "style":"矢量插画","tags":doc["name"]}),
                &[],
            )
        }
        _ => bail!("请查 help vector"),
    }
}

pub fn cli(op: &str, arg: &str, args: &[String]) -> Result<V> {
    let out = option(args, "--out", "");
    match op {
        "example" if !out.is_empty() => {
            fs::File::create_new(out)?.write_all(EXAMPLE.as_bytes())?;
            Ok(json!({"out":out}))
        }
        "example" | "list" | "read" => action(op, &json!({"name":arg})),
        "source" => action(op, &json!({"id":arg,"layer":option(args,"--layer","")})),
        "boolean" => action(op, &input(arg)?),
        "save" | "register" => action(
            op,
            &json!({"doc":input(arg)?,"id":args.iter().position(|s| s=="--id").and_then(|i| args.get(i+1)), "kind":option(args,"--kind","部件")}),
        ),
        "render" => {
            ensure!(
                out.to_ascii_lowercase().ends_with(".png"),
                "请指定 --out 新文件.png"
            );
            let bytes = png(&input(arg)?, has(args, "--trim"))?;
            fs::File::create_new(out)?.write_all(&bytes)?;
            Ok(json!({"out":out}))
        }
        _ => bail!("请查 help vector"),
    }
}

fn header<'a>(req: &'a Request, name: &'static str) -> &'a str {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map_or("", |h| h.value.as_str())
}

fn route(req: &mut Request, host: &str, prefix: &str) -> Result<(&'static str, Vec<u8>)> {
    ensure!(header(req, "Host") == host, "主机不符");
    let key = req
        .url()
        .strip_prefix(prefix)
        .context("地址无效")?
        .to_string();
    if req.method() == &Method::Get {
        return Ok(match key.as_str() {
            "" => (
                "text/html; charset=utf-8",
                include_bytes!("vector/index.html").to_vec(),
            ),
            "studio.css" => (
                "text/css; charset=utf-8",
                include_bytes!("vector/studio.css").to_vec(),
            ),
            "studio.js" => (
                "application/javascript; charset=utf-8",
                include_bytes!("vector/studio.js").to_vec(),
            ),
            "ping" => ("application/json", b"{}".to_vec()),
            _ => bail!("地址无效"),
        });
    }
    ensure!(
        req.method() == &Method::Post
            && header(req, "Origin") == format!("http://{host}")
            && header(req, "X-PBook") == "1",
        "仅接受本机画室请求"
    );
    let n = req.body_length().context("缺少请求长度")?;
    ensure!((1..=MAX_BYTES).contains(&n), "画稿过大");
    let mut raw = vec![0; n];
    req.as_reader().read_exact(&mut raw)?;
    let data: V = serde_json::from_slice(&raw)?;
    if key == "png" {
        return Ok(("image/png", png(&data["doc"], yes(&data["trim"]))?));
    }
    if key == "check" {
        Drawing::new(&data["doc"])?;
        return Ok(("application/json", b"{}".to_vec()));
    }
    Ok((
        "application/json; charset=utf-8",
        serde_json::to_vec(&action(&key, &data)?)?,
    ))
}

pub fn serve(open: bool) -> Result<()> {
    let server = Server::http((Ipv4Addr::LOCALHOST, 0)).map_err(|e| anyhow!("{e}"))?;
    let host = server.server_addr().to_string();
    let prefix = format!("/{:032x}/", rand::random::<u128>());
    let url = format!("http://{host}{prefix}");
    println!("{url}");
    std::io::stdout().flush()?;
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
    while last.elapsed() < Duration::from_secs(900) {
        let Some(mut req) = server.recv_timeout(Duration::from_secs(2))? else {
            continue;
        };
        let (status, mime, bytes) = match route(&mut req, &host, &prefix) {
            Ok((mime, bytes)) => {
                last = Instant::now();
                (200, mime, bytes)
            }
            Err(e) => (
                400,
                "application/json",
                json!({"error":format!("{e:#}")}).to_string().into_bytes(),
            ),
        };
        let mut reply = Response::from_data(bytes).with_status_code(status);
        for (k,v) in [("Content-Type",mime),("X-Content-Type-Options","nosniff"),("Referrer-Policy","no-referrer"),("Cache-Control","no-store"),("Content-Security-Policy","default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'")] {
            reply.add_header(Header::from_bytes(k.as_bytes(),v.as_bytes()).unwrap());
        }
        let _ = req.respond(reply);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_operations_are_editable() -> Result<()> {
        let a = "M0 0L80 0L80 80L0 80Z";
        let b = "M40 20L120 20L120 60L40 60Z";
        for (op, expected) in [
            ("union", [true, true, true]),
            ("difference", [true, false, false]),
            ("intersect", [false, true, false]),
            ("xor", [true, false, true]),
        ] {
            let v = boolean(&json!({"op":op,"paths":[a,b]}))?;
            let p = path(txt(&v["d"]))?;
            assert_eq!([20., 60., 100.].map(|x| p.contains((x, 40.))), expected);
        }
        assert!(boolean(&json!({"op":"union","paths":[a,"M0 0L80 0"]})).is_err());
        assert!(boolean(&json!({"op":"difference","paths":[a,a]})).is_err());
        Ok(())
    }
    #[test]
    fn revisions_and_invalid_input() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let doc: V = serde_json::from_str(EXAMPLE)?;
        let a = json!({"doc":doc});
        let first = drafts(dir.path(), "save", &a)?;
        let second = drafts(dir.path(), "save", &a)?;
        assert_ne!(first["name"], second["name"]);
        assert_eq!(drafts(dir.path(), "read", &first)?, doc);
        assert!(drafts(dir.path(), "read", &json!({"name":"../other"})).is_err());
        assert!(Drawing::new(&merge(&doc, &json!({"width":9000}))).is_err());
        assert!(path("M0 0L0 10\0").is_err());
        assert!(png(&doc, true)?.starts_with(b"\x89PNG"));
        Ok(())
    }
}
