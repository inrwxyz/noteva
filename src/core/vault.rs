use crate::core::crypto::{
    b64_decode, b64_encode, decrypt_bytes_with_key, derive_key, encrypt_bytes_with_key,
    generate_salt,
};
use crate::core::templates::{ensure_default_templates, load_template};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::SystemInformation::GetLocalTime;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    BookChapter,
    Journal,
    Story,
    Script,
    Document,
    General,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BookMeta {
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    pub created: String,
    pub encrypted: bool,
    pub enc_salt_b64: Option<String>,
    pub sync_enabled: bool,
    pub word_goal: usize,
    pub doc_refs: Vec<String>,
}

impl Default for BookMeta {
    fn default() -> Self {
        Self {
            title: "Untitled Book".to_string(),
            subtitle: String::new(),
            cover: None,
            created: today_iso(),
            encrypted: false,
            enc_salt_b64: None,
            sync_enabled: false,
            word_goal: 500,
            doc_refs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BookInfo {
    pub slug: String,
    pub meta: BookMeta,
    pub chapter_count: usize,
    pub doc_ref_count: usize,
    pub done_count: usize,
    pub total_words: usize,
    pub cover_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct NoteEntry {
    pub path: PathBuf,
    pub stem: String,
    pub kind: NoteKind,
    pub book_slug: String,
    pub book_title: String,
    pub title: String,
    pub date: String,
    pub word_count: usize,
    pub links: Vec<String>,
    pub tags: Vec<String>,
    pub encrypted: bool,
    pub done: bool,
    pub external: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashItem {
    pub id: String,
    pub original_rel: String,
    pub display_name: String,
    pub is_book: bool,
    pub deleted_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct Vault {
    pub root: PathBuf,
    pub external_folders: Vec<PathBuf>,
    pub auto_detect_external: bool,
    pub books: Vec<BookInfo>,
    pub notes: Vec<NoteEntry>,
}

const DONE_MARKER: &str = "<!-- noteva:done -->";
const DONE_STATE_FILE: &str = ".noteva-done.json";

pub fn today_iso() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
}

pub fn now_stamp() -> String {
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute
    )
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "note".to_string()
    } else {
        out
    }
}

pub fn count_words(text: &str) -> usize {
    let mut cleaned = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        cleaned.push_str(&rest[..start]);
        if let Some(end_rel) = rest[start + 4..].find("-->") {
            cleaned.push(' ');
            rest = &rest[start + 4 + end_rel + 3..];
        } else {
            rest = "";
            break;
        }
    }
    cleaned.push_str(rest);
    cleaned.split_whitespace().count()
}

pub fn is_note_done(text: &str) -> bool {
    text.lines().any(|l| l.trim() == DONE_MARKER)
}

pub fn toggle_done_marker(text: &str) -> String {
    if is_note_done(text) {
        text.lines()
            .filter(|l| l.trim() != DONE_MARKER)
            .collect::<Vec<_>>()
            .join("\n")
    } else if text.ends_with('\n') {
        format!("{text}{DONE_MARKER}\n")
    } else {
        format!("{text}\n{DONE_MARKER}\n")
    }
}

pub fn extract_wikilinks(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut in_fence = false;
    let mut in_frontmatter = false;
    let mut saw_first_line = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if !saw_first_line {
            saw_first_line = true;
            if trimmed == "---" {
                in_frontmatter = true;
                continue;
            }
        } else if in_frontmatter {
            if trimmed == "---" || trimmed == "..." {
                in_frontmatter = false;
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }

        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut code_ticks = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                let mut run = 0usize;
                while i + run < bytes.len() && bytes[i + run] == b'`' {
                    run += 1;
                }
                if code_ticks == 0 {
                    code_ticks = run;
                } else if run == code_ticks {
                    code_ticks = 0;
                }
                i += run;
                continue;
            }
            if code_ticks == 0 && bytes[i] == b'[' && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                // Skip image embeds formatted as ![[file.png]] when collecting note links.
                if i > 0 && bytes[i - 1] == b'!' {
                    i += 2;
                    continue;
                }
                let after = &line[i + 2..];
                if let Some(end) = after.find("]]") {
                    let raw = after[..end].trim();
                    let target = raw.split('|').next().unwrap_or(raw).trim();
                    if !target.is_empty()
                        && !target.contains('`')
                        && !links.iter().any(|l: &String| l.eq_ignore_ascii_case(target))
                    {
                        links.push(target.to_string());
                    }
                    i += 2 + end + 2;
                    continue;
                } else {
                    break;
                }
            }
            i += 1;
        }
    }
    links
}

pub fn extract_image_tags(text: &str) -> Vec<(usize, String)> {
    let mut tags = Vec::new();
    for (line_idx, line) in text.lines().enumerate() {
        let mut rest = line;
        while let Some(start) = rest.find("![[") {
            let after = &rest[start + 3..];
            let Some(end) = after.find("]]") else {
                break;
            };
            let raw = after[..end].trim();
            let name = raw.split('|').next().unwrap_or(raw).trim();
            if !name.is_empty() {
                tags.push((line_idx, name.to_string()));
            }
            rest = &after[end + 2..];
        }
    }
    tags
}

pub fn active_image_tag_index(text: &str, scroll_ratio: f32) -> Option<usize> {
    let tags = extract_image_tags(text);
    if tags.is_empty() {
        return None;
    }
    let total_lines = text.lines().count().max(1);
    let view_line =
        (scroll_ratio.clamp(0.0, 1.0) * total_lines.saturating_sub(1) as f32).round() as usize;
    let mut best_idx = 0usize;
    let mut best_dist = usize::MAX;
    for (i, (line_idx, _)) in tags.iter().enumerate() {
        let dist = line_idx.abs_diff(view_line);
        if dist < best_dist {
            best_dist = dist;
            best_idx = i;
        }
    }
    Some(best_idx)
}

fn note_stem_from_path(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("note");
    if let Some(base) = name.strip_suffix(".md.enc") {
        base.to_string()
    } else if let Some(base) = name.strip_suffix(".md") {
        base.to_string()
    } else {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("note")
            .to_string()
    }
}

fn is_enc_note_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase().ends_with(".md.enc"))
        .unwrap_or(false)
}

fn is_plain_md_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase().ends_with(".md"))
        .unwrap_or(false)
}

fn title_from_content_or_stem(content: &str, stem: &str) -> String {
    for line in content.lines() {
        let tr = line.trim();
        if let Some(h) = tr.strip_prefix("# ") {
            let clean = h.trim();
            if !clean.is_empty() {
                return clean.to_string();
            }
        }
        if !tr.is_empty() && !tr.starts_with("<!--") {
            break;
        }
    }
    stem_to_display_title(stem)
}

fn replace_leading_h1(content: &str, new_title: &str) -> Option<String> {
    let mut offset = 0usize;
    for seg in content.split_inclusive('\n') {
        let trimmed = seg.trim();
        if trimmed.is_empty() || trimmed.starts_with("<!--") {
            offset += seg.len();
            continue;
        }
        if trimmed.starts_with("# ") {
            let ending = if seg.ends_with("\r\n") {
                "\r\n"
            } else if seg.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let mut out = String::with_capacity(content.len() + new_title.len());
            out.push_str(&content[..offset]);
            out.push_str("# ");
            out.push_str(new_title);
            out.push_str(ending);
            out.push_str(&content[offset + seg.len()..]);
            return Some(out);
        }
        return None;
    }
    None
}

