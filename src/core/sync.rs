use crate::core::atomic::write_atomic;
use crate::core::crypto::export_encrypted_backup;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStatus {
    Idle,
    Syncing(String),
    Synced(String),
    Error(String),
}

#[derive(Debug, Clone, Default)]
pub struct GitHubProbe {
    pub checked: bool,
    pub git_available: bool,
    pub gh_available: bool,
    pub active_account: String,
}

#[derive(Debug, Clone)]
pub enum SyncEvent {
    ProbeResult(GitHubProbe),
    Done(Result<String, String>),
}

pub enum SyncJob {
    ProbeGitHub,
    GitHubSync {
        vault_dir: PathBuf,
        repo: String,
        expected_account: String,
    },
    GDriveBackup {
        source_dir: PathBuf,
        gdrive_dir: PathBuf,
        archive_name: String,
        passphrase: Option<String>,
        allow_plain: bool,
    },
}

pub struct SyncWorker {
    tx: Sender<SyncJob>,
    pub rx: Receiver<SyncEvent>,
}

fn run_hidden(program: &str, args: &[&str], cwd: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Err(stderr)
    } else {
        Err(format!("{program} exited with {}", out.status))
    }
}

fn probe_github() -> GitHubProbe {
    let git_available = run_hidden("git", &["--version"], None).is_ok();
    let gh_available = run_hidden("gh", &["--version"], None).is_ok();
    let active_account = if gh_available {
        run_hidden("gh", &["api", "user", "--jq", ".login"], None).unwrap_or_default()
    } else {
        String::new()
    };
    GitHubProbe {
        checked: true,
        git_available,
        gh_available,
        active_account,
    }
}

fn ensure_vault_gitignore(vault_dir: &Path) -> Result<(), String> {
    let p = vault_dir.join(".gitignore");
    if !p.exists() {
        write_atomic(&p, b".trash/\n*.tmp\n*.rekeybak.tmp\n")?;
    }
    Ok(())
}

fn sync_github_vault(vault_dir: &Path, repo: &str, expected_account: &str) -> Result<String, String> {
    if !vault_dir.is_dir() {
        return Err("Vault folder missing".to_string());
    }
    let clean_repo = repo.trim();
    if clean_repo.is_empty() {
        return Err("Set a GitHub repo (owner/name) in Settings first".to_string());
    }
    let clean_acct = expected_account.trim();
    if !clean_acct.is_empty() {
        let current = run_hidden("gh", &["api", "user", "--jq", ".login"], None)
            .map_err(|_| "GitHub CLI (gh) is not signed in".to_string())?;
        if !current.eq_ignore_ascii_case(clean_acct) {
            return Err(format!("Active gh account is '{current}', expected '{clean_acct}'"));
        }
    }

    ensure_vault_gitignore(vault_dir)?;
    if !vault_dir.join(".git").exists() {
        run_hidden("git", &["init", "-b", "main"], Some(vault_dir))?;
    }
    let remote_url = if clean_repo.starts_with("http://") || clean_repo.starts_with("https://") || clean_repo.starts_with("git@") {
        clean_repo.to_string()
    } else {
        format!("https://github.com/{clean_repo}.git")
    };
    if run_hidden("git", &["remote", "get-url", "origin"], Some(vault_dir)).is_ok() {
        run_hidden("git", &["remote", "set-url", "origin", &remote_url], Some(vault_dir))?;
    } else {
        run_hidden("git", &["remote", "add", "origin", &remote_url], Some(vault_dir))?;
    }

    run_hidden("git", &["add", "-A"], Some(vault_dir))?;
    let status = run_hidden("git", &["status", "--porcelain"], Some(vault_dir))?;
    if status.is_empty() {
        return Ok("GitHub up to date".to_string());
    }
    run_hidden("git", &["commit", "-m", "Noteva vault sync"], Some(vault_dir))?;
    run_hidden("git", &["push", "-u", "origin", "HEAD"], Some(vault_dir))?;
    Ok("Synced to GitHub".to_string())
}

