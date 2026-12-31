use pbook_core::*;
use skia_safe as sk;

// Run against the reviewed demo book when available. Compare both synchronized
// silhouettes, allowing for the left character's intentional internal stroke.
#[test]
fn bean_silhouettes_survive_every_pose() -> Result<()> {
    for name in [
        "../导出/矢量骨骼演示/书架/豆豆弯弯腰.pbook",
        "../书架/豆豆弯弯腰.pbook",
    ] {
        let file = Path::new(name);
        if file.exists() {
            check_book(file)?
        }
    }
    Ok(())
}
fn check_book(file: &Path) -> Result<()> {
    let mut d = Decoder::open(file)?;
    // Suppress the whole-screen fade only in this test so every pose,
    // including the last one, can be checked against the original fill.
    d.engine.b["fadeOut"] = json!(0);
    let count = d.manifest["frames"].as_u64().unwrap() as usize;
    let mut bad = vec![];
    for tall in [false, true] {
        let mut last = 0.;
        let mut low = f64::MAX;
        let mut high = 0.0_f64;
        for f in 0..count {
            let mut s = d.engine.paint(f, tall, 360, true)?;
            let im = s.image_snapshot();
            let (w, h) = (im.width(), im.height());
            let mut buf = vec![0; (w * h * 4) as usize];
            let info = sk::ImageInfo::new_n32_premul((w, h), None);
            ensure!(
                im.read_pixels(
                    &info,
                    &mut buf,
                    (w * 4) as usize,
                    (0, 0),
                    sk::image::CachingHint::Disallow
                ),
                "read"
            );
            let mut counts = [0, 0];
            for p in buf.chunks_exact(4) {
                match u32::from_ne_bytes(p.try_into().unwrap()) {
                    0xff67d9b7 => counts[0] += 1,
                    0xffffbd5a => counts[1] += 1,
                    _ => (),
                }
            }
            let ratio = counts[1] as f64 / (counts[0] as f64).max(1.);
            low = low.min(ratio);
            high = high.max(ratio);
            if counts[0] < 500
                || !(0.99..=1.10).contains(&ratio)
                || (last > 0. && (ratio - last).abs() > 0.05)
            {
                bad.push((tall, f, counts));
            }
            last = ratio;
        }
        eprintln!(
            "{} tall={tall} frames={count} fill ratio {low:.4}..{high:.4}",
            file.display()
        );
    }
    assert!(bad.is_empty(), "unexpected fill area {bad:?}");
    Ok(())
}
