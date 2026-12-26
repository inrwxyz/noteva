use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1584272683422716051";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RpcMode {
    Minimal,
    Book,
    Full,
}

#[derive(Clone)]
pub struct RpcPayload {
    pub enabled: bool,
    pub client_id: String,
    pub mode: RpcMode,
    pub animated: bool,
    pub anim_step: u8,
    pub music_playing: bool,
    pub music_title: String,
    pub view_label: String,
    pub book_title: String,
    pub note_title: String,
    pub words: usize,
    pub start_epoch_s: i64,
}

enum RpcCommand {
    Update(RpcPayload),
    Clear,
    Shutdown,
}

pub struct DiscordRpc {
    tx: Sender<RpcCommand>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Default for DiscordRpc {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscordRpc {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<RpcCommand>();
        let handle = thread::spawn(move || {
            let mut worker = RpcWorker::new();
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    RpcCommand::Update(p) => worker.update(&p),
                    RpcCommand::Clear => worker.clear(),
                    RpcCommand::Shutdown => {
                        worker.clear();
                        break;
                    }
                }
            }
            worker.clear();
        });
        Self {
            tx,
            worker: Some(handle),
        }
    }

    pub fn update(&self, payload: RpcPayload) {
        let _ = self.tx.send(RpcCommand::Update(payload));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(RpcCommand::Clear);
    }

    pub fn shutdown(&mut self) {
        if let Some(handle) = self.worker.take() {
            let _ = self.tx.send(RpcCommand::Shutdown);
            let _ = handle.join();
        }
    }
}

impl Drop for DiscordRpc {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn effective_client_id(custom: &str) -> &str {
    let trimmed = custom.trim();
    if trimmed.is_empty() {
        DEFAULT_DISCORD_CLIENT_ID
    } else {
        trimmed
    }
}

pub fn now_unix_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn format_activity_texts(p: &RpcPayload) -> (String, String) {
    let dots = if p.animated {
        match p.anim_step % 4 {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        }
    } else {
        ""
    };
    let music_suffix = if p.music_playing {
        if !p.music_title.trim().is_empty() && p.mode != RpcMode::Minimal {
            let short_song: String = p.music_title.trim().chars().take(28).collect();
            format!(" · \u{1F3A7} {short_song}")
        } else {
            " · \u{1F3A7} Listening".to_string()
        }
    } else {
        String::new()
    };
    match p.mode {
        RpcMode::Minimal => (
            "Using Noteva".to_string(),
            if p.animated || p.music_playing {
                format!("{}{dots}{music_suffix}", p.view_label)
            } else {
                "Offline notes & books".to_string()
            },
        ),
        RpcMode::Book => {
            let book = if p.book_title.trim().is_empty() {
                "Untitled Book".to_string()
            } else {
                p.book_title.trim().to_string()
            };
            (book, format!("{}{dots}{music_suffix}", p.view_label))
        }
        RpcMode::Full => {
            let details = if p.book_title.trim().is_empty() {
                format!("{}{dots}{music_suffix}", p.view_label)
            } else {
                format!("{}{dots} · {}", p.view_label, p.book_title.trim())
            };
            let note = if p.note_title.trim().is_empty() {
                "Draft".to_string()
            } else {
                p.note_title.trim().to_string()
            };
            let state = if p.music_playing {
                format!("{note} ({}w){music_suffix}", p.words)
            } else {
                format!("{note} ({} words)", p.words)
            };
            (details, state)
        }
    }
}

pub fn build_clear_json(pid: u32, nonce: u64) -> String {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid },
        "nonce": nonce.to_string()
    })
    .to_string()
}

pub fn build_activity_json(p: &RpcPayload, pid: u32, nonce: u64) -> String {
    let (details_raw, state_raw) = format_activity_texts(p);
    let details = clamp_rpc_text(&details_raw, "Noteva");
    let state = clamp_rpc_text(&state_raw, "Writing");
    let small = if p.music_playing {
        Some(json!({ "small_text": "Listening with headphones" }))
    } else {
        None
    };
    let mut assets = json!({
        "large_image": "noteva",
        "large_text": "Noteva"
    });
    if let Some(s) = small {
        if let Some(obj) = assets.as_object_mut() {
            if let Some(st) = s.get("small_text") {
                obj.insert("small_text".to_string(), st.clone());
            }
        }
    }
    let activity = json!({
        "details": details,
        "state": state,
        "timestamps": { "start": p.start_epoch_s.max(0) },
        "assets": assets
    });
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": activity
        },
        "nonce": nonce.to_string()
    })
    .to_string()
}

struct RpcWorker {
    pipe: Option<File>,
    connected_id: String,
    nonce: u64,
}

impl RpcWorker {
    fn new() -> Self {
        Self {
            pipe: None,
            connected_id: String::new(),
            nonce: 1,
        }
    }

