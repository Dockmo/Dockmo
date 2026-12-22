//! Windows: now playing and controls through the system media session
//! (the same one the volume flyout shows), and exact master volume through
//! the default output device's endpoint volume.

use crate::media::{pick_and_remember, MediaCmd, NowPlaying, PlayState, Volume};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

fn session() -> Option<Session> {
    let mgr = Manager::RequestAsync().ok()?.join().ok()?;
    // Windows' "current" session can be a paused music app while a browser
    // plays, so look at all of them, current first.
    let mut all: Vec<Session> = mgr.GetCurrentSession().ok().into_iter().collect();
    if let Ok(list) = mgr.GetSessions() {
        all.extend(list);
    }
    let states: Vec<_> = all
        .iter()
        .map(|s| {
            let id = s.SourceAppUserModelId().map(|h| h.to_string());
            let state = match s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) {
                Ok(Status::Playing) => PlayState::Playing,
                Ok(Status::Paused) => PlayState::Paused,
                _ => PlayState::Other,
            };
            (id.unwrap_or_default(), state)
        })
        .collect();
    let i = pick_and_remember(&states)
        .and_then(|id| {
            // One browser can own several sessions: prefer its playing one.
            let find = |want| states.iter().position(|(s, st)| *s == id && *st == want);
            find(PlayState::Playing).or_else(|| find(PlayState::Paused))
        })
        .unwrap_or(0);
    all.into_iter().nth(i)
}

pub fn now_playing() -> Option<NowPlaying> {
    let s = session()?;
    let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let info = s.GetPlaybackInfo().ok()?;
    let playing = info.PlaybackStatus().ok() == Some(Status::Playing);
    let tl = s.GetTimelineProperties().ok();
    // TimeSpan is in 100 ns units.
    let secs = |d: windows::Foundation::TimeSpan| d.Duration as f64 / 1e7;
    let (position_s, duration_s) = match tl {
        Some(t) => {
            let end = t.EndTime().ok().map(secs).filter(|d| *d > 0.0);
            (t.Position().ok().map(secs), end)
        }
        None => (None, None),
    };
    Some(NowPlaying {
        title: props.Title().map(|h| h.to_string()).unwrap_or_default(),
        artist: props.Artist().map(|h| h.to_string()).unwrap_or_default(),
        album: props
            .AlbumTitle()
            .map(|h| h.to_string())
            .unwrap_or_default(),
        app: s
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default(),
        playing,
        position_s,
        duration_s,
    })
}

pub fn command(cmd: MediaCmd) -> Result<(), String> {
    let s = session().ok_or("no media session")?;
    let op = match cmd {
        MediaCmd::PlayPause => s.TryTogglePlayPauseAsync(),
        MediaCmd::Next => s.TrySkipNextAsync(),
        MediaCmd::Prev => s.TrySkipPreviousAsync(),
    };
    match op.and_then(|o| o.join()) {
        Ok(true) => Ok(()),
        _ => Err("media session refused".into()),
    }
}

fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        // Already initialised on this thread is fine (S_FALSE / RPC_E_CHANGED_MODE).
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

pub fn volume() -> Option<Volume> {
    let ep = endpoint()?;
    unsafe {
        let level = ep.GetMasterVolumeLevelScalar().ok()?;
        let muted = ep.GetMute().ok()?.as_bool();
        Some(Volume {
            level: (level * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
            exact: true,
        })
    }
}

pub fn set_volume(level: u8) -> Result<(), String> {
    let ep = endpoint().ok_or("no audio device")?;
    unsafe {
        ep.SetMasterVolumeLevelScalar(level as f32 / 100.0, std::ptr::null())
            .map_err(|e| e.to_string())
    }
}

pub fn toggle_mute() -> Result<(), String> {
    let ep = endpoint().ok_or("no audio device")?;
    unsafe {
        let m = ep.GetMute().map_err(|e| e.to_string())?.as_bool();
        ep.SetMute(!m, std::ptr::null()).map_err(|e| e.to_string())
    }
}
