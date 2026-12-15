//! Embedded notification sound assets (44.1 kHz, 16-bit PCM mono WAVs, shared with op-reason).

use ask_reason_core::sound::Preset;

const CRYSTAL_ASK: &[u8] = include_bytes!("../assets/sounds/crystal-ask.wav");
const CRYSTAL_OP: &[u8] = include_bytes!("../assets/sounds/crystal-op.wav");
const MARIMBA_ASK: &[u8] = include_bytes!("../assets/sounds/marimba-ask.wav");
const MARIMBA_OP: &[u8] = include_bytes!("../assets/sounds/marimba-op.wav");
const SYNTH_ASK: &[u8] = include_bytes!("../assets/sounds/synth-ask.wav");
const SYNTH_OP: &[u8] = include_bytes!("../assets/sounds/synth-op.wav");
const MINIMAL_ASK: &[u8] = include_bytes!("../assets/sounds/minimal-ask.wav");
const MINIMAL_OP: &[u8] = include_bytes!("../assets/sounds/minimal-op.wav");

/// Returns the embedded WAV bytes for `preset`.
pub fn bytes(preset: Preset) -> &'static [u8] {
    match preset {
        Preset::CrystalAsk => CRYSTAL_ASK,
        Preset::CrystalOp => CRYSTAL_OP,
        Preset::MarimbaAsk => MARIMBA_ASK,
        Preset::MarimbaOp => MARIMBA_OP,
        Preset::SynthAsk => SYNTH_ASK,
        Preset::SynthOp => SYNTH_OP,
        Preset::MinimalAsk => MINIMAL_ASK,
        Preset::MinimalOp => MINIMAL_OP,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_le(b: &[u8]) -> u16 {
        u16::from_le_bytes([b[0], b[1]])
    }

    fn u32_le(b: &[u8]) -> u32 {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    #[test]
    fn all_embedded_wavs_have_valid_pcm_headers_and_are_distinct() {
        let mut seen: Vec<&[u8]> = Vec::new();
        for preset in Preset::ALL {
            let wav = bytes(preset);
            assert!(
                wav.len() >= 44,
                "{}: too short ({})",
                preset.name(),
                wav.len()
            );
            assert_eq!(&wav[0..4], b"RIFF", "{}: missing RIFF", preset.name());
            assert_eq!(
                u32_le(&wav[4..8]) as usize + 8,
                wav.len(),
                "{}: RIFF chunk size mismatch",
                preset.name()
            );
            assert_eq!(&wav[8..12], b"WAVE", "{}: missing WAVE", preset.name());
            assert_eq!(&wav[12..16], b"fmt ", "{}: missing fmt", preset.name());
            assert_eq!(
                u32_le(&wav[16..20]),
                16,
                "{}: fmt chunk size",
                preset.name()
            );
            assert_eq!(u16_le(&wav[20..22]), 1, "{}: PCM format", preset.name());
            assert_eq!(u16_le(&wav[22..24]), 1, "{}: mono", preset.name());
            assert_eq!(u32_le(&wav[24..28]), 44_100, "{}: 44.1 kHz", preset.name());
            assert_eq!(u16_le(&wav[34..36]), 16, "{}: 16-bit", preset.name());
            assert_eq!(&wav[36..40], b"data", "{}: missing data", preset.name());
            let data_len = u32_le(&wav[40..44]) as usize;
            assert!(data_len > 0, "{}: empty audio data", preset.name());
            assert_eq!(
                44 + data_len,
                wav.len(),
                "{}: data chunk size mismatch",
                preset.name()
            );
            assert!(
                !seen.contains(&wav),
                "{}: duplicate WAV bytes",
                preset.name()
            );
            seen.push(wav);
        }
    }
}
