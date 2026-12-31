use pbook_core::*;
fn main() {
    entry(run)
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let value = |n: usize| args.get(n).map(String::as_str).unwrap_or_default();
    if value(1).is_empty() {
        println!("pbook-decode info|frame|audio|verify|test 文件.pbook [输出路径] [--tall] [--frame 0] [--short 540] [--no-cc]");
        return Ok(());
    }
    let opt = |k: &str| args.iter().position(|v| v == k).map(|i| value(i + 1));
    let p = Path::new(value(1));
    if value(0) == "verify" {
        let m = archive::verify(p, None)?;
        println!(
            "{}",
            json!({"title":m["title"],"frames":m["frames"],"verified":true})
        );
        return Ok(());
    }
    let d = Decoder::open(p)?;
    let tall = opt("--tall").is_some();
    if value(0) == "info" {
        println!("{}", d.detail());
        return Ok(());
    }
    if value(0) == "test" {
        let mut n = 0;
        let mut tracks = 0;
        for view in archive::views(&d.manifest) {
            let mode = view == "tall";
            tracks += 1;
            let audio = d.wav(mode)?;
            ensure!(audio.len() > 44, "音频为空");
            if args.iter().any(|s| s == "--all") {
                let short = opt("--short").unwrap_or("180").parse()?;
                let count = d.manifest["frames"].as_u64().context("缺少帧数")?;
                for f in 0..count {
                    ensure!(
                        d.frame(f as usize, mode, short, true)?.len() > 100,
                        "缺少画面 {f}"
                    );
                    n += 1;
                }
                continue;
            }
            for shot in arr(&d.engine.b["shots"]) {
                let f = math(shot, "_first", 0.) + math(shot, "_frames", 0.) * 0.62;
                ensure!(
                    d.frame(f as usize, mode, 180, true)?.len() > 100,
                    "缺少画面"
                );
                n += 1;
            }
        }
        println!(
            "{}",
            json!({"title":d.manifest["title"],"framesChecked":n,"tracks":tracks,"frames":d.manifest["frames"]})
        );
        return Ok(());
    }
    let data = match value(0) {
        "frame" => d.frame(
            opt("--frame").unwrap_or("0").parse()?,
            tall,
            opt("--short").unwrap_or("540").parse()?,
            opt("--no-cc").is_none(),
        )?,
        "audio" => d.wav(tall)?,
        _ => bail!("未知操作"),
    };
    let target = Path::new(value(2));
    ensure!(!target.exists(), "输出已存在");
    fs::write(target, &data)?;
    println!("{}", json!({"path":target,"bytes":data.len()}));
    Ok(())
}
