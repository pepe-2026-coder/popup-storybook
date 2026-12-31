//! Qwen2 NFC + byte-level BPE, using the model's own vocab and merge ranks.
use super::*;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

pub(super) struct Tokenizer {
    split: Regex,
    bytes: [i64; 256],
    merges: HashMap<(i64, i64), (usize, i64)>,
}

impl Tokenizer {
    pub fn load(dir: &Path) -> Result<Self> {
        let vocab: HashMap<String, i64> = serde_json::from_reader(std::io::BufReader::new(
            fs::File::open(dir.join("vocab.json"))?,
        ))?;
        let id = |s: &str| {
            vocab
                .get(s)
                .copied()
                .filter(|n| (0..151644).contains(n))
                .context("词表与 Qwen3-TTS 不匹配")
        };
        let mut bytes = [0; 256];
        let mut extra = 256;
        for (b, idx) in bytes.iter_mut().enumerate() {
            let cp = match b {
                33..=126 | 161..=172 | 174..=255 => b,
                _ => {
                    extra += 1;
                    extra - 1
                }
            };
            *idx = id(&char::from_u32(cp as u32).unwrap().to_string())?;
        }
        let mut merges = HashMap::new();
        for (rank, line) in fs::read_to_string(dir.join("merges.txt"))?
            .lines()
            .enumerate()
        {
            if line.starts_with("#version:") || line.is_empty() {
                continue;
            }
            let (a, b) = line.split_once(' ').context("分词规则格式错误")?;
            merges.insert((id(a)?, id(b)?), (rank, id(&format!("{a}{b}"))?));
        }
        let split = Regex::new(
            r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+",
        )?;
        Ok(Self {
            bytes,
            merges,
            split,
        })
    }

    pub fn encode(&self, input: &str) -> Vec<i64> {
        let text = input.nfc().collect::<String>();
        let mut result = vec![];
        let mut tail = text.as_str();
        while !tail.is_empty() {
            let mut part = self
                .split
                .find(tail)
                .expect("Qwen tokenizer covers every character")
                .as_str();
            // Leave the final space of a whitespace run attached to the following word.
            if part.len() < tail.len()
                && !part.contains(['\n', '\r'])
                && part.chars().all(char::is_whitespace)
            {
                if let Some((n, _)) = part.char_indices().next_back().filter(|(n, _)| *n > 0) {
                    part = &part[..n]
                }
            }
            tail = &tail[part.len()..];
            let mut tokens = part
                .bytes()
                .map(|b| self.bytes[b as usize])
                .collect::<Vec<_>>();
            while let Some((_, pair, replacement)) = tokens
                .windows(2)
                .filter_map(|w| {
                    let key = (w[0], w[1]);
                    self.merges.get(&key).map(|&(rank, id)| (rank, key, id))
                })
                .min_by_key(|t| t.0)
            {
                let (mut i, mut j) = (0, 0);
                while i < tokens.len() {
                    if i + 1 < tokens.len() && (tokens[i], tokens[i + 1]) == pair {
                        tokens[j] = replacement;
                        i += 2;
                    } else {
                        tokens[j] = tokens[i];
                        i += 1;
                    }
                    j += 1;
                }
                tokens.truncate(j);
            }
            result.extend(tokens);
        }
        result
    }
}