    fn try_connect(&mut self, client_id: &str) -> bool {
        let cid = effective_client_id(client_id);
        if cid.is_empty() {
            self.disconnect();
            return false;
        }
        if self.pipe.is_some() && self.connected_id == cid {
            return true;
        }
        self.disconnect();
        for idx in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{idx}");
            if let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) {
                let payload = json!({ "v": 1, "client_id": cid }).to_string();
                if write_frame(&mut file, 0, &payload).is_ok()
                    && read_frame_nonfatal(&mut file).is_ok()
                {
                    self.pipe = Some(file);
                    self.connected_id = cid.to_string();
                    return true;
                }
            }
        }
        false
    }

    fn update(&mut self, p: &RpcPayload) {
        if !p.enabled {
            self.clear();
            return;
        }
        if !self.try_connect(&p.client_id) {
            return;
        }
        let body = build_activity_json(p, std::process::id(), self.nonce);
        self.nonce += 1;
        if let Some(ref mut file) = self.pipe {
            if write_frame(file, 1, &body).is_err() || read_frame_nonfatal(file).is_err() {
                self.disconnect();
            }
        }
    }

    fn clear(&mut self) {
        if let Some(ref mut file) = self.pipe {
            let body = build_clear_json(std::process::id(), self.nonce);
            self.nonce += 1;
            let _ = write_frame(file, 1, &body);
            // Brief drain pause avoids blocking indefinitely if Discord hangs while letting IPC consume clear.
            thread::sleep(Duration::from_millis(45));
            let _ = write_frame(file, 2, "{}");
        }
        self.disconnect();
    }

    fn disconnect(&mut self) {
        self.pipe = None;
        self.connected_id.clear();
    }
}

fn clamp_rpc_text(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let s = if trimmed.is_empty() { fallback } else { trimmed };
    let mut out: String = s.chars().take(128).collect();
    if out.chars().count() < 2 {
        out.push('\u{200b}');
    }
    out
}

fn write_frame(file: &mut File, opcode: u32, payload: &str) -> std::io::Result<()> {
    let bytes = payload.as_bytes();
    let mut header = [0u8; 8];
    header[0..4].copy_from_slice(&opcode.to_le_bytes());
    header[4..8].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    file.write_all(&header)?;
    file.write_all(bytes)?;
    file.flush()
}

fn read_frame_nonfatal(file: &mut File) -> std::io::Result<()> {
    let mut header = [0u8; 8];
    file.read_exact(&mut header)?;
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len <= 65536 {
        let mut buf = vec![0u8; len];
        let _ = file.read_exact(&mut buf);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(mode: RpcMode, animated: bool, anim_step: u8) -> RpcPayload {
        RpcPayload {
            enabled: true,
            client_id: "1234567890".to_string(),
            mode,
            animated,
            anim_step,
            music_playing: false,
            music_title: String::new(),
            view_label: "Writing".to_string(),
            book_title: "My Life Story".to_string(),
            note_title: "Chapter 01".to_string(),
            words: 120,
            start_epoch_s: 1700000000,
        }
    }

    #[test]
    fn formats_all_three_privacy_modes_and_animation() {
        assert_eq!(
            format_activity_texts(&sample(RpcMode::Minimal, false, 2)),
            ("Using Noteva".to_string(), "Offline notes & books".to_string())
        );
        assert_eq!(
            format_activity_texts(&sample(RpcMode::Book, true, 3)),
            ("My Life Story".to_string(), "Writing...".to_string())
        );
        assert_eq!(
            format_activity_texts(&sample(RpcMode::Full, true, 2)),
            ("Writing.. · My Life Story".to_string(), "Chapter 01 (120 words)".to_string())
        );
        let mut with_music = sample(RpcMode::Book, true, 1);
        with_music.music_playing = true;
        with_music.music_title = "Time".to_string();
        assert!(format_activity_texts(&with_music).1.contains("Listening") || format_activity_texts(&with_music).1.contains("Time"));
        assert_eq!(effective_client_id(""), DEFAULT_DISCORD_CLIENT_ID);
    }

    #[test]
    fn builds_valid_discord_activity_payload() {
        let j = build_activity_json(&sample(RpcMode::Book, true, 1), 42, 7);
        let v: serde_json::Value = serde_json::from_str(&j).expect("json");
        assert_eq!(v["cmd"], "SET_ACTIVITY");
        assert_eq!(v["args"]["pid"], 42);
        assert_eq!(v["args"]["activity"]["details"], "My Life Story");
        assert_eq!(v["args"]["activity"]["state"], "Writing.");
        assert_eq!(v["args"]["activity"]["assets"]["large_image"], "noteva");
        assert_eq!(DEFAULT_DISCORD_CLIENT_ID, "1584272683422716051");
    }

    #[test]
    fn builds_clear_payload_and_joins_shutdown() {
        let j = build_clear_json(99, 12);
        let v: serde_json::Value = serde_json::from_str(&j).expect("clear json");
        assert_eq!(v["cmd"], "SET_ACTIVITY");
        assert_eq!(v["args"]["pid"], 99);
        assert!(v["args"].get("activity").is_none());

        let mut rpc = DiscordRpc::new();
        rpc.clear();
        rpc.shutdown();
        assert!(rpc.worker.is_none());
    }
}