fn stem_to_display_title(stem: &str) -> String {
    // Keep ISO dates (YYYY-MM-DD) formatted with hyphens.
    let bytes = stem.as_bytes();
    if bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
    {
        return stem.to_string();
    }
    // Strip leading numeric ordering prefix like "01-" when displaying chapter titles.
    let stripped = if stem.len() > 3
        && stem.as_bytes()[0].is_ascii_digit()
        && stem.as_bytes()[1].is_ascii_digit()
        && stem.as_bytes()[2] == b'-'
    {
        &stem[3..]
    } else {
        stem
    };
    let mut out = String::new();
    for (i, part) in stripped.split(['-', '_']).filter(|s| !s.is_empty()).enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            for uc in c.to_uppercase() {
                out.push(uc);
            }
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        stem.replace(['-', '_'], " ")
    } else {
        out
    }
}

fn parse_date_from_stem_or_meta(stem: &str) -> String {
    let bytes = stem.as_bytes();
    if bytes.len() >= 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
    {
        return stem[..10].to_string();
    }
    today_iso()
}

fn safe_unique_filename(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut target = dir.join(format!("{base}.{ext}"));
    let mut k = 2usize;
    while target.exists() {
        target = dir.join(format!("{base}-{k}.{ext}"));
        k += 1;
    }
    target
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn move_path_safe(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    if src.is_dir() {
        copy_dir_all(src, dst).map_err(|e| e.to_string())?;
        fs::remove_dir_all(src).map_err(|e| e.to_string())?;
    } else {
        fs::copy(src, dst).map_err(|e| e.to_string())?;
        fs::remove_file(src).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn decode_salt_b64(b64: &str) -> Result<[u8; 16], String> {
    let bytes = b64_decode(b64)?;
    if bytes.len() != 16 {
        return Err("Invalid encryption salt length".to_string());
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&bytes);
    Ok(salt)
}

fn canonical_key(p: &Path) -> String {
    let base = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    base.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn file_fingerprint(path: &Path) -> Option<(String, usize, u64)> {
    let fname = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let bytes = fs::read(path).ok()?;
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in &bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Some((fname, bytes.len(), h))
}

impl Vault {
    pub fn open(root: PathBuf) -> Self {
        let _ = fs::create_dir_all(&root);
        ensure_default_templates(&root);
        let mut vault = Self {
            root,
            external_folders: Vec::new(),
            auto_detect_external: true,
            books: Vec::new(),
            notes: Vec::new(),
        };
        vault.reload();
        if vault.notes.is_empty() && vault.books.is_empty() {
            vault.seed_initial_content();
            vault.reload();
        }
        vault
    }

    fn seed_initial_content(&self) {
        let book_dir = self.root.join("books").join("my-life-story");
        let journal_dir = self.root.join("journal");
        let story_dir = self.root.join("stories");
        let _ = fs::create_dir_all(&book_dir);
        let _ = fs::create_dir_all(&journal_dir);
        let _ = fs::create_dir_all(&story_dir);

        let today = today_iso();
        let meta = BookMeta {
            title: "My Life Story".to_string(),
            subtitle: "Chapters & memories".to_string(),
            cover: None,
            created: today.clone(),
            ..Default::default()
        };
        if let Ok(json) = serde_json::to_string_pretty(&meta) {
            let _ = fs::write(book_dir.join("meta.json"), json);
        }

        let ch1 = format!(
            "Every book starts with a quiet first page.\n\n\
            Use **bold**, *italic*, or ==highlight== to mark lines that matter, and connect related notes with [[{today}]] or [[the-night-platform]].\n\n\
            > Stored as plain Markdown so any text editor can read it directly.\n"
        );
        let ch2 = "Notes on late-night projects, ideas, and tools built along the way.\n\n\
            Link back to [[01-beginnings]] anytime.\n";
        let daily = format!(
            "First entry inside Noteva. Continue drafting [[01-beginnings]] when ready.\n"
        );
        let story = "Rain lingered on the glass long after the last train pulled away. Only the station clock moved across the quiet platform.\n\n\
            Related draft: [[01-beginnings]].\n";

        let _ = fs::write(book_dir.join("01-beginnings.md"), ch1);
        let _ = fs::write(book_dir.join("02-building-things.md"), ch2);
        let _ = fs::write(journal_dir.join(format!("{today}.md")), daily);
        let _ = fs::write(story_dir.join("the-night-platform.md"), story);
    }

    pub fn reload(&mut self) {
        self.reload_with_keys(&HashMap::new());
    }

    pub fn set_external_folders(&mut self, folders: &[PathBuf], book_keys: &HashMap<String, Zeroizing<[u8; 32]>>) {
        self.external_folders = folders.to_vec();
        self.reload_with_keys(book_keys);
    }

    pub fn set_auto_detect_external(&mut self, enabled: bool, book_keys: &HashMap<String, Zeroizing<[u8; 32]>>) {
        self.auto_detect_external = enabled;
        self.reload_with_keys(book_keys);
    }

    fn read_done_set(&self) -> Vec<String> {
        let p = self.root.join(DONE_STATE_FILE);
        fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    fn write_done_set(&self, items: &[String]) -> Result<(), String> {
        let p = self.root.join(DONE_STATE_FILE);
        let json = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
        crate::core::atomic::write_atomic(&p, json.as_bytes())
    }

    pub fn reload_with_keys(&mut self, book_keys: &HashMap<String, Zeroizing<[u8; 32]>>) {
        self.books.clear();
        self.notes.clear();
        let books_root = self.root.join("books");
        let mut book_titles: HashMap<String, String> = HashMap::new();

        if let Ok(rd) = fs::read_dir(&books_root) {
            let mut dirs_sorted: Vec<PathBuf> =
                rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs_sorted.sort();
            for bdir in dirs_sorted {
                let slug = bdir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("book")
                    .to_string();
                let meta = self.read_book_meta(&slug);
                let cover_path = meta
                    .cover
                    .as_ref()
                    .map(|c| bdir.join(c))
                    .filter(|p| p.is_file());
                book_titles.insert(slug.clone(), meta.title.clone());

                let mut ch_files: Vec<PathBuf> = Vec::new();
                if let Ok(crd) = fs::read_dir(&bdir) {
                    for e in crd.flatten() {
                        let p = e.path();
                        if p.is_file() && (is_plain_md_file(&p) || is_enc_note_file(&p)) {
                            ch_files.push(p);
                        }
                    }
                }
                ch_files.sort();
                let ch_count = ch_files.len();
                let mut done_count = 0usize;
                let mut total_words = 0usize;
                for p in ch_files {
                    self.push_note(&p, NoteKind::BookChapter, &slug, &meta.title, book_keys);
                    if let Some(last) = self.notes.last() {
                        if last.done {
                            done_count += 1;
                        }
                        total_words += last.word_count;
                    }
                }
                self.books.push(BookInfo {
                    slug,
                    meta,
                    chapter_count: ch_count,
                    doc_ref_count: 0,
                    done_count,
                    total_words,
                    cover_path,
                });
            }
        }

        self.scan_md_dir(&self.root.join("journal"), NoteKind::Journal, "journal", "Daily Journal", book_keys);
        self.scan_md_dir(&self.root.join("stories"), NoteKind::Story, "stories", "Stories", book_keys);
        self.scan_md_dir(&self.root.join("scripts"), NoteKind::Script, "scripts", "Scripts", book_keys);
        self.scan_md_dir(&self.root.join("documents"), NoteKind::Document, "documents", "Documents", book_keys);

        // Root-level Markdown files (supports opening an existing Markdown folder directly).
        if let Ok(rd) = fs::read_dir(&self.root) {
            let mut root_files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_plain_md_file(p))
                .collect();
            root_files.sort();
            for p in root_files {
                self.push_note(&p, NoteKind::General, "vault", "Notes", book_keys);
            }
        }
        // Scan extra top-level subfolders (skip built-in, hidden, and templates folders).
        if let Ok(rd) = fs::read_dir(&self.root) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name.starts_with('.')
                    || matches!(
                        name.to_ascii_lowercase().as_str(),
                        "books" | "journal" | "stories" | "scripts" | "documents" | "assets" | "templates"
                    )
                {
                    continue;
                }
                if !book_titles.contains_key(name) {
                    self.scan_md_dir(&p, NoteKind::General, name, name, book_keys);
                }
            }
        }

        // Scan user-linked external Markdown folders (read/write only; never encrypted or locked).
        if self.auto_detect_external {
            let ext_list = self.external_folders.clone();
            for folder in ext_list {
                if !folder.is_dir() || canonical_key(&folder) == canonical_key(&self.root) {
                    continue;
                }
                let label = folder
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("External")
                    .to_string();
                let slug = format!("ext:{}", slugify(&label));
                self.scan_md_dir_ext(&folder, NoteKind::Document, &slug, &label, book_keys, true);
            }
        }

        // Deduplicate by physical canonical path and drop byte-identical external copies so
        // linking overlapping or mirrored folders never lists the same note twice.
        let mut seen_paths = std::collections::HashSet::new();
        let mut seen_content = std::collections::HashSet::new();
        self.notes.retain(|n| {
            let pkey = canonical_key(&n.path);
            if !seen_paths.insert(pkey) {
                return false;
            }
            let fp = file_fingerprint(&n.path);
            if n.external {
                if let Some(key) = fp {
                    if !seen_content.insert(key) {
                        return false;
                    }
                }
            } else if let Some(key) = fp {
                seen_content.insert(key);
            }
            true
        });

        // Apply clean sidecar done flags (keeps Markdown files free of marker comments).
        let done_set = self.read_done_set();
        if !done_set.is_empty() {
            let root = self.root.clone();
            for n in &mut self.notes {
                let key = n
                    .path
                    .strip_prefix(&root)
                    .map(|rel| rel.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| n.path.to_string_lossy().replace('\\', "/"));
                if done_set.iter().any(|x| x == &key) {
                    n.done = true;
                }
            }
            for b in &mut self.books {
                b.done_count = self
                    .notes
                    .iter()
                    .filter(|n| n.book_slug == b.slug && n.done)
                    .count();
            }
        }

        // Resolve bundled document reference counts and include their words/done status on books.
        for b in &mut self.books {
            let mut ref_count = 0usize;
            let mut extra_words = 0usize;
            let mut extra_done = 0usize;
            for rel in &b.meta.doc_refs {
                let target = self.root.join(Path::new(rel));
                if let Some(note) = self.notes.iter().find(|n| n.path == target) {
                    ref_count += 1;
                    extra_words += note.word_count;
                    if note.done {
                        extra_done += 1;
                    }
                }
            }
            b.doc_ref_count = ref_count;
            b.total_words += extra_words;
            b.done_count += extra_done;
        }
    }

    fn scan_md_dir(
        &mut self,
        dir: &Path,
        kind: NoteKind,
        slug: &str,
        title: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) {
        self.scan_md_dir_ext(dir, kind, slug, title, book_keys, false);
    }

    fn scan_md_dir_ext(
        &mut self,
        dir: &Path,
        kind: NoteKind,
        slug: &str,
        title: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
        external: bool,
    ) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if external && canonical_key(&p) == canonical_key(&self.root) {
                    continue;
                }
                self.scan_md_dir_ext(&p, kind, slug, title, book_keys, external);
            } else if p.is_file() && is_plain_md_file(&p) {
                self.push_note_ext(&p, kind, slug, title, book_keys, external);
            }
        }
    }

    fn push_note(
        &mut self,
        path: &Path,
        kind: NoteKind,
        book_slug: &str,
        book_title: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) {
        self.push_note_ext(path, kind, book_slug, book_title, book_keys, false);
    }

    fn push_note_ext(
        &mut self,
        path: &Path,
        kind: NoteKind,
        book_slug: &str,
        book_title: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
        external: bool,
    ) {
        let stem = note_stem_from_path(path);
        let encrypted = is_enc_note_file(path);
        let content = if encrypted {
            book_keys
                .get(book_slug)
                .and_then(|k| fs::read(path).ok().and_then(|b| decrypt_bytes_with_key(k, &b).ok()))
                .and_then(|plain| String::from_utf8(plain.to_vec()).ok())
                .unwrap_or_default()
        } else {
            fs::read_to_string(path).unwrap_or_default()
        };
        let title = if encrypted && content.is_empty() {
            stem_to_display_title(&stem)
        } else {
            title_from_content_or_stem(&content, &stem)
        };
        let date = parse_date_from_stem_or_meta(&stem);
        let word_count = count_words(&content);
        let links = extract_wikilinks(&content);
        let tags = crate::core::markdown::collect_tags_from_text(&content);
        let done = is_note_done(&content);
        self.notes.push(NoteEntry {
            path: path.to_path_buf(),
            stem,
            kind,
            book_slug: book_slug.to_string(),
            book_title: book_title.to_string(),
            title,
            date,
            word_count,
            links,
            tags,
            encrypted,
            done,
            external,
        });
    }

    pub fn read_book_meta(&self, slug: &str) -> BookMeta {
        let meta_path = self.root.join("books").join(slug).join("meta.json");
        fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_else(|| BookMeta {
                title: stem_to_display_title(slug),
                ..Default::default()
            })
    }

    fn write_book_meta(&self, slug: &str, meta: &BookMeta) -> Result<(), String> {
        let dir = self.root.join("books").join(slug);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
        crate::core::atomic::write_atomic(&dir.join("meta.json"), json.as_bytes())
    }

    pub fn book_slug_for_path(&self, path: &Path) -> Option<String> {
        self.notes
            .iter()
            .find(|n| n.path == path)
            .map(|n| n.book_slug.clone())
    }

    pub fn is_book_encrypted(&self, slug: &str) -> bool {
        self.books
            .iter()
            .find(|b| b.slug == slug)
            .map(|b| b.meta.encrypted)
            .unwrap_or(false)
    }

    pub fn encrypted_book_count(&self) -> usize {
        self.books.iter().filter(|b| b.meta.encrypted).count()
    }

    pub fn derive_book_key(&self, slug: &str, passphrase: &str) -> Result<Zeroizing<[u8; 32]>, String> {
        let meta = self.read_book_meta(slug);
        let salt_b64 = meta
            .enc_salt_b64
            .as_deref()
            .ok_or("Missing book encryption salt")?;
        let salt = decode_salt_b64(salt_b64)?;
        derive_key(passphrase, &salt)
    }

    pub fn verify_book_key(&self, slug: &str, key: &[u8; 32]) -> Result<(), String> {
        let bdir = self.root.join("books").join(slug);
        if let Ok(rd) = fs::read_dir(&bdir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && is_enc_note_file(&p) {
                    let blob = fs::read(&p).map_err(|e| e.to_string())?;
                    decrypt_bytes_with_key(key, &blob)?;
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Reads plaintext directly or decrypts `.md.enc` strictly in RAM.
    pub fn read_note_with_keys(
        &self,
        path: &Path,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<String, String> {
        if is_enc_note_file(path) {
            let slug = self
                .book_slug_for_path(path)
                .ok_or("Encrypted note does not belong to a known book")?;
            let key = book_keys.get(&slug).ok_or("Book is locked")?;
            let blob = fs::read(path).map_err(|e| e.to_string())?;
            let plain = decrypt_bytes_with_key(key, &blob)?;
            String::from_utf8(plain.to_vec()).map_err(|_| "Invalid UTF-8 in note".to_string())
        } else {
            fs::read_to_string(path).map_err(|e| e.to_string())
        }
    }

    /// Saves plaintext directly or re-encrypts `.md.enc` immediately using the in-memory book key.
    pub fn save_note_with_keys(
        &mut self,
        path: &Path,
        content: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if is_enc_note_file(path) {
            let slug = self
                .book_slug_for_path(path)
                .ok_or("Encrypted note book not found")?;
            let key = book_keys.get(&slug).ok_or("Book is locked")?;
            let blob = encrypt_bytes_with_key(key, content.as_bytes())?;
            crate::core::atomic::write_atomic(path, &blob)?;
        } else {
            crate::core::atomic::write_atomic(path, content.as_bytes())?;
        }
        if let Some(n) = self.notes.iter_mut().find(|n| n.path == path) {
            n.title = title_from_content_or_stem(content, &n.stem);
            n.word_count = count_words(content);
            n.links = extract_wikilinks(content);
            n.done = is_note_done(content);
        }
        Ok(())
    }

    pub fn encrypt_book(
        &mut self,
        slug: &str,
        passphrase: &str,
    ) -> Result<Zeroizing<[u8; 32]>, String> {
        if passphrase.len() < 4 {
            return Err("Passphrase must be at least 4 characters".to_string());
        }
        let bdir = self.root.join("books").join(slug);
        if !bdir.is_dir() {
            return Err("Book folder not found".to_string());
        }
        let salt = generate_salt();
        let key = derive_key(passphrase, &salt)?;

        // Encrypt chapters (.md -> .md.enc) without deleting originals yet.
        let mut plain_notes = Vec::new();
        if let Ok(rd) = fs::read_dir(&bdir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && is_plain_md_file(&p) {
                    plain_notes.push(p);
                }
            }
        }
        let mut written_enc = Vec::new();
        for p in &plain_notes {
            let data = fs::read(p).map_err(|e| e.to_string())?;
            let enc = encrypt_bytes_with_key(&key, &data)?;
            let enc_path = p.with_extension("md.enc");
            crate::core::atomic::write_atomic(&enc_path, &enc)?;
            written_enc.push(enc_path);
        }

        // Encrypt book-local attachments if any without deleting originals yet.
        let mut plain_att = Vec::new();
        let att_dir = bdir.join("attachments");
        if att_dir.is_dir() {
            if let Ok(rd) = fs::read_dir(&att_dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if p.is_file() && !name.ends_with(".enc") {
                        plain_att.push(p);
                    }
                }
            }
            for p in &plain_att {
                let data = fs::read(p).map_err(|e| e.to_string())?;
                let enc = encrypt_bytes_with_key(&key, &data)?;
                let enc_name = format!("{}.enc", p.file_name().unwrap().to_string_lossy());
                let enc_path = att_dir.join(enc_name);
                crate::core::atomic::write_atomic(&enc_path, &enc)?;
                written_enc.push(enc_path);
            }
        }

        // Commit the encryption salt atomically BEFORE removing any plaintext files.
        let mut meta = self.read_book_meta(slug);
        meta.encrypted = true;
        meta.enc_salt_b64 = Some(b64_encode(&salt));
        if let Err(e) = self.write_book_meta(slug, &meta) {
            for ep in written_enc {
                let _ = fs::remove_file(ep);
            }
            return Err(e);
        }

        for p in plain_notes {
            fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        for p in plain_att {
            fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        Ok(key)
    }

    pub fn remove_book_encryption(&mut self, slug: &str, key: &[u8; 32]) -> Result<(), String> {
        let bdir = self.root.join("books").join(slug);
        if !bdir.is_dir() {
            return Err("Book folder not found".to_string());
        }
        // Verify and decrypt every chapter into memory before replacing files on disk.
        let mut decrypted_notes: Vec<(PathBuf, Zeroizing<Vec<u8>>)> = Vec::new();
        if let Ok(rd) = fs::read_dir(&bdir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && is_enc_note_file(&p) {
                    let blob = fs::read(&p).map_err(|e| e.to_string())?;
                    let plain = decrypt_bytes_with_key(key, &blob)?;
                    decrypted_notes.push((p, plain));
                }
            }
        }
        let att_dir = bdir.join("attachments");
        let mut decrypted_att: Vec<(PathBuf, Zeroizing<Vec<u8>>)> = Vec::new();
        if att_dir.is_dir() {
            if let Ok(rd) = fs::read_dir(&att_dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if p.is_file() && name.ends_with(".enc") {
                        let blob = fs::read(&p).map_err(|e| e.to_string())?;
                        let plain = decrypt_bytes_with_key(key, &blob)?;
                        decrypted_att.push((p, plain));
                    }
                }
            }
        }

        let mut enc_to_remove = Vec::new();
        let mut written_plain = Vec::new();
        for (enc_p, plain) in decrypted_notes {
            let stem = note_stem_from_path(&enc_p);
            let dst = bdir.join(format!("{stem}.md"));
            crate::core::atomic::write_atomic(&dst, &plain)?;
            written_plain.push(dst);
            enc_to_remove.push(enc_p);
        }
        for (enc_p, plain) in decrypted_att {
            let name = enc_p.file_name().unwrap().to_string_lossy();
            let orig = name.strip_suffix(".enc").unwrap_or(&name);
            let dst = att_dir.join(orig);
            crate::core::atomic::write_atomic(&dst, &plain)?;
            written_plain.push(dst);
            enc_to_remove.push(enc_p);
        }

        // Update metadata atomically before deleting encrypted copies.
        let mut meta = self.read_book_meta(slug);
        meta.encrypted = false;
        meta.enc_salt_b64 = None;
        if let Err(e) = self.write_book_meta(slug, &meta) {
            for wp in written_plain {
                let _ = fs::remove_file(wp);
            }
            return Err(e);
        }
        for enc_p in enc_to_remove {
            fs::remove_file(&enc_p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Re-encrypts every encrypted book from old_pass to new_pass atomically in memory first.
    pub fn rekey_all_encrypted_books(&mut self, old_pass: &str, new_pass: &str) -> Result<(), String> {
        let enc_slugs: Vec<String> = self
            .books
            .iter()
            .filter(|b| b.meta.encrypted)
            .map(|b| b.slug.clone())
            .collect();
        if enc_slugs.is_empty() {
            return Ok(());
        }

        // Phase 1: verify and decrypt every book into RAM so a wrong password touches zero files.
        struct PendingBook {
            slug: String,
            new_salt: [u8; 16],
            new_key: Zeroizing<[u8; 32]>,
            files: Vec<(PathBuf, Zeroizing<Vec<u8>>)>,
        }
        let mut pending = Vec::new();
        for slug in enc_slugs {
            let old_key = self.derive_book_key(&slug, old_pass)?;
            let bdir = self.root.join("books").join(&slug);
            let mut files = Vec::new();
            if let Ok(rd) = fs::read_dir(&bdir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file() && is_enc_note_file(&p) {
                        let blob = fs::read(&p).map_err(|e| e.to_string())?;
                        let plain = decrypt_bytes_with_key(&old_key, &blob)?;
                        files.push((p, plain));
                    }
                }
            }
            let att_dir = bdir.join("attachments");
            if att_dir.is_dir() {
                if let Ok(rd) = fs::read_dir(&att_dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        if p.is_file() && name.ends_with(".enc") {
                            let blob = fs::read(&p).map_err(|e| e.to_string())?;
                            let plain = decrypt_bytes_with_key(&old_key, &blob)?;
                            files.push((p, plain));
                        }
                    }
                }
            }
            let new_salt = generate_salt();
            let new_key = derive_key(new_pass, &new_salt)?;
            pending.push(PendingBook {
                slug,
                new_salt,
                new_key,
                files,
            });
        }

        // Phase 2: stage new encrypted blobs and keep .rekey.bak backups until meta.json commits.
        for item in pending {
            let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
            let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();

            let stage_res = (|| -> Result<(), String> {
                for (path, plain) in &item.files {
                    let blob = encrypt_bytes_with_key(&item.new_key, plain)?;
                    let tmp = crate::core::atomic::temp_sibling_path(path, "rekey");
                    crate::core::atomic::write_atomic(&tmp, &blob)?;
                    staged.push((tmp, path.clone()));
                }
                for (_, path) in &staged {
                    let bak = crate::core::atomic::temp_sibling_path(path, "rekeybak");
                    fs::copy(path, &bak).map_err(|e| e.to_string())?;
                    backups.push((bak, path.clone()));
                }
                Ok(())
            })();
            if let Err(e) = stage_res {
                for (tmp, _) in staged {
                    let _ = fs::remove_file(tmp);
                }
                for (bak, _) in backups {
                    let _ = fs::remove_file(bak);
                }
                return Err(e);
            }

            let mut renamed: Vec<PathBuf> = Vec::new();
            let commit_res = (|| -> Result<(), String> {
                for (tmp, path) in &staged {
                    fs::rename(tmp, path).map_err(|e| e.to_string())?;
                    renamed.push(path.clone());
                }
                let mut meta = self.read_book_meta(&item.slug);
                meta.enc_salt_b64 = Some(b64_encode(&item.new_salt));
                self.write_book_meta(&item.slug, &meta)
            })();
            if let Err(e) = commit_res {
                for (tmp, _) in &staged {
                    let _ = fs::remove_file(tmp);
                }
                for (bak, orig) in &backups {
                    if renamed.contains(orig) {
                        let _ = fs::rename(bak, orig);
                    } else {
                        let _ = fs::remove_file(bak);
                    }
                }
                return Err(e);
            }
            for (bak, _) in backups {
                let _ = fs::remove_file(bak);
            }
        }
        Ok(())
    }

    pub fn create_book(&mut self, title: &str, templates_enabled: bool) -> Result<PathBuf, String> {
        let clean = title.trim();
        let name = if clean.is_empty() { "Untitled Book" } else { clean };
        let base_slug = slugify(name);
        let mut slug = base_slug.clone();
        let mut i = 2usize;
        while self.root.join("books").join(&slug).exists() {
            slug = format!("{base_slug}-{i}");
            i += 1;
        }
        let dir = self.root.join("books").join(&slug);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let meta = BookMeta {
            title: name.to_string(),
            subtitle: "Draft".to_string(),
            cover: None,
            created: today_iso(),
            ..Default::default()
        };
        self.write_book_meta(&slug, &meta)?;
        let body = load_template(&self.root, NoteKind::BookChapter, templates_enabled);
        let first_ch = dir.join("01-chapter-1.md");
        fs::write(&first_ch, body.trim_start_matches('\n')).map_err(|e| e.to_string())?;
        self.reload();
        Ok(first_ch)
    }

    pub fn create_chapter_with_keys(
        &mut self,
        book_slug: &str,
        title: &str,
        templates_enabled: bool,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<PathBuf, String> {
        let dir = self.root.join("books").join(book_slug);
        if !dir.is_dir() {
            return Err("Book folder not found".to_string());
        }
        let meta = self.read_book_meta(book_slug);
        let next_num = self
            .notes
            .iter()
            .filter(|n| n.book_slug == book_slug)
            .count()
            + 1;
        let clean = if title.trim().is_empty() {
            format!("Chapter {next_num:02}")
        } else {
            title.trim().to_string()
        };
        let base = format!("{next_num:02}-{}", slugify(&clean));
        let body = load_template(&self.root, NoteKind::BookChapter, templates_enabled);
        let content = body.trim_start_matches('\n');
        let target = if meta.encrypted {
            let key = book_keys
                .get(book_slug)
                .ok_or("Unlock this book first to add a chapter")?;
            let p = safe_unique_filename(&dir, &base, "md.enc");
            let blob = encrypt_bytes_with_key(key, content.as_bytes())?;
            fs::write(&p, blob).map_err(|e| e.to_string())?;
            p
        } else {
            let p = safe_unique_filename(&dir, &base, "md");
            fs::write(&p, content).map_err(|e| e.to_string())?;
            p
        };
        self.reload_with_keys(book_keys);
        Ok(target)
    }

    pub fn create_today_journal(&mut self, templates_enabled: bool) -> Result<PathBuf, String> {
        let dir = self.root.join("journal");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let today = today_iso();
        let target = dir.join(format!("{today}.md"));
        if !target.exists() {
            let body = load_template(&self.root, NoteKind::Journal, templates_enabled);
            fs::write(&target, body).map_err(|e| e.to_string())?;
            self.reload();
        }
        Ok(target)
    }

    pub fn create_typed_note(
        &mut self,
        kind: NoteKind,
        title: &str,
        templates_enabled: bool,
    ) -> Result<PathBuf, String> {
        let (folder, default_name) = match kind {
            NoteKind::Story => ("stories", "Untitled Story"),
            NoteKind::Script => ("scripts", "Untitled Script"),
            NoteKind::Document | NoteKind::General => ("documents", "Untitled Document"),
            NoteKind::Journal => ("journal", "Daily Note"),
            NoteKind::BookChapter => ("stories", "Untitled Chapter"),
        };
        let dir = self.root.join(folder);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let clean = if title.trim().is_empty() {
            default_name.to_string()
        } else {
            title.trim().to_string()
        };
        let target = safe_unique_filename(&dir, &slugify(&clean), "md");
        let body = load_template(&self.root, kind, templates_enabled);
        fs::write(&target, body).map_err(|e| e.to_string())?;
        self.reload();
        Ok(target)
    }

    pub fn rename_book(&mut self, slug: &str, new_title: &str) -> Result<(), String> {
        let clean = new_title.trim();
        if clean.is_empty() {
            return Err("Title cannot be empty".to_string());
        }
        let mut meta = self.read_book_meta(slug);
        meta.title = clean.to_string();
        self.write_book_meta(slug, &meta)?;
        Ok(())
    }

    pub fn rename_note(
        &mut self,
        path: &Path,
        new_title: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<PathBuf, String> {
        let clean = new_title.trim();
        if clean.is_empty() {
            return Err("Title cannot be empty".to_string());
        }
        let parent = path.parent().ok_or("Invalid note path")?;
        let enc = is_enc_note_file(path);
        let old_stem = note_stem_from_path(path);
        let prefix = if old_stem.len() > 3
            && old_stem.as_bytes()[0].is_ascii_digit()
            && old_stem.as_bytes()[1].is_ascii_digit()
            && old_stem.as_bytes()[2] == b'-'
        {
            &old_stem[..3]
        } else {
            ""
        };
        let base = format!("{prefix}{}", slugify(clean));
        let ext = if enc { "md.enc" } else { "md" };
        let dst = safe_unique_filename(parent, &base, ext);
        // Keep any existing leading `# Heading` aligned with the new title instead of reverting on reload.
        if let Ok(content) = self.read_note_with_keys(path, book_keys) {
            if let Some(updated) = replace_leading_h1(&content, clean) {
                let _ = self.save_note_with_keys(path, &updated, book_keys);
            }
        }
        fs::rename(path, &dst).map_err(|e| e.to_string())?;
        // Keep any book doc_refs pointing at this document aligned across renames.
        if let (Ok(old_rel), Ok(new_rel)) = (path.strip_prefix(&self.root), dst.strip_prefix(&self.root)) {
            let old_s = old_rel.to_string_lossy().replace('\\', "/");
            let new_s = new_rel.to_string_lossy().replace('\\', "/");
            let slugs: Vec<String> = self.books.iter().map(|b| b.slug.clone()).collect();
            for slug in slugs {
                let mut meta = self.read_book_meta(&slug);
                let mut changed = false;
                for r in &mut meta.doc_refs {
                    if *r == old_s {
                        *r = new_s.clone();
                        changed = true;
                    }
                }
                if changed {
                    let _ = self.write_book_meta(&slug, &meta);
                }
            }
            let mut done_set = self.read_done_set();
            let mut done_changed = false;
            for r in &mut done_set {
                if *r == old_s {
                    *r = new_s.clone();
                    done_changed = true;
                }
            }
            if done_changed {
                done_set.sort();
                let _ = self.write_done_set(&done_set);
            }
        }
        self.reload_with_keys(book_keys);
        Ok(dst)
    }

    pub fn toggle_note_done(
        &mut self,
        path: &Path,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<bool, String> {
        let key = self
            .relative_note_path(path)
            .unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"));
        let mut done_set = self.read_done_set();
        let text = self.read_note_with_keys(path, book_keys)?;
        let legacy_done = is_note_done(&text);
        let currently_done = legacy_done || done_set.iter().any(|x| x == &key);
        let done_now = !currently_done;
        if done_now {
            if !done_set.iter().any(|x| x == &key) {
                done_set.push(key);
                done_set.sort();
            }
        } else {
            done_set.retain(|x| x != &key);
            if legacy_done {
                let cleaned = toggle_done_marker(&text);
                self.save_note_with_keys(path, &cleaned, book_keys)?;
            }
        }
        self.write_done_set(&done_set)?;
        self.reload_with_keys(book_keys);
        Ok(done_now)
    }

    pub fn add_manual_link(
        &mut self,
        from_path: &Path,
        target_stem: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<(), String> {
        let mut text = self.read_note_with_keys(from_path, book_keys)?;
        let token = format!("[[{}]]", target_stem.trim());
        if text.to_ascii_lowercase().contains(&token.to_ascii_lowercase()) {
            return Ok(());
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("\nRelated: {token}\n"));
        self.save_note_with_keys(from_path, &text, book_keys)?;
        self.reload_with_keys(book_keys);
        Ok(())
    }

    pub fn toggle_book_sync(&mut self, slug: &str) -> Result<bool, String> {
        let mut meta = self.read_book_meta(slug);
        meta.sync_enabled = !meta.sync_enabled;
        let on = meta.sync_enabled;
        self.write_book_meta(slug, &meta)?;
        Ok(on)
    }

    pub fn relative_note_path(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(&self.root).ok()?;
        Some(rel.to_string_lossy().replace('\\', "/"))
    }

    pub fn add_doc_ref_to_book(&mut self, slug: &str, doc_path: &Path) -> Result<bool, String> {
        let bdir = self.root.join("books").join(slug);
        if !bdir.is_dir() {
            return Err("Book folder not found".to_string());
        }
        let rel = self
            .relative_note_path(doc_path)
            .ok_or("Document is outside the active vault")?;
        if doc_path.starts_with(&bdir) {
            return Ok(false);
        }
        let mut meta = self.read_book_meta(slug);
        if meta.doc_refs.iter().any(|r| r == &rel) {
            return Ok(false);
        }
        meta.doc_refs.push(rel);
        self.write_book_meta(slug, &meta)?;
        Ok(true)
    }

    pub fn remove_doc_ref_from_book(&mut self, slug: &str, doc_path: &Path) -> Result<bool, String> {
        let Some(rel) = self.relative_note_path(doc_path) else {
            return Ok(false);
        };
        let mut meta = self.read_book_meta(slug);
        let before = meta.doc_refs.len();
        meta.doc_refs.retain(|r| r != &rel);
        if meta.doc_refs.len() == before {
            return Ok(false);
        }
        self.write_book_meta(slug, &meta)?;
        Ok(true)
    }

    /// Creates a new book referencing existing documents sequentially without duplicating files.
    pub fn create_book_from_docs(&mut self, title: &str, doc_paths: &[PathBuf]) -> Result<(String, Option<PathBuf>), String> {
        let clean = title.trim();
        let name = if clean.is_empty() { "Untitled Collection" } else { clean };
        let base_slug = slugify(name);
        let mut slug = base_slug.clone();
        let mut i = 2usize;
        while self.root.join("books").join(&slug).exists() {
            slug = format!("{base_slug}-{i}");
            i += 1;
        }
        let dir = self.root.join("books").join(&slug);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut refs = Vec::new();
        let mut first_doc = None;
        for p in doc_paths {
            if let Some(rel) = self.relative_note_path(p) {
                if p.is_file() && !refs.iter().any(|r: &String| r == &rel) {
                    if first_doc.is_none() {
                        first_doc = Some(p.clone());
                    }
                    refs.push(rel);
                }
            }
        }
        let meta = BookMeta {
            title: name.to_string(),
            subtitle: format!("{} bundled docs", refs.len()),
            cover: None,
            created: today_iso(),
            doc_refs: refs,
            ..Default::default()
        };
        self.write_book_meta(&slug, &meta)?;
        Ok((slug, first_doc))
    }

    /// Returns a book's own chapters followed by resolved bundled document references in order.
    pub fn book_items(&self, slug: &str) -> Vec<NoteEntry> {
        let mut out: Vec<NoteEntry> = self
            .notes
            .iter()
            .filter(|n| n.book_slug == slug)
            .cloned()
            .collect();
        if let Some(bk) = self.books.iter().find(|b| b.slug == slug) {
            for rel in &bk.meta.doc_refs {
                let target = self.root.join(Path::new(rel));
                if let Some(note) = self.notes.iter().find(|n| n.path == target) {
                    if !out.iter().any(|x| x.path == note.path) {
                        out.push(note.clone());
                    }
                }
            }
        }
        out
    }

    pub fn standalone_docs(&self) -> Vec<NoteEntry> {
        self.notes
            .iter()
            .filter(|n| n.kind != NoteKind::BookChapter && !n.external)
            .cloned()
            .collect()
    }

    pub fn script_notes(&self) -> Vec<NoteEntry> {
        self.notes
            .iter()
            .filter(|n| n.kind == NoteKind::Script)
            .cloned()
            .collect()
    }

    pub fn all_vault_tags(&self, book_keys: &HashMap<String, Zeroizing<[u8; 32]>>) -> Vec<String> {
        let mut all = Vec::new();
        for n in &self.notes {
            if n.encrypted && !book_keys.contains_key(&n.book_slug) {
                continue;
            }
            if let Ok(text) = self.read_note_with_keys(&n.path, book_keys) {
                for tg in crate::core::markdown::collect_tags_from_text(&text) {
                    if !all.iter().any(|e: &String| e.eq_ignore_ascii_case(&tg)) {
                        all.push(tg);
                    }
                }
            }
        }
        all.sort_by_key(|a| a.to_ascii_lowercase());
        all
    }

    pub fn list_attachments_for_note(&self, note_path: Option<&Path>) -> Vec<String> {
        let mut out = Vec::new();
        let mut push_dir = |dir: &Path, strip_enc: bool| {
            let Ok(rd) = fs::read_dir(dir) else {
                return;
            };
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let raw_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let name = if strip_enc {
                    raw_name.strip_suffix(".enc").unwrap_or(raw_name)
                } else {
                    raw_name
                };
                if !name.is_empty() && !out.iter().any(|x: &String| x == name) {
                    out.push(name.to_string());
                }
            }
        };
        if let Some(np) = note_path {
            if let Some(slug) = self.book_slug_for_path(np) {
                if self.is_book_encrypted(&slug) {
                    push_dir(&self.root.join("books").join(slug).join("attachments"), true);
                }
            }
        }
        push_dir(&self.root.join("assets").join("attachments"), false);
        out.sort();
        out
    }

    pub fn chapter_neighbors(&self, path: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
        self.chapter_neighbors_in_book(path, None)
    }

    pub fn chapter_neighbors_in_book(
        &self,
        path: &Path,
        active_book_slug: Option<&str>,
    ) -> (Option<PathBuf>, Option<PathBuf>) {
        let slug = active_book_slug
            .filter(|s| self.books.iter().any(|b| b.slug == *s))
            .map(str::to_string)
            .or_else(|| {
                self.notes
                    .iter()
                    .find(|n| n.path == path)
                    .filter(|n| self.books.iter().any(|b| b.slug == n.book_slug))
                    .map(|n| n.book_slug.clone())
            });
        let Some(slug) = slug else {
            return (None, None);
        };
        let siblings = self.book_items(&slug);
        let Some(idx) = siblings.iter().position(|n| n.path == path) else {
            return (None, None);
        };
        let prev = if idx > 0 { Some(siblings[idx - 1].path.clone()) } else { None };
        let next = if idx + 1 < siblings.len() {
            Some(siblings[idx + 1].path.clone())
        } else {
            None
        };
        (prev, next)
    }

    // ---- Recoverable Trash (vault/.trash/) ----

    fn trash_root(&self) -> PathBuf {
        self.root.join(".trash")
    }

    pub fn trash_note(&mut self, path: &Path) -> Result<(), String> {
        let rel = path
            .strip_prefix(&self.root)
            .map_err(|_| "Note is outside the active vault".to_string())?;
        let id = format!("note-{}-{}", slugify(&note_stem_from_path(path)), rand_id());
        let item_dir = self.trash_root().join(&id);
        fs::create_dir_all(&item_dir).map_err(|e| e.to_string())?;
        let payload = item_dir.join("payload");
        move_path_safe(path, &payload)?;
        let display_name = self
            .notes
            .iter()
            .find(|n| n.path == path)
            .map(|n| n.title.clone())
            .unwrap_or_else(|| note_stem_from_path(path));
        let manifest = TrashItem {
            id,
            original_rel: rel.to_string_lossy().replace('\\', "/"),
            display_name,
            is_book: false,
            deleted_at: now_stamp(),
        };
        let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        fs::write(item_dir.join("manifest.json"), json).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn trash_book(&mut self, slug: &str) -> Result<(), String> {
        let bdir = self.root.join("books").join(slug);
        if !bdir.is_dir() {
            return Err("Book folder not found".to_string());
        }
        let meta = self.read_book_meta(slug);
        let id = format!("book-{}-{}", slugify(slug), rand_id());
        let item_dir = self.trash_root().join(&id);
        fs::create_dir_all(&item_dir).map_err(|e| e.to_string())?;
        move_path_safe(&bdir, &item_dir.join("payload"))?;
        let manifest = TrashItem {
            id,
            original_rel: format!("books/{slug}"),
            display_name: meta.title,
            is_book: true,
            deleted_at: now_stamp(),
        };
        let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        fs::write(item_dir.join("manifest.json"), json).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_trash(&self) -> Vec<TrashItem> {
        let mut items = Vec::new();
        let Ok(rd) = fs::read_dir(self.trash_root()) else {
            return items;
        };
        for e in rd.flatten() {
            let mp = e.path().join("manifest.json");
            if let Ok(raw) = fs::read_to_string(mp) {
                if let Ok(item) = serde_json::from_str::<TrashItem>(&raw) {
                    items.push(item);
                }
            }
        }
        items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
        items
    }

    pub fn restore_trash(&mut self, id: &str) -> Result<(), String> {
        if id.contains("..") || id.contains('/') || id.contains('\\') {
            return Err("Invalid trash item ID".to_string());
        }
        let item_dir = self.trash_root().join(id);
        let raw = fs::read_to_string(item_dir.join("manifest.json")).map_err(|e| e.to_string())?;
        let item: TrashItem = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let dst = self.root.join(Path::new(&item.original_rel));
        if dst.exists() {
            return Err("An item already exists at that original location".to_string());
        }
        move_path_safe(&item_dir.join("payload"), &dst)?;
        let _ = fs::remove_dir_all(&item_dir);
        Ok(())
    }

    pub fn empty_trash(&mut self) -> Result<(), String> {
        let tr = self.trash_root();
        if tr.is_dir() {
            fs::remove_dir_all(&tr).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    // ---- Covers & Attachments ----

    pub fn set_book_cover(&mut self, book_slug: &str, src_path: &Path) -> Result<(), String> {
        let dir = self.root.join("books").join(book_slug);
        if !dir.is_dir() {
            return Err("Book folder not found".to_string());
        }
        let ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let safe_ext = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" => ext,
            _ => "png".to_string(),
        };
        let file_name = format!("cover.{safe_ext}");
        let dst = dir.join(&file_name);
        fs::copy(src_path, &dst).map_err(|e| e.to_string())?;
        let mut meta = self.read_book_meta(book_slug);
        meta.cover = Some(file_name);
        self.write_book_meta(book_slug, &meta)?;
        Ok(())
    }

    pub fn attach_image_for_note(
        &self,
        note_path: Option<&Path>,
        src_path: &Path,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Result<String, String> {
        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(slugify)
            .unwrap_or_else(|| "shot".to_string());
        let ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let safe_ext = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" => ext,
            _ => "png".to_string(),
        };

        // Store encrypted books' attachments encrypted inside the book folder itself.
        if let Some(np) = note_path {
            if let Some(slug) = self.book_slug_for_path(np) {
                if self.is_book_encrypted(&slug) {
                    let key = book_keys
                        .get(&slug)
                        .ok_or("Unlock this book first to attach images")?;
                    let dir = self.root.join("books").join(&slug).join("attachments");
                    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let mut file_name = format!("{stem}.{safe_ext}");
                    let mut target = dir.join(format!("{file_name}.enc"));
                    let mut k = 2usize;
                    while target.exists() {
                        file_name = format!("{stem}-{k}.{safe_ext}");
                        target = dir.join(format!("{file_name}.enc"));
                        k += 1;
                    }
                    let raw = fs::read(src_path).map_err(|e| e.to_string())?;
                    let enc = encrypt_bytes_with_key(key, &raw)?;
                    fs::write(&target, enc).map_err(|e| e.to_string())?;
                    return Ok(file_name);
                }
            }
        }

        let dir = self.root.join("assets").join("attachments");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut file_name = format!("{stem}.{safe_ext}");
        let mut target = dir.join(&file_name);
        let mut k = 2usize;
        while target.exists() {
            file_name = format!("{stem}-{k}.{safe_ext}");
            target = dir.join(&file_name);
            k += 1;
        }
        fs::copy(src_path, &target).map_err(|e| e.to_string())?;
        Ok(file_name)
    }

    pub fn read_attachment_bytes(
        &self,
        note_path: Option<&Path>,
        name: &str,
        book_keys: &HashMap<String, Zeroizing<[u8; 32]>>,
    ) -> Option<Vec<u8>> {
        let clean = name.trim().replace('\\', "/");
        if clean.is_empty() || clean.contains("..") || clean.starts_with('/') {
            return None;
        }
        let base = clean.rsplit('/').next().unwrap_or(&clean);

        if let Some(np) = note_path {
            if let Some(slug) = self.book_slug_for_path(np) {
                let enc_p = self
                    .root
                    .join("books")
                    .join(&slug)
                    .join("attachments")
                    .join(format!("{base}.enc"));
                if enc_p.is_file() {
                    let key = book_keys.get(&slug)?;
                    let blob = fs::read(enc_p).ok()?;
                    let plain = decrypt_bytes_with_key(key, &blob).ok()?;
                    return Some(plain.to_vec());
                }
            }
        }

        let p = self.root.join("assets").join("attachments").join(base);
        fs::read(p).ok()
    }

    pub fn resolve_wikilink(&self, target: &str) -> Option<PathBuf> {
        let needle = target.trim().to_ascii_lowercase();
        self.notes
            .iter()
            .find(|n| n.stem.to_ascii_lowercase() == needle || n.title.to_ascii_lowercase() == needle)
            .map(|n| n.path.clone())
    }

    pub fn backlinks_for(&self, note: &NoteEntry) -> Vec<PathBuf> {
        let stem_low = note.stem.to_ascii_lowercase();
        let title_low = note.title.to_ascii_lowercase();
        self.notes
            .iter()
            .filter(|other| other.path != note.path)
            .filter(|other| {
                other.links.iter().any(|l| {
                    let ll = l.to_ascii_lowercase();
                    ll == stem_low || ll == title_low
                })
            })
            .map(|n| n.path.clone())
            .collect()
    }
}

fn rand_id() -> u32 {
    let mut b = [0u8; 4];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut b);
    u32::from_le_bytes(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wikilinks_and_word_count() {
        let md = "# Title\nSee [[01-beginnings]] and [[Chapter Two|ch2]] plus [[01-beginnings]] and ![[shot-1.png]].\n<!-- noteva:done -->";
        assert_eq!(extract_wikilinks(md), vec!["01-beginnings", "Chapter Two"]);
        assert_eq!(extract_image_tags(md), vec![(1, "shot-1.png".to_string())]);
        assert_eq!(count_words("one two   three <!-- noteva:done -->"), 3);
        assert!(is_note_done(md));
        assert!(!is_note_done(&toggle_done_marker(md)));

        let multi = "line 0\n![[a.png]]\nline 2\nline 3\n![[b.png]]\nline 5";
        assert_eq!(active_image_tag_index(multi, 0.0), Some(0));
        assert_eq!(active_image_tag_index(multi, 1.0), Some(1));
    }

    #[test]
    fn seeds_creates_trashes_and_restores() {
        let dir = std::env::temp_dir().join(format!("noteva_vault_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut v = Vault::open(dir.clone());
        assert!(!v.books.is_empty());
        assert!(v.resolve_wikilink("01-beginnings").is_some());

        let ch = v
            .create_chapter_with_keys("my-life-story", "New Chapter", false, &HashMap::new())
            .expect("chapter");
        assert!(ch.is_file());
        v.save_note_with_keys(&ch, "Back to [[01-beginnings]].", &HashMap::new())
            .expect("save");
        let ch1 = v.resolve_wikilink("01-beginnings").unwrap();
        let ch1_entry = v.notes.iter().find(|n| n.path == ch1).unwrap().clone();
        assert!(v.backlinks_for(&ch1_entry).contains(&ch));

        v.trash_note(&ch).expect("trash");
        v.reload();
        assert!(!ch.exists());
        let trash = v.list_trash();
        assert_eq!(trash.len(), 1);
        v.restore_trash(&trash[0].id).expect("restore");
        v.reload();
        assert!(ch.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn per_book_encryption_rekey_and_removal() {
        let dir = std::env::temp_dir().join(format!("noteva_enc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut v = Vault::open(dir.clone());
        let ch_path = v.resolve_wikilink("01-beginnings").unwrap();
        v.save_note_with_keys(&ch_path, "Top secret chapter line.", &HashMap::new())
            .unwrap();

        let key1 = v.encrypt_book("my-life-story", "pass-one").expect("encrypt");
        assert!(!ch_path.exists());
        let enc_path = ch_path.with_extension("md.enc");
        assert!(enc_path.exists());
        let raw_on_disk = fs::read(&enc_path).unwrap();
        assert!(!String::from_utf8_lossy(&raw_on_disk).contains("Top secret"));

        let mut keys = HashMap::new();
        keys.insert("my-life-story".to_string(), key1);
        v.reload_with_keys(&keys);
        assert_eq!(
            v.read_note_with_keys(&enc_path, &keys).unwrap(),
            "Top secret chapter line."
        );
        v.save_note_with_keys(&enc_path, "Updated secret text.", &keys)
            .unwrap();

        // Rekey with wrong old password must fail without damaging ciphertext.
        assert!(v.rekey_all_encrypted_books("wrong-old", "pass-two").is_err());
        v.rekey_all_encrypted_books("pass-one", "pass-two").expect("rekey");

        let key2 = v.derive_book_key("my-life-story", "pass-two").expect("derive");
        let mut keys2 = HashMap::new();
        keys2.insert("my-life-story".to_string(), key2.clone());
        v.reload_with_keys(&keys2);
        assert_eq!(
            v.read_note_with_keys(&enc_path, &keys2).unwrap(),
            "Updated secret text."
        );

        v.remove_book_encryption("my-life-story", &key2).expect("remove enc");
        v.reload();
        assert!(ch_path.exists());
        assert_eq!(fs::read_to_string(&ch_path).unwrap(), "Updated secret text.");
        let leftovers: Vec<_> = fs::read_dir(dir.join("books").join("my-life-story"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {:?}", leftovers);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_note_updates_leading_h1_only_when_present() {
        let dir = std::env::temp_dir().join(format!("noteva_rename_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut v = Vault::open(dir.clone());
        let p = v.resolve_wikilink("01-beginnings").unwrap();
        v.save_note_with_keys(&p, "# Old Heading\n\nBody text.", &HashMap::new())
            .unwrap();
        let renamed = v.rename_note(&p, "New Heading", &HashMap::new()).unwrap();
        assert_eq!(
            fs::read_to_string(&renamed).unwrap(),
            "# New Heading\n\nBody text."
        );
        let entry = v.notes.iter().find(|n| n.path == renamed).unwrap();
        assert_eq!(entry.title, "New Heading");

        v.save_note_with_keys(&renamed, "No heading body.", &HashMap::new())
            .unwrap();
        let renamed2 = v
            .rename_note(&renamed, "Plain Title", &HashMap::new())
            .unwrap();
        assert_eq!(fs::read_to_string(&renamed2).unwrap(), "No heading body.");
        let entry2 = v.notes.iter().find(|n| n.path == renamed2).unwrap();
        assert_eq!(entry2.title, "Plain Title");
        let _ = fs::remove_dir_all(&dir);
    }
}
