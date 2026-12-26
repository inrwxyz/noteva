use std::collections::HashMap;
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Globalization::{
    ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};

#[derive(Debug, Clone)]
pub struct SpellError {
    pub start_char: usize,
    pub len_char: usize,
    pub start_u16: u32,
    pub len_u16: u32,
    pub word: String,
}

pub struct SpellChecker {
    factory: Option<ISpellCheckerFactory>,
    checker: Option<ISpellChecker>,
    active_lang: String,
    cache_text_hash: u64,
    pub cached_errors: Vec<SpellError>,
    suggest_cache: HashMap<String, Vec<String>>,
}

fn fnv1a_hash(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn pwstr_to_string_and_free(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let mut len = 0usize;
        while *p.0.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len));
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn u16_to_char_offset(text: &str, target_u16: u32) -> usize {
    let mut acc = 0u32;
    for (ci, ch) in text.chars().enumerate() {
        if acc >= target_u16 {
            return ci;
        }
        acc += ch.len_utf16() as u32;
    }
    text.chars().count()
}

/// Returns true if the span lies inside Markdown metadata, code, links, paths, or identifiers
/// that should not receive prose spellcheck underlines.
fn is_ignored_span(text: &str, start_char: usize, len_char: usize) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let end = (start_char + len_char).min(chars.len());
    if start_char >= end {
        return true;
    }
    let word: String = chars[start_char..end].iter().collect();
    if word.len() <= 1
        || word.contains("http")
        || word.contains("://")
        || word.contains('_')
        || word.contains('-')
        || word.contains('/')
        || word.contains('\\')
        || word.contains('.')
        || word.chars().any(|c| c.is_ascii_digit())
    {
        return true;
    }
    let prefix: String = chars[..start_char].iter().collect();
    let suffix: String = chars[end..].iter().collect();

    // Skip YAML frontmatter block (`---\n...\n---`) at the top of the document.
    if text.starts_with("---\n") || text.starts_with("---\r\n") {
        let after_open = text.find('\n').map(|i| i + 1).unwrap_or(0);
        if let Some(close_rel) = text[after_open..].find("\n---") {
            let fm_end_byte = after_open + close_rel + 4;
            let fm_end_char = text[..fm_end_byte.min(text.len())].chars().count();
            if start_char <= fm_end_char {
                return true;
            }
        }
    }
    // Skip fenced code blocks (odd number of ``` delimiters before caret).
    if prefix.matches("```").count() % 2 == 1 {
        return true;
    }
    // Skip inline `code` spans on the current line.
    let line_prefix = prefix.rsplit('\n').next().unwrap_or(&prefix);
    if line_prefix.matches('`').count() % 2 == 1 {
        return true;
    }
    // Skip tags like #design or #app/client.
    if let Some(prev) = line_prefix.chars().next_back() {
        if prev == '#' || prev == '/' || prev == '\\' || prev == '_' {
            return true;
        }
    }
    // Skip words inside [[...]], ![[...]], or <!-- ... -->.
    if let Some(open) = prefix.rfind("[[") {
        let closed = prefix[open + 2..].contains("]]");
        if !closed && suffix.contains("]]") {
            return true;
        }
    }
    if let Some(open) = prefix.rfind("<!--") {
        let closed = prefix[open + 4..].contains("-->");
        if !closed && suffix.contains("-->") {
            return true;
        }
    }
    false
}

