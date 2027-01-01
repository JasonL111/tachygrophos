use std::path::Path;
use tinyasr::{Models, Word};

pub fn load(dir: &Path) -> Result<Models, String> {
    let mut model = Models::load_file(dir.join("zh.tzf"), dir.join("silero_vad.onnx"))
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
            println!("{lang} {text}");
            assert!(text.chars().any(|c| ('一'..='龥').contains(&c)));
        }
    }
}
