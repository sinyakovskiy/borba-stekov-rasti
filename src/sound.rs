//! Звуковая логика «Дел» без AppKit: события → встроенные WAV-ресурсы.
//! WAV-файлы синтезированы скриптом `scripts/make_sounds.py` и вшиты в бинарник
//! (`include_bytes!`), поэтому звук работает офлайн и без внешних файлов.

use crate::logic::Data;

pub const ADD_WAV: &[u8] = include_bytes!("../sounds/add.wav");
pub const COMPLETE_WAV: &[u8] = include_bytes!("../sounds/complete.wav");
pub const REACTIVATE_WAV: &[u8] = include_bytes!("../sounds/reactivate.wav");
pub const DELETE_WAV: &[u8] = include_bytes!("../sounds/delete.wav");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEvent {
    Added,
    Completed,
    Reactivated,
    Deleted,
}

impl SoundEvent {
    pub const ALL: [SoundEvent; 4] = [
        SoundEvent::Added,
        SoundEvent::Completed,
        SoundEvent::Reactivated,
        SoundEvent::Deleted,
    ];

    /// Имя ресурса и его байты.
    pub fn asset(self) -> (&'static str, &'static [u8]) {
        match self {
            SoundEvent::Added => ("add", ADD_WAV),
            SoundEvent::Completed => ("complete", COMPLETE_WAV),
            SoundEvent::Reactivated => ("reactivate", REACTIVATE_WAV),
            SoundEvent::Deleted => ("delete", DELETE_WAV),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SoundEvent::Added => "задача добавлена",
            SoundEvent::Completed => "задача выполнена",
            SoundEvent::Reactivated => "задача возвращена в активные",
            SoundEvent::Deleted => "задача удалена",
        }
    }
}

/// Тумблер «Звуки»: при выключенном состоянии ни одно событие не звучит.
pub fn should_play(enabled: bool, _event: SoundEvent) -> bool {
    enabled
}

/// Та же проверка, но от данных приложения.
pub fn play_for(data: &Data, event: SoundEvent) -> bool {
    should_play(data.sound_enabled, event)
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Длительность PCM WAV (44-байтный заголовок) в миллисекундах.
pub fn wav_duration_ms(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let channels = u16_at(bytes, 22)? as f64;
    let rate = u32_at(bytes, 24)? as f64;
    let bits = u16_at(bytes, 34)? as f64;
    let data_len = u32_at(bytes, 40)? as f64;
    if channels == 0.0 || rate == 0.0 || bits == 0.0 {
        return None;
    }
    Some(data_len / (rate * channels * bits / 8.0) * 1000.0)
}

/// Пиковая амплитуда 16-битного PCM (доля от полной шкалы, 0..1).
pub fn wav_peak(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 44 {
        return None;
    }
    let data = &bytes[44..];
    let peak = data
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
        .max()?;
    Some(peak as f64 / 32767.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::Data;

    #[test]
    fn four_events_have_distinct_embedded_assets() {
        let mut names = Vec::new();
        for e in SoundEvent::ALL {
            let (name, bytes) = e.asset();
            names.push(name);
            assert!(!bytes.is_empty());
            assert!(wav_duration_ms(bytes).is_some(), "{name} — валидный WAV");
        }
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 4);
        assert_ne!(ADD_WAV.as_ptr(), COMPLETE_WAV.as_ptr());
    }

    #[test]
    fn sounds_are_short_soft_and_without_clipping() {
        for e in SoundEvent::ALL {
            let (name, bytes) = e.asset();
            let ms = wav_duration_ms(bytes).unwrap();
            assert!((60.0..=250.0).contains(&ms), "{name}: {ms} мс вне 60–250");
            let peak = wav_peak(bytes).unwrap();
            assert!(peak > 0.1, "{name} слишком тихий: {peak}");
            assert!(peak < 0.5, "{name} слишком громкий/клиппинг: {peak}");
            let last = i16::from_le_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]]);
            assert_eq!(last, 0, "{name} должен заканчиваться точным нулём");
            let first = i16::from_le_bytes([bytes[44], bytes[45]]);
            assert!(first.abs() < 500, "{name} начинается без щелчка: {first}");
        }
    }

    #[test]
    fn wav_format_is_pcm_mono_44k_16bit() {
        for e in SoundEvent::ALL {
            let (_, b) = e.asset();
            assert_eq!(u16_at(b, 20).unwrap(), 1, "PCM");
            assert_eq!(u16_at(b, 22).unwrap(), 1, "mono");
            assert_eq!(u32_at(b, 24).unwrap(), 44100);
            assert_eq!(u16_at(b, 34).unwrap(), 16);
        }
    }

    #[test]
    fn toggle_gates_all_events() {
        let mut d = Data::default();
        assert!(d.sound_enabled);
        for e in SoundEvent::ALL {
            assert!(play_for(&d, e));
            assert!(should_play(true, e));
            assert!(!should_play(false, e));
        }
        d.sound_enabled = false;
        for e in SoundEvent::ALL {
            assert!(!play_for(&d, e));
        }
    }
}
