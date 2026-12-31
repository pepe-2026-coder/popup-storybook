use super::*;
pub struct Decoder {
    pub engine: render::Renderer,
    pub manifest: V,
    dir: tempfile::TempDir,
}
impl Decoder {
    pub fn open(p: &Path) -> Result<Self> {
        Self::open_in(p, tempfile::tempdir()?)
    }
    pub(crate) fn open_in(p: &Path, dir: tempfile::TempDir) -> Result<Self> {
        let manifest = archive::verify(p, Some(dir.path()))?;
        let t = get(&dir.path().join("timeline.json"))?;
        let engine = render::Renderer::new(&t, dir.path())?;
        ensure!(
            engine.m["frames"] == manifest["frames"] && engine.m["fps"] == manifest["fps"],
            "时间轴与清单不符"
        );
        Ok(Self {
            engine,
            manifest,
            dir,
        })
    }
    pub fn frame(&self, f: usize, tall: bool, short: i32, cc: bool) -> Result<Vec<u8>> {
        self.engine.frame(f, tall, short, cc)
    }
    pub fn wav(&self, tall: bool) -> Result<Vec<u8>> {
        audio::mix(&self.engine.b, &self.engine.m, self.dir.path(), tall)
    }
    pub fn thumb(&self, index: usize, tall: bool) -> Result<Vec<u8>> {
        let mode = if tall && !yes(&self.manifest["wideOnly"]) { "tall" } else { "wide" };
        Ok(fs::read(
            self.dir.path().join(format!("thumbs/{mode}-{index}.jpg")),
        )?)
    }
    pub fn detail(&self) -> V {
        let mut m = self.manifest.clone();
        m.as_object_mut().unwrap().remove("files");
        m
    }
}
