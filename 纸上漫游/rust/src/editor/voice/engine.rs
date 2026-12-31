//! Offline Qwen3-TTS CustomVoice for the onnx-community 1.7B int4 graphs.
//! Only the editor's recording worker loads these sessions.
use super::*;
use ort::{
    ep,
    session::{Session, SessionInputValue},
    value::{DynValue, Tensor},
};
use rand::{rngs::StdRng, Rng, SeedableRng};
use tokenizer::Tokenizer;

const H: usize = 2048;
const GROUPS: usize = 16;
const EOS: usize = 2150;
const VOCAB: usize = 2048;
const KV: usize = 28 * 2;
const BLOCK: usize = 25;
const HOP: usize = 1920; // 12.5 codec frames/s at 24 kHz
pub const MODEL: &str = "Qwen3-TTS-12Hz-1.7B-CustomVoice/cpu_int4";
pub const TEMPERATURE: f32 = 0.78;
const GRAPHS: [&str; 6] = [
    "text_embed",
    "codec_embed",
    "talker_cache",
    "code_predictor",
    "residual_embed",
    "tok_decoder",
];

pub struct Pack {
    runtime: PathBuf,
    model: PathBuf,
}

impl Pack {
    pub fn locate(base: &Path) -> Self {
        let voice = base.join("语音");
        let model = std::env::var_os("PBOOK_TTS_MODEL")
            .map(PathBuf::from)
            .unwrap_or_else(|| voice.join("模型/qwen17"));
        Self {
            model,
            runtime: voice.join("runtime"),
        }
    }
    pub fn check(&self) -> Result<()> {
        let files = GRAPHS
            .iter()
            .map(|stem| self.model.join(format!("onnx-community/{stem}.onnx")))
            .chain(
                ["config.json", "vocab.json", "merges.txt"]
                    .map(|f| self.model.join("Qwen").join(f)),
            )
            .chain(["DirectML.dll", "onnxruntime.dll"].map(|f| self.runtime.join(f)));
        for p in files {
            ensure!(
                p.is_file(),
                "本地配音缺少 {}。请安装语音资源包或提供 audio / narration",
                p.display()
            );
        }
        Ok(())
    }
    pub fn status(&self) -> V {
        let missing = self.check().err().map(|e| e.to_string());
        json!({"engine":"rust-onnx","model":MODEL,"directory":self.model,"installed":missing.is_none(),"reason":missing})
    }
}

pub struct Engine {
    tokenizer: Tokenizer,
    config: V,
    text: Session,
    codec: Session,
    talker: Session,
    predictor: Session,
    residual: Session,
    decoder: Session,
}

fn floats(value: &DynValue, count: usize) -> Result<&[f32]> {
    let (_, data) = value.try_extract_tensor::<f32>()?;
    ensure!(
        data.len() == count,
        "语音模型输出长度 {}，预期 {count}",
        data.len()
    );
    Ok(data)
}

fn embed(session: &mut Session, ids: Vec<i64>) -> Result<Vec<f32>> {
    let n = ids.len();
    let output = session.run(ort::inputs![Tensor::from_array(([1, n], ids))?])?;
    Ok(floats(&output[0], n * H)?.to_vec())
}

fn sample(
    logits: &[f32],
    seen: Option<&[bool; VOCAB]>,
    allow_end: bool,
    rng: &mut StdRng,
) -> Result<usize> {
    let mut choices = logits[..VOCAB]
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            let value = if seen.is_some_and(|s| s[i]) {
                if x > 0. {
                    x / 1.05
                } else {
                    x * 1.05
                }
            } else {
                x
            };
            (i, value)
        })
        .collect::<Vec<_>>();
    if allow_end {
        choices.push((EOS, logits[EOS]))
    }
    ensure!(choices.iter().all(|x| x.1.is_finite()), "语音模型输出无效");
    choices.select_nth_unstable_by(50, |a, b| b.1.total_cmp(&a.1));
    choices.truncate(50);
    choices.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let max = choices[0].1;
    let mut sum = 0.;
    for (_, v) in &mut choices {
        *v = ((*v - max) / TEMPERATURE).exp();
        sum += *v;
    }
    let mut draw = rng.gen::<f32>() * sum;
    for (i, w) in &choices {
        draw -= w;
        if draw <= 0. {
            return Ok(*i);
        }
    }
    Ok(choices[0].0)
}