fn copy_vault_plain(src: &Path, dst: &Path) -> Result<usize, String> {
    let mut count = 0usize;
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let entries = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let from = entry.path();
        let name = entry.file_name();
        let nstr = name.to_string_lossy();
        if nstr == ".git" || nstr == ".trash" || nstr.ends_with(".tmp") || nstr.ends_with(".rekeybak.tmp") {
            continue;
        }
        let to = dst.join(name);
        if from.is_dir() {
            count += copy_vault_plain(&from, &to)?;
        } else if from.is_file() {
            let bytes = fs::read(&from).map_err(|e| e.to_string())?;
            write_atomic(&to, &bytes)?;
            count += 1;
        }
    }
    Ok(count)
}

fn backup_to_gdrive(
    source_dir: &Path,
    gdrive_dir: &Path,
    archive_name: &str,
    passphrase: Option<&str>,
    allow_plain: bool,
) -> Result<String, String> {
    if !gdrive_dir.is_dir() {
        fs::create_dir_all(gdrive_dir).map_err(|e| format!("Backup folder unavailable: {e}"))?;
    }
    if let Some(pass) = passphrase.filter(|p| p.len() >= 4) {
        let safe_name = if archive_name.ends_with(".noteva") {
            archive_name.to_string()
        } else {
            format!("{archive_name}.noteva")
        };
        let dest = gdrive_dir.join(safe_name);
        let n = export_encrypted_backup(source_dir, &dest, pass)?;
        Ok(format!("Backed up {n} files (encrypted) to Drive folder"))
    } else if allow_plain {
        let dest = gdrive_dir.join("Noteva-Sync");
        let n = copy_vault_plain(source_dir, &dest)?;
        Ok(format!("Copied {n} files (unencrypted) to backup folder"))
    } else {
        Ok("Skipped auto backup (unlock Noteva to encrypt)".to_string())
    }
}

impl SyncWorker {
    pub fn start() -> Self {
        let (job_tx, job_rx) = mpsc::channel::<SyncJob>();
        let (ev_tx, ev_rx) = mpsc::channel::<SyncEvent>();

        thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                match job {
                    SyncJob::ProbeGitHub => {
                        let _ = ev_tx.send(SyncEvent::ProbeResult(probe_github()));
                    }
                    SyncJob::GitHubSync {
                        vault_dir,
                        repo,
                        expected_account,
                    } => {
                        let res = sync_github_vault(&vault_dir, &repo, &expected_account);
                        let _ = ev_tx.send(SyncEvent::Done(res));
                    }
                    SyncJob::GDriveBackup {
                        source_dir,
                        gdrive_dir,
                        archive_name,
                        passphrase,
                        allow_plain,
                    } => {
                        let res = backup_to_gdrive(
                            &source_dir,
                            &gdrive_dir,
                            &archive_name,
                            passphrase.as_deref(),
                            allow_plain,
                        );
                        let _ = ev_tx.send(SyncEvent::Done(res));
                    }
                }
            }
        });

        Self { tx: job_tx, rx: ev_rx }
    }

    pub fn send(&self, job: SyncJob) {
        let _ = self.tx.send(job);
    }

    /// Waits for a `SyncEvent::Done` result within `timeout`, ignoring earlier probe results.
    pub fn wait_done(&self, timeout: std::time::Duration) -> Option<Result<String, String>> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let rem = deadline.saturating_duration_since(std::time::Instant::now());
            if rem.is_zero() {
                return None;
            }
            match self.rx.recv_timeout(rem) {
                Ok(SyncEvent::Done(res)) => return Some(res),
                Ok(SyncEvent::ProbeResult(_)) => continue,
                Err(_) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gdrive_backup_skips_plaintext_when_not_allowed() {
        let root = std::env::temp_dir().join(format!("noteva_sync_test_{}", std::process::id()));
        let src = root.join("vault");
        let dst = root.join("drive");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("secret.md"), "private note").unwrap();

        let msg = backup_to_gdrive(&src, &dst, "noteva-vault-backup.noteva", None, false).unwrap();
        assert!(msg.contains("Skipped"));
        assert!(!dst.join("Noteva-Sync").exists());

        let msg_plain = backup_to_gdrive(&src, &dst, "noteva-vault", None, true).unwrap();
        assert!(msg_plain.contains("unencrypted"));
        assert!(dst.join("Noteva-Sync").join("secret.md").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
