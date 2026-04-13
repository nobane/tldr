use std::sync::Arc;
use wordchipper::{disk_cache::WordchipperDiskCache, load_vocab, Tokenizer, TokenizerOptions};

pub trait TokenCounter {
    fn count_tokens(&self, text: &str) -> usize;
}

pub struct OpenAITokenizer {
    tokenizer: Arc<Tokenizer<u32>>,
}

impl OpenAITokenizer {
    pub fn new(model: &str) -> Self {
        let mut disk_cache = WordchipperDiskCache::default();

        // Map model names to OpenAI vocabularies
        // Using "openai:o200k_harmony" for gpt-4o family
        // Using "openai:cl100k_base" for gpt-4, gpt-3.5-turbo
        let vocab_name = if model.contains("gpt-4o") || model.contains("o1") || model.contains("o3") {
            "openai:o200k_harmony"
        } else {
            "openai:cl100k_base"
        };

        let loaded = load_vocab(vocab_name, &mut disk_cache)
            .expect("failed to load wordchipper vocabulary");

        let tokenizer = TokenizerOptions::default().build(loaded.vocab().clone());

        Self { tokenizer }
    }
}

impl TokenCounter for OpenAITokenizer {
    fn count_tokens(&self, text: &str) -> usize {
        self.tokenizer
            .encoder()
            .try_encode(text, None)
            .map(|tokens| tokens.len())
            .unwrap_or_else(|_| ((text.len() as f64) / 2.6) as usize)
    }
}

pub struct HeuristicTokenizer;

impl TokenCounter for HeuristicTokenizer {
    fn count_tokens(&self, text: &str) -> usize {
        // Conservative: ~2.6 bytes per token on mixed content.
        ((text.len() as f64) / 2.6) as usize
    }
}

pub fn get_tokenizer(provider: &str, model: &str) -> Box<dyn TokenCounter> {
    if provider == "openai" {
        Box::new(OpenAITokenizer::new(model))
    } else {
        Box::new(HeuristicTokenizer)
    }
}