impl SpellChecker {
    pub fn new(lang_tag: &str) -> Self {
        let factory: Option<ISpellCheckerFactory> = unsafe {
            CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).ok()
        };
        let mut me = Self {
            factory,
            checker: None,
            active_lang: String::new(),
            cache_text_hash: 0,
            cached_errors: Vec::new(),
            suggest_cache: HashMap::new(),
        };
        me.set_language(lang_tag);
        me
    }

    pub fn supported_languages(&self) -> Vec<String> {
        let Some(ref factory) = self.factory else {
            return Vec::new();
        };
        let mut out = Vec::new();
        unsafe {
            if let Ok(en) = factory.SupportedLanguages() {
                let mut buf = [PWSTR::null(); 1];
                let mut fetched = 0u32;
                while en.Next(&mut buf, Some(&mut fetched)).is_ok() && fetched > 0 {
                    let s = pwstr_to_string_and_free(buf[0]);
                    if !s.is_empty() {
                        out.push(s);
                    }
                    buf[0] = PWSTR::null();
                    fetched = 0;
                }
            }
        }
        out.sort();
        out
    }

    pub fn set_language(&mut self, lang_tag: &str) {
        let target = if lang_tag.trim().is_empty() { "en-US" } else { lang_tag.trim() };
        if self.active_lang.eq_ignore_ascii_case(target) && self.checker.is_some() {
            return;
        }
        self.checker = None;
        self.active_lang = target.to_string();
        self.cache_text_hash = 0;
        self.cached_errors.clear();
        self.suggest_cache.clear();

        let Some(ref factory) = self.factory else {
            return;
        };
        let candidates = [target, "en-US", "en-GB"];
        for tag in candidates {
            let wide = HSTRING::from(tag);
            let ok = unsafe {
                factory
                    .IsSupported(PCWSTR(wide.as_ptr()))
                    .map(|b| b.as_bool())
                    .unwrap_or(false)
            };
            if ok {
                if let Ok(c) = unsafe { factory.CreateSpellChecker(PCWSTR(wide.as_ptr())) } {
                    self.checker = Some(c);
                    self.active_lang = tag.to_string();
                    return;
                }
            }
        }
    }

    pub fn active_language(&self) -> &str {
        &self.active_lang
    }

    pub fn refresh(&mut self, text: &str, enabled: bool) {
        if !enabled || self.checker.is_none() || text.is_empty() {
            self.cached_errors.clear();
            self.cache_text_hash = 0;
            return;
        }
        let h = fnv1a_hash(text);
        if h == self.cache_text_hash {
            return;
        }
        self.cache_text_hash = h;
        self.cached_errors.clear();

        let Some(ref checker) = self.checker else {
            return;
        };
        // Cap live spellcheck input to keep editing responsive on very long drafts.
        let slice_end = if text.len() > 24_000 {
            let mut e = 24_000;
            while !text.is_char_boundary(e) {
                e -= 1;
            }
            e
        } else {
            text.len()
        };
        let sample = &text[..slice_end];
        let wide = HSTRING::from(sample);
        unsafe {
            let Ok(en) = checker.Check(PCWSTR(wide.as_ptr())) else {
                return;
            };
            for _ in 0..160 {
                let mut err = None;
                let hr = en.Next(&mut err);
                if hr.is_err() {
                    break;
                }
                let Some(sp) = err else {
                    break;
                };
                let start_u16 = sp.StartIndex().unwrap_or(0);
                let len_u16 = sp.Length().unwrap_or(0);
                if len_u16 == 0 {
                    continue;
                }
                let start_char = u16_to_char_offset(sample, start_u16);
                let end_char = u16_to_char_offset(sample, start_u16 + len_u16);
                let len_char = end_char.saturating_sub(start_char);
                if is_ignored_span(sample, start_char, len_char) {
                    continue;
                }
                let word: String = sample.chars().skip(start_char).take(len_char).collect();
                // Skip non-Latin scripts (e.g. Bengali, Hindi, Arabic, CJK) when using a Latin spellcheck dictionary.
                if is_latin_lang(&self.active_lang) && word.chars().any(|c| c.is_alphabetic() && !c.is_ascii_alphabetic() && !('\u{00C0}'..='\u{024F}').contains(&c)) {
                    continue;
                }
                self.cached_errors.push(SpellError {
                    start_char,
                    len_char,
                    start_u16,
                    len_u16,
                    word,
                });
            }
        }
    }

    pub fn error_at_char(&self, char_idx: usize) -> Option<&SpellError> {
        self.cached_errors
            .iter()
            .find(|e| char_idx >= e.start_char && char_idx <= e.start_char + e.len_char)
    }

    pub fn suggestions(&mut self, word: &str, max: usize) -> Vec<String> {
        let key = word.to_ascii_lowercase();
        if let Some(hit) = self.suggest_cache.get(&key) {
            return hit.iter().take(max).cloned().collect();
        }
        let Some(ref checker) = self.checker else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let wide = HSTRING::from(word);
        unsafe {
            if let Ok(en) = checker.Suggest(PCWSTR(wide.as_ptr())) {
                let mut buf = [PWSTR::null(); 1];
                let mut fetched = 0u32;
                while out.len() < 8 && en.Next(&mut buf, Some(&mut fetched)).is_ok() && fetched > 0 {
                    let s = pwstr_to_string_and_free(buf[0]);
                    if !s.is_empty() && s != word {
                        out.push(s);
                    }
                    buf[0] = PWSTR::null();
                    fetched = 0;
                }
            }
        }
        self.suggest_cache.insert(key, out.clone());
        out.into_iter().take(max).collect()
    }
}

fn is_latin_lang(tag: &str) -> bool {
    let base = tag.split('-').next().unwrap_or(tag).to_ascii_lowercase();
    !matches!(base.as_str(), "bn" | "hi" | "ar" | "fa" | "ur" | "he" | "zh" | "ja" | "ko" | "ru" | "uk" | "el" | "th" | "ta" | "te" | "ml" | "kn" | "gu" | "pa")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_non_latin_words_under_english_spellcheck() {
        assert!(is_latin_lang("en-US"));
        assert!(!is_latin_lang("bn-BD"));
        let bn_word = "বাংলা";
        assert!(bn_word.chars().any(|c| c.is_alphabetic() && !c.is_ascii_alphabetic() && !('\u{00C0}'..='\u{024F}').contains(&c)));
        let en_word = "mistkae";
        assert!(!en_word.chars().any(|c| c.is_alphabetic() && !c.is_ascii_alphabetic() && !('\u{00C0}'..='\u{024F}').contains(&c)));
    }

    #[test]
    fn skips_frontmatter_code_paths_and_identifiers() {
        let md = "---\ninitial_native_release: foo\n---\n\nSee `samplevar` and [[my-doc]] and #app/rust.\n\n```rust\nlet foobar = 1;\n```\n\nPlain teh typo.";
        let fm_pos = md.find("foo").unwrap();
        assert!(is_ignored_span(md, fm_pos, 3));
        let code_pos = md.find("samplevar").unwrap();
        assert!(is_ignored_span(md, code_pos, 9));
        let link_pos = md.find("my-doc").unwrap();
        assert!(is_ignored_span(md, link_pos, 6));
        let tag_pos = md.find("app").unwrap();
        assert!(is_ignored_span(md, tag_pos, 3));
        let fence_pos = md.find("foobar").unwrap();
        assert!(is_ignored_span(md, fence_pos, 6));
        let prose_pos = md.find("teh").unwrap();
        assert!(!is_ignored_span(md, prose_pos, 3));
    }
}
