use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

#[derive(Debug, Clone, Default)]
pub struct MediaSnapshot {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCmd {
    TogglePlayPause,
    Next,
    Prev,
}

pub struct SmtcReader {
    cmd_tx: Sender<MediaCmd>,
    pub state_rx: Receiver<MediaSnapshot>,
}

impl SmtcReader {
    pub fn start() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<MediaCmd>();
        let (state_tx, state_rx) = mpsc::channel::<MediaSnapshot>();

        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.get().ok());
            let mut last_sig = String::new();

            loop {
                while let Ok(cmd) = cmd_rx.try_recv() {
                    if let Some(ref m) = mgr {
                        if let Some(s) = pick_session(m) {
                            match cmd {
                                MediaCmd::TogglePlayPause => {
                                    let _ = s.TryTogglePlayPauseAsync().and_then(|op| op.get());
                                }
                                MediaCmd::Next => {
                                    let _ = s.TrySkipNextAsync().and_then(|op| op.get());
                                }
                                MediaCmd::Prev => {
                                    let _ = s.TrySkipPreviousAsync().and_then(|op| op.get());
                                }
                            }
                        }
                    }
                }

                let snap = mgr.as_ref().map(read_snapshot).unwrap_or_default();
                let sig = format!("{}|{}|{}|{}|{}", snap.active, snap.playing, snap.app, snap.title, snap.artist);
                if sig != last_sig {
                    last_sig = sig;
                    if state_tx.send(snap).is_err() {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(850));
            }

            unsafe {
                CoUninitialize();
            }
        });

        Self { cmd_tx, state_rx }
    }

    pub fn send(&self, cmd: MediaCmd) {
        let _ = self.cmd_tx.send(cmd);
    }
}

fn pick_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    // Prefer any currently playing media session before falling back to the system default.
    if let Ok(sessions) = mgr.GetSessions() {
        let count = sessions.Size().unwrap_or(0);
        for i in 0..count {
            if let Ok(s) = sessions.GetAt(i) {
                let is_playing = s
                    .GetPlaybackInfo()
                    .and_then(|pi| pi.PlaybackStatus())
                    .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                    .unwrap_or(false);
                if is_playing {
                    return Some(s);
                }
            }
        }
    }
    mgr.GetCurrentSession().ok()
}

fn read_snapshot(mgr: &GlobalSystemMediaTransportControlsSessionManager) -> MediaSnapshot {
    let Some(s) = pick_session(mgr) else {
        return MediaSnapshot::default();
    };
    let app_raw = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
    let app = app_raw
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&app_raw)
        .trim_end_matches(".exe")
        .to_string();
    let playing = s
        .GetPlaybackInfo()
        .and_then(|pi| pi.PlaybackStatus())
        .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    let props = s.TryGetMediaPropertiesAsync().ok().and_then(|op| op.get().ok());
    let title = props
        .as_ref()
        .and_then(|p| p.Title().ok())
        .map(|h| h.to_string())
        .unwrap_or_default();
    let artist = props
        .as_ref()
        .and_then(|p| p.Artist().ok())
        .map(|h| h.to_string())
        .unwrap_or_default();
    let active = !title.is_empty() || playing;
    MediaSnapshot {
        app,
        title,
        artist,
        playing,
        active,
    }
}