impl Engine {
    pub fn load(pack: Pack, gpu: bool, threads: usize) -> Result<Self> {
        pack.check()?;
        let qwen = pack.model.join("Qwen");
        let config = get(&qwen.join("config.json"))?;
        ensure!(
            config["tts_model_type"] == "custom_voice"
                && config["talker_config"]["hidden_size"] == H
                && config["talker_config"]["num_hidden_layers"] == KV / 2
                && config["talker_config"]["codec_eos_token_id"] == EOS,
            "需要 Qwen3-TTS 1.7B CustomVoice 模型"
        );
        let tokenizer = Tokenizer::load(&qwen)?;
        // The DLL loader and environment are process-wide. Only the mutable
        // inference sessions and per-take state belong to a recording lane.
        static INITIALIZED: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
        {
            let mut ready = INITIALIZED
                .lock()
                .map_err(|_| anyhow!("语音运行库初始化中断"))?;
            if !*ready {
                ort::util::preload_dylib(pack.runtime.join("DirectML.dll").canonicalize()?)?;
                ort::init_from(pack.runtime.join("onnxruntime.dll").canonicalize()?)?.commit();
                *ready = true;
            }
        }
        let session = |index: usize, inputs: usize, outputs: usize| -> Result<Session> {
            let name = GRAPHS[index];
            let dml = index == 3 && gpu;
            let options = || -> ort::Result<ort::session::builder::SessionBuilder> {
                let mut b = Session::builder()?
                    .with_intra_threads(if index == 2 || index == 5 {
                        threads
                    } else if index == 3 && !gpu {
                        threads.min(4)
                    } else {
                        1
                    })?
                    .with_intra_op_spinning(false)?
                    .with_memory_pattern(false)?;
                if dml {
                    b = b
                        .with_dimension_override("batch", 1)?
                        .with_execution_providers([ep::DirectML::default()
                            .with_performance_preference(
                                ep::directml::PerformancePreference::HighPerformance,
                            )
                            .build()
                            .error_on_failure()])?;
                }
                Ok(b)
            };
            let s = options()?
                .commit_from_file(pack.model.join(format!("onnx-community/{name}.onnx")))
                .with_context(|| format!("加载 {name} 失败"))?;
            ensure!(
                s.inputs().len() == inputs && s.outputs().len() == outputs,
                "模型接口不匹配 {name}"
            );
            Ok(s)
        };
        Ok(Self {
            config,
            tokenizer,
            text: session(0, 1, 1)?,
            codec: session(1, 1, 1)?,
            talker: session(2, 3 + KV, 2 + KV)?,
            predictor: session(3, 2, 1)?,
            residual: session(4, 1, 1)?,
            decoder: session(5, 1, 1)?,
        })
    }

    // Non-streaming CustomVoice. The role prefix is text-only. Then align
    // the language, speaker, input text and generation start in both streams.
    fn prompt(&mut self, voice: &str, text: &str, direction: &str) -> Result<(Vec<f32>, Vec<f32>)> {
        let cfg = &self.config;
        let c = &cfg["talker_config"];
        let id = |v: &V| v.as_i64().context("语音配置缺少标记编号");
        let spk = c["spk_id"][voice]
            .as_i64()
            .with_context(|| format!("未知配音音色 {voice}"))?;
        let pad = id(&cfg["tts_pad_token_id"])?;
        let mut words = vec![];
        if !direction.is_empty() {
            words.push(id(&cfg["im_start_token_id"])?);
            words.extend(self.tokenizer.encode("user\n"));
            words.extend(self.tokenizer.encode(direction));
            words.push(id(&cfg["im_end_token_id"])?);
            words.extend(self.tokenizer.encode("\n"));
        }
        words.extend([
            id(&cfg["im_start_token_id"])?,
            id(&cfg["assistant_token_id"])?,
        ]);
        words.extend(self.tokenizer.encode("\n"));
        let start = words.len() * H;
        let mut codes = vec![
            id(&c["codec_think_id"])?,
            id(&c["codec_think_bos_id"])?,
            id(&c["codec_language_id"]["chinese"])?,
            id(&c["codec_think_eos_id"])?,
            spk,
        ];
        words.extend([pad; 5]);
        words.push(id(&cfg["tts_bos_token_id"])?);
        words.extend(self.tokenizer.encode(text));
        words.push(id(&cfg["tts_eos_token_id"])?);
        codes.resize(words.len() - start / H, id(&c["codec_pad_id"])?);
        codes.push(id(&c["codec_bos_id"])?);
        words.push(pad);
        let mut x = embed(&mut self.text, words)?;
        let trailing = x[x.len() - H..].to_vec();
        let y = embed(&mut self.codec, codes)?;
        for (a, b) in x[start..].iter_mut().zip(y) {
            *a += b;
        }
        Ok((x, trailing))
    }

