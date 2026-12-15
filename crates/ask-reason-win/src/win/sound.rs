//! Notification sound playback through Win32 `PlaySoundW`.
//!
//! Window display uses asynchronous playback (`SND_ASYNC | SND_NODEFAULT`) so the window opens immediately and any
//! missing or broken custom `.wav` file falls back silently without triggering the Windows default beep.
//! `ask-reason sound test` uses synchronous playback (`SND_SYNC | SND_NODEFAULT`) so audio finishes before the CLI
//! exits.

use std::path::Path;

use ask_reason_core::request::Request;
use ask_reason_core::sound::{self, ENV_SOUND, Sound};
use windows::Win32::Media::Audio::{
    PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT, SND_SYNC,
};
use windows::core::PCWSTR;

/// Resolves the notification sound for `req` (request override -> `ASK_REASON_SOUND` ->
/// `%LOCALAPPDATA%\ask-reason\settings.json` -> `crystal-ask`) and plays it asynchronously.
pub fn play_for_window(req: &Request) {
    let env_val = std::env::var(ENV_SOUND).ok();
    let settings_val = sound::settings_path(true, &|k| std::env::var(k).ok())
        .map(|p| sound::load_settings(&p))
        .and_then(|loaded| loaded.setting.map(|s| s.as_str().to_owned()));
    let effective = sound::resolve_effective(
        req.sound.as_deref(),
        env_val.as_deref(),
        settings_val.as_deref(),
    );
    play_async(&effective);
}

/// Plays `sound` asynchronously without blocking or erroring. Missing or corrupt files fall back silently.
pub fn play_async(sound: &Sound) {
    match sound {
        Sound::Off => {}
        Sound::Preset(preset) => {
            let wav = crate::sounds::bytes(*preset);
            // SAFETY: `wav` is `'static` embedded WAV data that stays valid for the lifetime of the process while
            // `SND_ASYNC` plays from memory. `PlaySoundW` with `SND_MEMORY` treats `pszSound` as a byte pointer to the
            // RIFF/WAVE image.
            unsafe {
                let _ = PlaySoundW(
                    PCWSTR(wav.as_ptr().cast::<u16>()),
                    None,
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                );
            }
        }
        Sound::File(path) => {
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives across the `PlaySoundW` call. `SND_NODEFAULT`
            // ensures a missing or invalid file returns false without playing the OS default beep.
            unsafe {
                let _ = PlaySoundW(
                    PCWSTR(wide.as_ptr()),
                    None,
                    SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
                );
            }
        }
    }
}

/// Plays `sound` synchronously so playback finishes before the process exits (used by `ask-reason sound test`).
pub fn play_sync(sound: &Sound) -> Result<(), String> {
    match sound {
        Sound::Off => Ok(()),
        Sound::Preset(preset) => {
            let wav = crate::sounds::bytes(*preset);
            // SAFETY: `wav` is `'static` embedded WAV data; `PlaySoundW` reads it synchronously before returning.
            let ok = unsafe {
                PlaySoundW(
                    PCWSTR(wav.as_ptr().cast::<u16>()),
                    None,
                    SND_MEMORY | SND_SYNC | SND_NODEFAULT,
                )
            };
            if ok.as_bool() {
                Ok(())
            } else {
                Err(format!(
                    "could not play preset {:?} (check the Windows audio device)",
                    preset.name()
                ))
            }
        }
        Sound::File(path) => {
            if !Path::new(path).is_file() {
                return Err(format!("WAV file not found: {path}"));
            }
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives across the synchronous `PlaySoundW` call.
            let ok = unsafe {
                PlaySoundW(
                    PCWSTR(wide.as_ptr()),
                    None,
                    SND_FILENAME | SND_SYNC | SND_NODEFAULT,
                )
            };
            if ok.as_bool() {
                Ok(())
            } else {
                Err(format!("could not play WAV file: {path}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_async_silently_handles_off_missing_and_corrupt_files() {
        play_async(&Sound::Off);
        play_async(&Sound::File(
            r"C:\nonexistent-ask-reason-dir\missing.wav".to_owned(),
        ));
        let corrupt = std::env::temp_dir().join(format!(
            "ask-reason-corrupt-{}.wav",
            ask_reason_core::log::random_u64()
        ));
        std::fs::write(&corrupt, b"not a wav file").unwrap();
        let path = corrupt.display().to_string();
        play_async(&Sound::File(path.clone()));
        assert!(play_sync(&Sound::File(path)).is_err());
        let _ = std::fs::remove_file(&corrupt);
    }

    #[test]
    fn play_sync_reports_missing_file() {
        let err = play_sync(&Sound::File(
            r"C:\nonexistent-ask-reason-dir\missing.wav".to_owned(),
        ))
        .unwrap_err();
        assert!(err.contains("not found"), "{err}");
    }
}
