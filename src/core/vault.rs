use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    BookChapter,
    Journal,
    Story,
    General,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BookMeta {
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    pub created: String,
}

impl Default for BookMeta {
    fn default() -> Self {
        Self {
            title: "Untitled Book".to_string(),
            subtitle: String::new(),
            cover: None,
            created: today_iso(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BookInfo {
    pub slug: String,
    pub meta: BookMeta,
    pub chapter_count: usize,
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
}

#[derive(Debug, Clone, Default)]
pub struct Vault {
    pub root: PathBuf,
    pub books: Vec<BookInfo>,
    pub notes: Vec<NoteEntry>,
}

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
    text.split_whitespace().count()
}

pub fn extract_wikilinks(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        // Skip image embeds formatted as ![[file.png]] when collecting note links.
        if start > 0 && rest.as_bytes()[start - 1] == b'!' {
            rest = &rest[start + 2..];
            continue;
        }
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            break;
        };
        let raw = after[..end].trim();
        let target = raw.split('|').next().unwrap_or(raw).trim();
        if !target.is_empty() && !links.iter().any(|l: &String| l.eq_ignore_ascii_case(target)) {
            links.push(target.to_string());
        }
        rest = &after[end + 2..];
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
    let view_line = (scroll_ratio.clamp(0.0, 1.0) * total_lines.saturating_sub(1) as f32).round() as usize;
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

fn title_from_content_or_stem(content: &str, stem: &str) -> String {
    for line in content.lines() {
        let tr = line.trim();
        if let Some(h) = tr.strip_prefix("# ") {
            let clean = h.trim();
            if !clean.is_empty() {
                return clean.to_string();
            }
        }
        if !tr.is_empty() {
            break;
        }
    }
    stem.replace(['-', '_'], " ")
}

fn parse_date_from_stem_or_meta(stem: &str, path: &Path) -> String {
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
    let _ = path;
    today_iso()
}

impl Vault {
    pub fn open(root: PathBuf) -> Self {
        let _ = fs::create_dir_all(&root);
        let mut vault = Self {
            root,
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
        };
        if let Ok(json) = serde_json::to_string_pretty(&meta) {
            let _ = fs::write(book_dir.join("meta.json"), json);
        }

        let ch1 = format!(
            "# Chapter 01 - Beginnings\n\n\
            Every book starts with a quiet first page.\n\n\
            Use **bold**, *italic*, or ==highlight== to mark lines that matter, and connect related notes with [[{today}]] or [[The Night Platform]].\n\n\
            > Stored as plain Markdown so any editor or Obsidian vault can read it directly.\n"
        );
        let ch2 = "# Chapter 02 - Building Things\n\n\
            Notes on late-night projects, ideas, and tools built along the way.\n\n\
            Link back to [[01-beginnings]] anytime.\n";
        let daily = format!(
            "# {today}\n\n\
            First entry inside Noteva. Continue drafting [[01-beginnings]] when ready.\n"
        );
        let story = "# The Night Platform\n\n\
            Rain lingered on the glass long after the last train pulled away. Only the station clock moved across the quiet platform.\n\n\
            Related draft: [[01-beginnings]].\n";

        let _ = fs::write(book_dir.join("01-beginnings.md"), ch1);
        let _ = fs::write(book_dir.join("02-building-things.md"), ch2);
        let _ = fs::write(journal_dir.join(format!("{today}.md")), daily);
        let _ = fs::write(story_dir.join("the-night-platform.md"), story);
    }

    pub fn reload(&mut self) {
        self.books.clear();
        self.notes.clear();
        let books_root = self.root.join("books");
        let mut book_titles: HashMap<String, String> = HashMap::new();

        if let Ok(rd) = fs::read_dir(&books_root) {
            let mut dirs_sorted: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs_sorted.sort();
            for bdir in dirs_sorted {
                let slug = bdir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("book")
                    .to_string();
                let meta_path = bdir.join("meta.json");
                let meta: BookMeta = fs::read_to_string(&meta_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
                    .unwrap_or_else(|| BookMeta {
                        title: slug.replace('-', " "),
                        ..Default::default()
                    });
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
                        if p.is_file()
                            && p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false)
                        {
                            ch_files.push(p);
                        }
                    }
                }
                ch_files.sort();
                let ch_count = ch_files.len();
                for p in ch_files {
                    self.push_note(&p, NoteKind::BookChapter, &slug, &meta.title);
                }
                self.books.push(BookInfo {
                    slug,
                    meta,
                    chapter_count: ch_count,
                    cover_path,
                });
            }
        }

        // Journal entries
        self.scan_md_dir(&self.root.join("journal"), NoteKind::Journal, "journal", "Daily Journal");
        // Stories
        self.scan_md_dir(&self.root.join("stories"), NoteKind::Story, "stories", "Stories");
        // Root-level markdown files (supports pointing directly at an existing Obsidian vault!)
        if let Ok(rd) = fs::read_dir(&self.root) {
            let mut root_files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false)
                })
                .collect();
            root_files.sort();
            for p in root_files {
                self.push_note(&p, NoteKind::General, "vault", "Notes");
            }
        }
        // Scan extra top-level subfolders (skip books/journal/stories/hidden folders)
        if let Ok(rd) = fs::read_dir(&self.root) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name.starts_with('.')
                    || matches!(name.to_ascii_lowercase().as_str(), "books" | "journal" | "stories" | "assets")
                {
                    continue;
                }
                if !book_titles.contains_key(name) {
                    self.scan_md_dir(&p, NoteKind::General, name, name);
                }
            }
        }
    }

    fn scan_md_dir(&mut self, dir: &Path, kind: NoteKind, slug: &str, title: &str) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                self.scan_md_dir(&p, kind, slug, title);
            } else if p.is_file()
                && p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false)
            {
                self.push_note(&p, kind, slug, title);
            }
        }
    }

    fn push_note(&mut self, path: &Path, kind: NoteKind, book_slug: &str, book_title: &str) {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("note")
            .to_string();
        let content = fs::read_to_string(path).unwrap_or_default();
        let title = title_from_content_or_stem(&content, &stem);
        let date = parse_date_from_stem_or_meta(&stem, path);
        let word_count = count_words(&content);
        let links = extract_wikilinks(&content);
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
        });
    }

    pub fn read_note(&self, path: &Path) -> String {
        fs::read_to_string(path).unwrap_or_default()
    }

    pub fn save_note(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, content).map_err(|e| e.to_string())?;
        if let Some(n) = self.notes.iter_mut().find(|n| n.path == path) {
            n.title = title_from_content_or_stem(content, &n.stem);
            n.word_count = count_words(content);
            n.links = extract_wikilinks(content);
        }
        Ok(())
    }

    pub fn create_book(&mut self, title: &str) -> Result<PathBuf, String> {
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
        };
        let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(dir.join("meta.json"), json).map_err(|e| e.to_string())?;
        let first_ch = dir.join("01-chapter-1.md");
        fs::write(&first_ch, format!("# Chapter 1\n\nStarted {}.\n", today_iso()))
            .map_err(|e| e.to_string())?;
        self.reload();
        Ok(first_ch)
    }

    pub fn create_chapter(&mut self, book_slug: &str, title: &str) -> Result<PathBuf, String> {
        let dir = self.root.join("books").join(book_slug);
        if !dir.is_dir() {
            return Err("Book folder not found".to_string());
        }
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
        let mut target = dir.join(format!("{base}.md"));
        let mut k = 2usize;
        while target.exists() {
            target = dir.join(format!("{base}-{k}.md"));
            k += 1;
        }
        fs::write(&target, format!("# {clean}\n\n")).map_err(|e| e.to_string())?;
        self.reload();
        Ok(target)
    }

    pub fn create_today_journal(&mut self) -> Result<PathBuf, String> {
        let dir = self.root.join("journal");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let today = today_iso();
        let target = dir.join(format!("{today}.md"));
        if !target.exists() {
            fs::write(&target, format!("# {today}\n\n")).map_err(|e| e.to_string())?;
            self.reload();
        }
        Ok(target)
    }

    pub fn create_story(&mut self, title: &str) -> Result<PathBuf, String> {
        let dir = self.root.join("stories");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let clean = if title.trim().is_empty() {
            "Untitled Story".to_string()
        } else {
            title.trim().to_string()
        };
        let base = slugify(&clean);
        let mut target = dir.join(format!("{base}.md"));
        let mut k = 2usize;
        while target.exists() {
            target = dir.join(format!("{base}-{k}.md"));
            k += 1;
        }
        fs::write(&target, format!("# {clean}\n\n")).map_err(|e| e.to_string())?;
        self.reload();
        Ok(target)
    }

    pub fn delete_note(&mut self, path: &Path) -> Result<(), String> {
        if path.is_file() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        self.reload();
        Ok(())
    }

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
        let file_name = format!("cover.{ext}");
        let dst = dir.join(&file_name);
        fs::copy(src_path, &dst).map_err(|e| e.to_string())?;
        let meta_path = dir.join("meta.json");
        let mut meta: BookMeta = fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| BookMeta {
                title: book_slug.replace('-', " "),
                ..Default::default()
            });
        meta.cover = Some(file_name);
        let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(&meta_path, json).map_err(|e| e.to_string())?;
        self.reload();
        Ok(())
    }

    pub fn attach_image(&self, src_path: &Path) -> Result<String, String> {
        let dir = self.root.join("assets").join("attachments");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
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

    pub fn attachment_path(&self, name: &str) -> Option<PathBuf> {
        let clean = name.trim().replace('\\', "/");
        if clean.is_empty() || clean.contains("..") || clean.starts_with('/') {
            return None;
        }
        let base = clean.rsplit('/').next().unwrap_or(&clean);
        let p = self.root.join("assets").join("attachments").join(base);
        if p.is_file() { Some(p) } else { None }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wikilinks_and_word_count() {
        let md = "# Title\nSee [[01-beginnings]] and [[Chapter Two|ch2]] plus [[01-beginnings]] and ![[shot-1.png]].";
        assert_eq!(extract_wikilinks(md), vec!["01-beginnings", "Chapter Two"]);
        assert_eq!(extract_image_tags(md), vec![(1, "shot-1.png".to_string())]);
        assert_eq!(count_words("one two   three"), 3);

        let multi = "line 0\n![[a.png]]\nline 2\nline 3\n![[b.png]]\nline 5";
        assert_eq!(active_image_tag_index(multi, 0.0), Some(0));
        assert_eq!(active_image_tag_index(multi, 1.0), Some(1));
    }

    #[test]
    fn seeds_creates_and_resolves_links() {
        let dir = std::env::temp_dir().join(format!("noteva_vault_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut v = Vault::open(dir.clone());
        assert!(!v.books.is_empty());
        assert!(v.resolve_wikilink("01-beginnings").is_some());

        let ch = v.create_chapter("my-life-story", "New Chapter").expect("chapter");
        assert!(ch.is_file());
        v.save_note(&ch, "# New Chapter\nBack to [[01-beginnings]].").expect("save");
        let ch1 = v.resolve_wikilink("01-beginnings").unwrap();
        let ch1_entry = v.notes.iter().find(|n| n.path == ch1).unwrap().clone();
        assert!(v.backlinks_for(&ch1_entry).contains(&ch));
        let _ = fs::remove_dir_all(&dir);
    }
}