    pub fn speak(
        &mut self,
        voice: &str,
        text: &str,
        direction: &str,
        seed: u64,
    ) -> Result<Vec<f32>> {
        let n = text.trim().chars().count();
        ensure!(
            (1..=300).contains(&n) && direction.chars().count() <= 512,
            "每幕需要 1 到 300 字，表演与风格合计最多 512 字"
        );
        let (mut x, trailing) = self.prompt(voice, text, direction)?;
        let mut cache = Vec::with_capacity(KV);
        for _ in 0..KV {
            cache.push(
                Tensor::<f32>::new(&ort::memory::Allocator::default(), [1i64, 8, 0, 128])?
                    .into_dyn(),
            );
        }
        let mut past = 0;
        let mut seen = [false; VOCAB];
        let mut frames = Vec::new();
        let mut rng = StdRng::seed_from_u64(seed);
        let limit = (80 + n * 10).min(2200);
        for frame in 0..limit {
            let cur = x.len() / H;
            let total = past + cur;
            let pos = (past as i64..total as i64).collect::<Vec<_>>().repeat(3);
            let mut inputs: Vec<SessionInputValue> = vec![
                Tensor::from_array(([1, cur, H], x))?.into(),
                Tensor::from_array(([3, 1, cur], pos))?.into(),
                Tensor::from_array(([1, total], vec![1i64; total]))?.into(),
            ];
            inputs.extend(cache.drain(..).map(SessionInputValue::from));
            let out = self.talker.run(inputs.as_slice()).context("预测主声码")?;
            let logits = &floats(&out[0], cur * 3072)?[(cur - 1) * 3072..];
            let first = sample(logits, Some(&seen), frame >= 2, &mut rng)?;
            if first == EOS {
                break;
            }
            seen[first] = true;
            let hidden = &floats(&out[1], cur * H)?[(cur - 1) * H..];
            let state = Tensor::from_array(([1, H], hidden.to_vec()))?;
            cache.extend(out.into_iter().skip(2).map(|(_, v)| v));
            drop(inputs);
            past = total;
            let mut codes = [0i64; GROUPS];
            codes[0] = first as i64;
            // The predictor graph emits all rows but each depends on earlier codes.
            for g in 1..GROUPS {
                let logits = self.predictor.run(ort::inputs![
                    &state,
                    Tensor::from_array(([1, GROUPS], codes.to_vec()))?
                ])?;
                let scores = floats(&logits[0], (GROUPS - 1) * VOCAB)?;
                codes[g] =
                    sample(&scores[(g - 1) * VOCAB..g * VOCAB], None, false, &mut rng)? as i64;
            }
            let residual = self.residual.run(ort::inputs![Tensor::from_array((
                [1, GROUPS],
                codes.to_vec()
            ))?])?;
            x = floats(&residual[0], H)?
                .iter()
                .zip(&trailing)
                .map(|(a, b)| a + b)
                .collect();
            frames.push(codes);
        }
        ensure!(frames.len() < limit, "配音未正常结束，请分短句重试");
        decode(&mut self.decoder, &frames)
    }
}

// The decoder has a fixed 25-frame input. Keep preceding context for each
// continuation and blend the last shared frame instead of padding every cut.
fn decode(session: &mut Session, frames: &[[i64; GROUPS]]) -> Result<Vec<f32>> {
    let mut pcm = Vec::with_capacity(frames.len() * HOP);
    let mut done = 0;
    while done < frames.len() {
        let end = if done == 0 { BLOCK } else { done + 15 }.min(frames.len());
        let start = end.saturating_sub(BLOCK);
        let mut codes = frames[start..end].to_vec();
        codes.resize(BLOCK, frames[end - 1]);
        let chunk = session.run(ort::inputs![Tensor::from_array((
            [1, BLOCK, GROUPS],
            codes.concat()
        ))?])?;
        let wave = floats(&chunk[0], BLOCK * HOP)?;
        let edge = (done - start) * HOP;
        if done > 0 {
            for j in 0..HOP {
                let p = &mut pcm[done * HOP - HOP + j];
                *p += (wave[edge - HOP + j] - *p) * (j as f32 / HOP as f32);
            }
        }
        pcm.extend_from_slice(&wave[edge..(end - start) * HOP]);
        done = end;
    }
    Ok(pcm)
}
