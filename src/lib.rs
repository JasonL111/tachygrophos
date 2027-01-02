use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};
use tinyasr::{Models, Word};

const MANIFEST: &str = include_str!("../packaging/models.sha256");

// Verify the actual bytes passed to both parsers. Reopening by pathname after
// verification could parse different data. Bound reads even for a bad file.
fn verified(dir: &Path, name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let expected = MANIFEST
        .lines()
        .filter_map(|line| line.split_once("  "))
        .find_map(|(sha, file)| (file == name).then_some(sha))
        .ok_or_else(|| format!("模型清单缺少 {name}"))?;
    let path = dir.join(name);
    let file =
        std::fs::File::open(&path).map_err(|e| format!("无法打开模型 {} ({e})", path.display()))?;
    let mut data =
        Vec::with_capacity(file.metadata().map_or(0, |m| m.len().min(limit) + 1) as usize);
    let mut file = file.take(limit + 1);
    file.read_to_end(&mut data)
        .map_err(|e| format!("无法读取模型 {} ({e})", path.display()))?;
    if data.len() as u64 > limit || format!("{:x}", Sha256::digest(&data)) != expected {
        return Err(format!(
            "模型 {name} 未通过 SHA-256 校验，请重新安装匹配此版本的模型。"
        ));
    }
    Ok(data)
}
pub fn verify_models(dir: &Path) -> Result<(), String> {
    verified(dir, "silero_vad.onnx", 4 * 1024 * 1024)?;
    verified(dir, "zh.tzf", 64 * 1024 * 1024)?;
    Ok(())
}

pub fn load(dir: &Path) -> Result<Models, String> {
    let vad = verified(dir, "silero_vad.onnx", 4 * 1024 * 1024)?;
    let asr = verified(dir, "zh.tzf", 64 * 1024 * 1024)?;
    let mut model = Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(|err| format!("无法加载中文模型，请检查 {} ({err})", dir.display()))?;
    model.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    Ok(model)
}

pub fn append(text: &mut String, words: Vec<Word>) {
    for word in words {
        if !word.join && !text.is_empty() {
            text.push(' ')
        }
        text.push_str(&word.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unpublished_model_before_parsing() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["zh.tzf", "silero_vad.onnx"] {
            std::fs::write(dir.path().join(name), b"wrong model").unwrap();
            assert!(
                matches!(verified(dir.path(),name,1024),Err(e) if e.contains(name)&&e.contains("SHA-256"))
            );
        }
        assert!(matches!(load(dir.path()),Err(e) if e.contains("SHA-256")));
    }

    #[test]
    #[ignore = "requires local models and a Mandarin speech sample"]
    fn mandarin() {
        let model = load(Path::new(&std::env::var("MODEL_DIR").unwrap())).unwrap();
        let raw = std::fs::read(std::env::var("TEST_PCM").unwrap()).unwrap();
        for lang in ["zh-Hans", "zh-Hant"] {
            let mut tr = tinyasr::Transcription::new(&model, lang, 4).unwrap();
            let mut text = String::new();
            for bytes in raw.chunks(32000) {
                tr.push(
                    &bytes
                        .chunks_exact(2)
                        .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.)
                        .collect::<Vec<_>>(),
                );
                for words in tr.by_ref() {
                    append(&mut text, words);
                }
            }
            tr.finish();
            for words in tr {
                append(&mut text, words)
            }
            println!("{lang} 字符数 {}", text.chars().count());
            assert!(text.chars().any(|c| ('一'..='龥').contains(&c)));
        }
    }
}
