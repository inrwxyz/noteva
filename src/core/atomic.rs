use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn temp_sibling_path(path: &Path, tag: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{name}.{tag}.{pid}.{seq}.tmp"))
}

/// Writes `bytes` to a flushed sibling temp file and replaces `path` atomically.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let tmp = temp_sibling_path(path, "ntv");
    let write_res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

pub fn prev_backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "backup.noteva".to_string());
    let prev_name = if let Some(stem) = name.strip_suffix(".noteva") {
        format!("{stem}.prev.noteva")
    } else {
        format!("{name}.prev")
    };
    path.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(prev_name)
}

/// Writes a flushed temp archive, preserves any existing `path` as `.prev.noteva`, then renames.
pub fn write_atomic_with_prev(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let tmp = temp_sibling_path(path, "bak");
    let write_res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        if path.is_file() {
            let prev = prev_backup_path(path);
            let prev_tmp = temp_sibling_path(&prev, "prev");
            fs::copy(path, &prev_tmp).map_err(|e| e.to_string())?;
            if let Ok(pf) = File::open(&prev_tmp) {
                let _ = pf.sync_all();
            }
            fs::rename(&prev_tmp, &prev).map_err(|e| {
                let _ = fs::remove_file(&prev_tmp);
                e.to_string()
            })?;
        }
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_target_without_leaving_temp_files() {
        let dir = std::env::temp_dir().join(format!("noteva_atomic_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("note.md");

        write_atomic(&target, b"first").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"first");
        write_atomic(&target, b"second").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"second");

        let count = fs::read_dir(&dir).unwrap().count();
        assert_eq!(count, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_with_prev_keeps_last_good_backup() {
        let dir = std::env::temp_dir().join(format!("noteva_atomic_prev_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("noteva-vault-backup.noteva");
        let prev = prev_backup_path(&target);

        write_atomic_with_prev(&target, b"v1").unwrap();
        assert!(!prev.exists());
        write_atomic_with_prev(&target, b"v2").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v2");
        assert_eq!(fs::read(&prev).unwrap(), b"v1");
        let _ = fs::remove_dir_all(&dir);
    }
}
