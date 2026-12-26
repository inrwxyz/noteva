//! Strict loopback-only Local LLM client and background worker (`127.0.0.1` / `localhost` / `::1`).
//! Uses plain `std::net::TcpStream` with zero cloud APIs or heavy HTTP/TLS dependencies.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Recommended lightweight starter model for beginner 1-click setup (~2.7 GB).
pub const DEFAULT_STARTER_MODEL: &str = "qwen3.5:2b";
pub const OLLAMA_DOWNLOAD_URL: &str = "https://ollama.com/download";

/// Locates a local `ollama` executable without spawning a shell.
pub fn find_ollama_exe() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("ollama.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let cand = PathBuf::from(local).join("Programs").join("Ollama").join("ollama.exe");
        if cand.is_file() {
            return Some(cand);
        }
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let cand = PathBuf::from(pf).join("Ollama").join("ollama.exe");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Launches `ollama serve` detached with no console window.
pub fn spawn_ollama_serve(exe: &Path) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to start Ollama: {e}"))
}

/// Stops any running local Ollama background server processes on explicit user request.
pub fn stop_ollama_processes() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/IM", "ollama.exe", "/IM", "ollama app.exe", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(())
    }
}

/// Installs Ollama via Windows Package Manager (`winget`) silently in the background.
pub fn install_ollama_via_winget() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let status = Command::new("winget")
            .args([
                "install",
                "--id",
                "Ollama.Ollama",
                "-e",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--silent",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("winget unavailable: {e}"))?;
        if status.success() || find_ollama_exe().is_some() {
            Ok(())
        } else {
            Err(format!("Ollama install exited with code {:?}", status.code()))
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("1-Click Setup is Windows-only".to_string())
    }
}

/// Normalizes `* [ ]` / `* [x]` task lines to `- [ ]` / `- [x]` outside fenced code blocks
/// so Noteva always renders clickable interactive task checkboxes.
pub fn normalize_task_checkboxes(md: &str) -> String {
    let mut in_fence = false;
    let mut out = Vec::new();
    for line in md.lines() {
        let tr = line.trim_start();
        if tr.starts_with("```") || tr.starts_with("~~~") {
            in_fence = !in_fence;
            out.push(line.to_string());
            continue;
        }
        if !in_fence {
            let lead_len = line.len() - tr.len();
            let lead = &line[..lead_len];
            if let Some(rest) = tr.strip_prefix("* [ ] ") {
                out.push(format!("{lead}- [ ] {rest}"));
                continue;
            }
            if let Some(rest) = tr.strip_prefix("* [x] ").or_else(|| tr.strip_prefix("* [X] ")) {
                out.push(format!("{lead}- [x] {rest}"));
                continue;
            }
            if let Some(rest) = tr.strip_prefix("* [  ] ") {
                out.push(format!("{lead}- [ ] {rest}"));
                continue;
            }
        }
        out.push(line.to_string());
    }
    out.join("\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiAction {
    Organize,
    Summarize,
    Translate,
}

impl AiAction {
    pub fn label(self) -> &'static str {
        match self {
            AiAction::Organize => "Organize",
            AiAction::Summarize => "Summarize",
            AiAction::Translate => "Translate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiThinkLevel {
    Fast,
    Think,
    Deep,
}

impl AiThinkLevel {
    pub fn label(self) -> &'static str {
        match self {
            AiThinkLevel::Fast => "Fast",
            AiThinkLevel::Think => "Think",
            AiThinkLevel::Deep => "Deep",
        }
    }

    pub fn uses_thinking(self) -> bool {
        matches!(self, AiThinkLevel::Think | AiThinkLevel::Deep)
    }
}

/// Supported translation target languages (auto-detect source).
pub const TRANSLATE_TARGET_LANGS: &[&str] = &[
    "English",
    "Hindi",
    "Bengali",
    "Spanish",
    "French",
    "German",
    "Portuguese",
    "Japanese",
    "Korean",
    "Chinese",
    "Arabic",
    "Russian",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmServerStatus {
    Unknown,
    Checking,
    Online(Vec<String>),
    Offline,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum LlmJob {
    Probe {
        url: String,
    },
    StartServer {
        url: String,
    },
    StopServer,
    InstallOllama {
        url: String,
    },
    PullModel {
        url: String,
        model: String,
        cancel: Arc<AtomicBool>,
    },
    Generate {
        url: String,
        model: String,
        action: AiAction,
        target_lang: String,
        think: AiThinkLevel,
        note_text: String,
        instruction: String,
        cancel: Arc<AtomicBool>,
    },
}

#[derive(Debug, Clone)]
pub enum LlmEvent {
    Status(LlmServerStatus),
    StartingServer,
    InstallingOllama,
    PullProgress {
        status: String,
        pct: Option<f32>,
    },
    PullDone {
        model: String,
    },
    StreamStarted,
    ThinkingDelta(String),
    ContentDelta(String),
    Done {
        content: String,
        thinking: String,
    },
    Cancelled,
    Error(String),
}

pub struct LocalLlmWorker {
    tx: Sender<LlmJob>,
    pub rx: Receiver<LlmEvent>,
}

impl LocalLlmWorker {
    pub fn start() -> Self {
        let (job_tx, job_rx) = mpsc::channel::<LlmJob>();
        let (ev_tx, ev_rx) = mpsc::channel::<LlmEvent>();
        thread::spawn(move || {
            for job in job_rx {
                match job {
                    LlmJob::Probe { url } => {
                        let status = probe_models(&url);
                        let _ = ev_tx.send(LlmEvent::Status(status));
                    }
                    LlmJob::StartServer { url } => {
                        let _ = ev_tx.send(LlmEvent::StartingServer);
                        if matches!(probe_models(&url), LlmServerStatus::Online(_)) {
                            let _ = ev_tx.send(LlmEvent::Status(probe_models(&url)));
                            continue;
                        }
                        let Some(exe) = find_ollama_exe() else {
                            let _ = ev_tx.send(LlmEvent::Error("Ollama is not installed on this PC.".to_string()));
                            let _ = ev_tx.send(LlmEvent::Status(LlmServerStatus::Offline));
                            continue;
                        };
                        if let Err(e) = spawn_ollama_serve(&exe) {
                            let _ = ev_tx.send(LlmEvent::Error(e));
                            let _ = ev_tx.send(LlmEvent::Status(LlmServerStatus::Offline));
                            continue;
                        }
                        let mut final_st = LlmServerStatus::Offline;
                        for _ in 0..24 {
                            thread::sleep(Duration::from_millis(500));
                            let st = probe_models(&url);
                            if matches!(st, LlmServerStatus::Online(_)) {
                                final_st = st;
                                break;
                            }
                        }
                        let _ = ev_tx.send(LlmEvent::Status(final_st));
                    }
                    LlmJob::StopServer => {
                        let _ = stop_ollama_processes();
                        thread::sleep(Duration::from_millis(350));
                        let _ = ev_tx.send(LlmEvent::Status(LlmServerStatus::Offline));
                    }
                    LlmJob::InstallOllama { url } => {
                        let _ = ev_tx.send(LlmEvent::InstallingOllama);
                        if let Err(e) = install_ollama_via_winget() {
                            let _ = ev_tx.send(LlmEvent::Error(e));
                            let _ = ev_tx.send(LlmEvent::Status(LlmServerStatus::Offline));
                            continue;
                        }
                        if let Some(exe) = find_ollama_exe() {
                            let _ = spawn_ollama_serve(&exe);
                            let mut final_st = LlmServerStatus::Offline;
                            for _ in 0..24 {
                                thread::sleep(Duration::from_millis(500));
                                let st = probe_models(&url);
                                if matches!(st, LlmServerStatus::Online(_)) {
                                    final_st = st;
                                    break;
                                }
                            }
                            let _ = ev_tx.send(LlmEvent::Status(final_st));
                        } else {
                            let _ = ev_tx.send(LlmEvent::Error("Installed, please restart Noteva or click Start Ollama.".to_string()));
                            let _ = ev_tx.send(LlmEvent::Status(LlmServerStatus::Offline));
                        }
                    }
                    LlmJob::PullModel { url, model, cancel } => {
                        match run_pull_stream(&url, &model, &cancel, &ev_tx) {
                            Ok(()) => {
                                if cancel.load(Ordering::Relaxed) {
                                    let _ = ev_tx.send(LlmEvent::Cancelled);
                                } else {
                                    let _ = ev_tx.send(LlmEvent::PullDone { model });
                                    let _ = ev_tx.send(LlmEvent::Status(probe_models(&url)));
                                }
                            }
                            Err(e) => {
                                if cancel.load(Ordering::Relaxed) {
                                    let _ = ev_tx.send(LlmEvent::Cancelled);
                                } else {
                                    let _ = ev_tx.send(LlmEvent::Error(e));
                                }
                            }
                        }
                    }
                    LlmJob::Generate {
                        url,
                        model,
                        action,
                        target_lang,
                        think,
                        note_text,
                        instruction,
                        cancel,
                    } => {
                        let _ = ev_tx.send(LlmEvent::StreamStarted);
                        match run_chat_stream(
                            &url,
                            &model,
                            action,
                            &target_lang,
                            think,
                            &note_text,
                            &instruction,
                            &cancel,
                            &ev_tx,
                        ) {
                            Ok((content, thinking)) => {
                                if cancel.load(Ordering::Relaxed) {
                                    let _ = ev_tx.send(LlmEvent::Cancelled);
                                } else {
                                    let _ = ev_tx.send(LlmEvent::Done { content, thinking });
                                }
                            }
                            Err(e) => {
                                if cancel.load(Ordering::Relaxed) {
                                    let _ = ev_tx.send(LlmEvent::Cancelled);
                                } else {
                                    let _ = ev_tx.send(LlmEvent::Error(e));
                                }
                            }
                        }
                    }
                }
            }
        });
        Self { tx: job_tx, rx: ev_rx }
    }

    pub fn send(&self, job: LlmJob) {
        let _ = self.tx.send(job);
    }

    pub fn drain(&self) -> Vec<LlmEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

/// Validates that `raw_url` points strictly to an HTTP loopback endpoint (`127.0.0.1`, `localhost`, `::1`).
/// Returns `(host_header, socket_addr)` or an error message rejecting remote/cloud URLs.
pub fn parse_loopback_endpoint(raw_url: &str) -> Result<(String, SocketAddr), String> {
    let trimmed = raw_url.trim().trim_end_matches('/');
    let rest = if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else if trimmed.starts_with("https://") {
        return Err("Only plain HTTP loopback endpoints are allowed (no remote HTTPS)".to_string());
    } else {
        trimmed
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return Err("Enter a local server address like http://127.0.0.1:11434".to_string());
    }

    let (host, port) = if let Some(after_lb) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_lb.split_once(']') else {
            return Err("Invalid IPv6 loopback address".to_string());
        };
        let port = if let Some(p) = tail.strip_prefix(':') {
            p.parse::<u16>().map_err(|_| "Invalid port number".to_string())?
        } else if tail.is_empty() {
            11434
        } else {
            return Err("Invalid loopback port".to_string());
        };
        (ipv6, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p.parse::<u16>().map_err(|_| "Invalid port number".to_string())?;
        (h, port)
    } else {
        (authority, 11434)
    };

    let host_low = host.to_ascii_lowercase();
    let is_loopback_name = host_low == "localhost"
        || host_low == "::1"
        || host
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false);
    if !is_loopback_name {
        return Err("Blocked: only 127.0.0.1 / localhost endpoints are permitted".to_string());
    }

    let resolved = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Address lookup failed: {e}"))?
        .find(|a| a.ip().is_loopback())
        .ok_or_else(|| "Endpoint did not resolve to loopback".to_string())?;

    let host_hdr = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Ok((host_hdr, resolved))
}

fn connect_loopback(raw_url: &str, read_timeout: Duration) -> Result<(String, TcpStream), String> {
    let (host_hdr, addr) = parse_loopback_endpoint(raw_url)?;
    let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))
        .map_err(|_| "Local model server is offline".to_string())?;
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    Ok((host_hdr, stream))
}

fn read_http_headers(reader: &mut BufReader<TcpStream>) -> Result<(u16, bool, Option<usize>), String> {
    let mut status_line = String::new();
    let n = reader
        .read_line(&mut status_line)
        .map_err(|e| format!("Read status failed: {e}"))?;
    if n == 0 {
        return Err("Empty response from local server".to_string());
    }
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut chunked = false;
    let mut content_len = None;
    loop {
        let mut line = String::new();
        let bytes = reader
            .read_line(&mut line)
            .map_err(|e| format!("Read header failed: {e}"))?;
        if bytes == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let low = line.to_ascii_lowercase();
        if low.starts_with("transfer-encoding:") && low.contains("chunked") {
            chunked = true;
        } else if let Some(val) = low.strip_prefix("content-length:") {
            content_len = val.trim().parse::<usize>().ok();
        }
    }
    Ok((code, chunked, content_len))
}

fn read_body_to_string(
    reader: &mut BufReader<TcpStream>,
    chunked: bool,
    content_len: Option<usize>,
) -> Result<String, String> {
    let mut out = Vec::new();
    if chunked {
        loop {
            let mut size_line = String::new();
            let n = reader
                .read_line(&mut size_line)
                .map_err(|e| format!("Read chunk size failed: {e}"))?;
            if n == 0 {
                break;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("0");
            let sz = usize::from_str_radix(hex, 16).unwrap_or(0);
            if sz == 0 {
                break;
            }
            let mut buf = vec![0u8; sz];
            reader
                .read_exact(&mut buf)
                .map_err(|e| format!("Read chunk failed: {e}"))?;
            out.extend_from_slice(&buf);
            let mut crlf = String::new();
            let _ = reader.read_line(&mut crlf);
        }
    } else if let Some(len) = content_len {
        let mut buf = vec![0u8; len.min(4 * 1024 * 1024)];
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("Read body failed: {e}"))?;
        out = buf;
    } else {
        let _ = reader.read_to_end(&mut out);
    }
    String::from_utf8(out).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

pub fn probe_models(raw_url: &str) -> LlmServerStatus {
    let (host_hdr, mut stream) = match connect_loopback(raw_url, Duration::from_secs(3)) {
        Ok(v) => v,
        Err(e) if e.contains("offline") => return LlmServerStatus::Offline,
        Err(e) => return LlmServerStatus::Error(e),
    };
    let req = format!(
        "GET /api/tags HTTP/1.1\r\nHost: {host_hdr}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return LlmServerStatus::Offline;
    }
    let mut reader = BufReader::new(stream);
    let (code, chunked, clen) = match read_http_headers(&mut reader) {
        Ok(h) => h,
        Err(_) => return LlmServerStatus::Offline,
    };
    if code != 200 {
        return LlmServerStatus::Error(format!("Server returned HTTP {code}"));
    }
    let body = match read_body_to_string(&mut reader, chunked, clen) {
        Ok(b) => b,
        Err(e) => return LlmServerStatus::Error(e),
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) else {
        return LlmServerStatus::Error("Unexpected /api/tags JSON".to_string());
    };
    let mut models = Vec::new();
    if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
        for m in arr {
            if let Some(name) = m.get("name").and_then(|v| v.as_str()) {
                let clean = name.trim();
                if !clean.is_empty() && !models.iter().any(|x: &String| x == clean) {
                    models.push(clean.to_string());
                }
            }
        }
    }
    LlmServerStatus::Online(models)
}

/// Detects dominant source script so tiny local models translate reliably across Indic scripts.
pub fn detect_source_language_hint(text: &str) -> &'static str {
    let mut bn = 0usize;
    let mut hi = 0usize;
    let mut ar = 0usize;
    let mut cjk = 0usize;
    let mut cyr = 0usize;
    for ch in text.chars() {
        let u = ch as u32;
        if (0x0980..=0x09FF).contains(&u) {
            bn += 1;
        } else if (0x0900..=0x097F).contains(&u) {
            hi += 1;
        } else if (0x0600..=0x06FF).contains(&u) {
            ar += 1;
        } else if (0x4E00..=0x9FFF).contains(&u) {
            cjk += 1;
        } else if (0x0400..=0x04FF).contains(&u) {
            cyr += 1;
        }
    }
    if bn >= 3 && bn >= hi {
        "Bengali"
    } else if hi >= 3 {
        "Hindi"
    } else if ar >= 3 {
        "Arabic"
    } else if cjk >= 3 {
        "Chinese/Japanese"
    } else if cyr >= 3 {
        "Russian"
    } else {
        ""
    }
}

pub fn build_prompt(
    action: AiAction,
    target_lang: &str,
    think: AiThinkLevel,
    note_text: &str,
    instruction: &str,
) -> (String, String) {
    let sys = match action {
        AiAction::Organize => "You are an offline Markdown writing assistant. Reorganize the user's note cleanly with proper headings, punctuation, paragraphs, and '- [ ]' task checkboxes (never '* [ ]') where actionable. Preserve original facts and language. Output ONLY the clean Markdown note with no preamble or commentary.",
        AiAction::Summarize => "You are an offline Markdown note summarizer. Produce a concise, clear Markdown summary with key bullet points preserving exact facts and language. Output ONLY the summary with no preamble or commentary.",
        AiAction::Translate => match target_lang {
            "Hindi" => "Translate the input to Hindi language using Hindi alphabet (देवनागरी). Preserve Markdown lines and '- [ ]' checkboxes. Example: Hello -> नमस्ते. Output only Hindi.",
            "Bengali" => "Translate the input to Bengali language using Bengali alphabet (বাংলা). Preserve Markdown lines and '- [ ]' checkboxes. Example: Hello -> নমস্কার. Output only Bengali.",
            "Arabic" => "Translate the input to Arabic language using Arabic alphabet (العربية). Preserve Markdown lines and '- [ ]' checkboxes. Output only Arabic.",
            "Russian" => "Translate the input to Russian language using Cyrillic alphabet. Preserve Markdown lines and '- [ ]' checkboxes. Output only Russian.",
            _ => "You are an offline translator. Translate every line into the requested target language while keeping Markdown formatting intact. Output only the translation.",
        },
    };
    let extra = instruction.trim();
    let depth_note = if think == AiThinkLevel::Deep {
        "\nEnsure thorough structure and verify no details are dropped."
    } else {
        ""
    };
    let user = match action {
        AiAction::Translate => {
            let src = detect_source_language_hint(note_text);
            let header = if src.is_empty() || src.eq_ignore_ascii_case(target_lang) {
                format!("Translate to {target_lang}:")
            } else {
                format!("Translate from {src} to {target_lang}:")
            };
            if extra.is_empty() {
                format!("{header}{depth_note}\n{note_text}")
            } else {
                format!("{header}\nInstruction: {extra}{depth_note}\n{note_text}")
            }
        }
        _ => {
            if extra.is_empty() {
                format!("{note_text}{depth_note}")
            } else {
                format!("Instruction: {extra}{depth_note}\n\n{note_text}")
            }
        }
    };
    (sys.to_string(), user)
}

/// Removes inline `<think>...</think>` blocks emitted by some reasoning models so notes stay clean.
pub fn split_inline_thinking(raw: &str) -> (String, String) {
    let mut clean = String::new();
    let mut thought = String::new();
    let mut rest = raw;
    while let Some(s) = rest.find("<think>") {
        clean.push_str(&rest[..s]);
        let after = &rest[s + 7..];
        if let Some(e) = after.find("</think>") {
            thought.push_str(after[..e].trim());
            thought.push('\n');
            rest = &after[e + 8..];
        } else {
            thought.push_str(after.trim());
            return (clean.trim().to_string(), thought.trim().to_string());
        }
    }
    clean.push_str(rest);
    (clean.trim().to_string(), thought.trim().to_string())
}

#[allow(clippy::too_many_arguments)]
fn run_chat_stream(
    raw_url: &str,
    model: &str,
    action: AiAction,
    target_lang: &str,
    think: AiThinkLevel,
    note_text: &str,
    instruction: &str,
    cancel: &Arc<AtomicBool>,
    ev_tx: &Sender<LlmEvent>,
) -> Result<(String, String), String> {
    if model.trim().is_empty() {
        return Err("Select an installed local model first".to_string());
    }
    let read_timeout_s = match think {
        AiThinkLevel::Fast => 60,
        AiThinkLevel::Think => 120,
        AiThinkLevel::Deep => 180,
    };
    let num_predict = match think {
        AiThinkLevel::Fast => 1024,
        AiThinkLevel::Think => 2048,
        AiThinkLevel::Deep => 3072,
    };
    let (host_hdr, mut stream) = connect_loopback(raw_url, Duration::from_secs(read_timeout_s))?;
    let (sys, user) = build_prompt(action, target_lang, think, note_text, instruction);
    let payload = serde_json::json!({
        "model": model.trim(),
        "stream": true,
        "think": think.uses_thinking(),
        "options": {
            "num_predict": num_predict,
            "temperature": 0.2
        },
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": user }
        ]
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let req = format!(
        "POST /api/chat HTTP/1.1\r\nHost: {host_hdr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|e| format!("Send failed: {e}"))?;

    let mut reader = BufReader::new(stream);
    let (code, chunked, _) = read_http_headers(&mut reader)?;
    if code != 200 {
        return Err(format!("Local model returned HTTP {code}"));
    }

    let mut full_content = String::new();
    let mut full_thinking = String::new();
    let mut pending_line = String::new();
    let mut done_reason = String::new();

    let mut process_json_line = |line: &str| {
        let tr = line.trim();
        if tr.is_empty() {
            return;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(tr) {
            if let Some(dr) = val.get("done_reason").and_then(|v| v.as_str()) {
                if !dr.is_empty() {
                    done_reason = dr.to_string();
                }
            }
            if let Some(msg) = val.get("message") {
                if let Some(th) = msg.get("thinking").and_then(|v| v.as_str()) {
                    if !th.is_empty() {
                        full_thinking.push_str(th);
                        let _ = ev_tx.send(LlmEvent::ThinkingDelta(th.to_string()));
                    }
                }
                if let Some(ct) = msg.get("content").and_then(|v| v.as_str()) {
                    if !ct.is_empty() {
                        full_content.push_str(ct);
                        let _ = ev_tx.send(LlmEvent::ContentDelta(ct.to_string()));
                    }
                }
            }
        }
    };

    if chunked {
        loop {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut size_line = String::new();
            let n = reader
                .read_line(&mut size_line)
                .map_err(|e| format!("Stream read failed: {e}"))?;
            if n == 0 {
                break;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("0");
            let sz = usize::from_str_radix(hex, 16).unwrap_or(0);
            if sz == 0 {
                break;
            }
            let mut buf = vec![0u8; sz];
            reader
                .read_exact(&mut buf)
                .map_err(|e| format!("Chunk read failed: {e}"))?;
            let mut crlf = String::new();
            let _ = reader.read_line(&mut crlf);
            if let Ok(part) = std::str::from_utf8(&buf) {
                pending_line.push_str(part);
                while let Some(nl) = pending_line.find('\n') {
                    let line = pending_line[..nl].to_string();
                    pending_line.drain(..=nl);
                    process_json_line(&line);
                }
            }
        }
        if !pending_line.trim().is_empty() {
            process_json_line(&pending_line);
        }
    } else {
        loop {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut line = String::new();
            let n = reader
                .read_line(&mut line)
                .map_err(|e| format!("Stream read failed: {e}"))?;
            if n == 0 {
                break;
            }
            process_json_line(&line);
        }
    }

    let (raw_clean, inline_thought) = split_inline_thinking(&full_content);
    let clean_content = if action == AiAction::Organize {
        normalize_task_checkboxes(&raw_clean)
    } else {
        raw_clean
    };
    let combined_thought = if inline_thought.is_empty() {
        full_thinking.trim().to_string()
    } else if full_thinking.trim().is_empty() {
        inline_thought
    } else {
        format!("{}\n{}", full_thinking.trim(), inline_thought)
    };
    if !cancel.load(Ordering::Relaxed) && clean_content.trim().is_empty() {
        if done_reason == "length" && !combined_thought.is_empty() {
            return Err("Model ran out of tokens while thinking — switch Speed to Fast and try again.".to_string());
        }
        if !combined_thought.is_empty() {
            return Err("Model produced reasoning only with no final output — switch Speed to Fast and try again.".to_string());
        }
        return Err("Model returned an empty response.".to_string());
    }
    Ok((clean_content, combined_thought))
}

fn run_pull_stream(
    raw_url: &str,
    model: &str,
    cancel: &Arc<AtomicBool>,
    ev_tx: &Sender<LlmEvent>,
) -> Result<(), String> {
    let model = model.trim();
    if model.is_empty() {
        return Err("Model name cannot be empty".to_string());
    }
    let (host_hdr, mut stream) = connect_loopback(raw_url, Duration::from_secs(120))?;
    let payload = serde_json::json!({
        "name": model,
        "stream": true
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let req = format!(
        "POST /api/pull HTTP/1.1\r\nHost: {host_hdr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|e| format!("Pull request failed: {e}"))?;

    let mut reader = BufReader::new(stream);
    let (code, chunked, _) = read_http_headers(&mut reader)?;
    if code != 200 {
        return Err(format!("Model pull returned HTTP {code}"));
    }

    let handle_line = |line: &str| {
        let tr = line.trim();
        if tr.is_empty() {
            return;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(tr) {
            let status = val
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("Downloading…")
                .to_string();
            let pct = match (
                val.get("completed").and_then(|v| v.as_f64()),
                val.get("total").and_then(|v| v.as_f64()),
            ) {
                (Some(c), Some(t)) if t > 0.0 => Some((c / t).clamp(0.0, 1.0) as f32),
                _ => None,
            };
            let _ = ev_tx.send(LlmEvent::PullProgress { status, pct });
        }
    };

    if chunked {
        let mut pending = String::new();
        loop {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut size_line = String::new();
            let n = reader.read_line(&mut size_line).map_err(|e| format!("Pull stream failed: {e}"))?;
            if n == 0 {
                break;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("0");
            let sz = usize::from_str_radix(hex, 16).unwrap_or(0);
            if sz == 0 {
                break;
            }
            let mut buf = vec![0u8; sz];
            reader.read_exact(&mut buf).map_err(|e| format!("Pull chunk failed: {e}"))?;
            let mut crlf = String::new();
            let _ = reader.read_line(&mut crlf);
            if let Ok(part) = std::str::from_utf8(&buf) {
                pending.push_str(part);
                while let Some(nl) = pending.find('\n') {
                    let line = pending[..nl].to_string();
                    pending.drain(..=nl);
                    handle_line(&line);
                }
            }
        }
        if !pending.trim().is_empty() {
            handle_line(&pending);
        }
    } else {
        loop {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut line = String::new();
            let n = reader.read_line(&mut line).map_err(|e| format!("Pull stream failed: {e}"))?;
            if n == 0 {
                break;
            }
            handle_line(&line);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_star_task_checkboxes_outside_code() {
        let input = "* [ ] Buy milk\n  * [x] Done task\n```md\n* [ ] keep inside fence\n```";
        let out = normalize_task_checkboxes(input);
        assert!(out.contains("- [ ] Buy milk"));
        assert!(out.contains("  - [x] Done task"));
        assert!(out.contains("* [ ] keep inside fence"));
    }

    #[test]
    fn loopback_validator_rejects_remote_and_https_urls() {
        assert!(parse_loopback_endpoint("http://127.0.0.1:11434").is_ok());
        assert!(parse_loopback_endpoint("http://localhost:11434").is_ok());
        assert!(parse_loopback_endpoint("http://[::1]:11434").is_ok());
        assert!(parse_loopback_endpoint("https://127.0.0.1:11434").is_err());
        assert!(parse_loopback_endpoint("http://example.com:11434").is_err());
        assert!(parse_loopback_endpoint("https://api.openai.com").is_err());
    }

    #[test]
    fn split_inline_thinking_strips_tags_cleanly() {
        let (clean, thought) =
            split_inline_thinking("<think>plan steps</think>\n### Summary\n- Ready");
        assert_eq!(thought, "plan steps");
        assert_eq!(clean, "### Summary\n- Ready");
    }

    #[test]
    fn translate_target_list_includes_bengali_and_enforces_hindi_script() {
        assert!(TRANSLATE_TARGET_LANGS.contains(&"Bengali"));
        assert!(TRANSLATE_TARGET_LANGS.contains(&"Hindi"));
        let (sys, user) = build_prompt(AiAction::Translate, "Hindi", AiThinkLevel::Fast, "আমি ভালো আছি", "");
        assert!(sys.contains("देवनागरी") && sys.contains("नमस्ते"));
        assert!(user.contains("Translate from Bengali to Hindi:"));
    }
}
