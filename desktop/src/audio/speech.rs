// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Decodes a cached song into 16 kHz mono WAV pieces small enough for a speech-to-text request.

use std::path::Path;

use rodio::Source;

use crate::audio::decode::open_analysis_source;

pub const SPEECH_RATE: u32 = 16_000;
const RATE: usize = SPEECH_RATE as usize;
/// One piece stays well below the 20 MB request limit once base64-encoded.
const MAX_PIECE_SAMPLES: usize = RATE * 300;
/// A long song is cut at the quietest moment in the last part of the piece, not mid-word.
const CUT_SEARCH_SAMPLES: usize = RATE * 15;
const CUT_WINDOW: usize = RATE / 4;

pub struct SpeechReader {
    source: Box<dyn Source<Item = f32> + Send>,
    channels: usize,
    /// Output samples per input frame.
    step: f64,
    phase: f64,
    sum: f32,
    frames: u32,
    pending: Vec<i16>,
    taken: usize,
    ended: bool,
}

pub struct SpeechPiece {
    pub start_secs: f64,
    pub samples: Vec<i16>,
}

impl SpeechReader {
    pub fn open(path: &Path) -> Option<Self> {
        Some(Self::from_source(open_analysis_source(path, 0.0)?))
    }

    fn from_source(source: Box<dyn Source<Item = f32> + Send>) -> Self {
        let channels = usize::from(source.channels().get()).max(1);
        let step = f64::from(SPEECH_RATE) / f64::from(source.sample_rate().get());
        Self {
            source,
            channels,
            step,
            phase: 0.0,
            sum: 0.0,
            frames: 0,
            pending: Vec::new(),
            taken: 0,
            ended: false,
        }
    }

    /// Seconds of audio handed out so far.
    pub fn decoded_secs(&self) -> f64 {
        self.taken as f64 / f64::from(SPEECH_RATE)
    }

    pub fn next_piece(&mut self) -> Option<SpeechPiece> {
        while !self.ended && self.pending.len() < MAX_PIECE_SAMPLES {
            self.read_frame();
        }
        if self.pending.is_empty() {
            return None;
        }
        let cut = if self.ended {
            self.pending.len()
        } else {
            quietest_cut(&self.pending)
        };
        let rest = self.pending.split_off(cut);
        let samples = std::mem::replace(&mut self.pending, rest);
        let start_secs = self.decoded_secs();
        self.taken += samples.len();
        Some(SpeechPiece {
            start_secs,
            samples,
        })
    }

    /// Averages input frames into each output sample, which also filters out the high end.
    fn read_frame(&mut self) {
        let mut mono = 0.0;
        for _ in 0..self.channels {
            let Some(sample) = self.source.next() else {
                self.ended = true;
                return;
            };
            mono += sample;
        }
        self.sum += mono / self.channels as f32;
        self.frames += 1;
        self.phase += self.step;
        if self.phase < 1.0 {
            return;
        }
        let value = (self.sum / self.frames as f32).clamp(-1.0, 1.0);
        while self.phase >= 1.0 {
            self.pending.push((value * f32::from(i16::MAX)) as i16);
            self.phase -= 1.0;
        }
        self.sum = 0.0;
        self.frames = 0;
    }
}

fn quietest_cut(samples: &[i16]) -> usize {
    let from = samples.len().saturating_sub(CUT_SEARCH_SAMPLES);
    let energy = |window: &[i16]| -> u64 {
        window
            .iter()
            .map(|&s| u64::from(s.unsigned_abs()).pow(2))
            .sum()
    };
    samples[from..]
        .as_chunks::<CUT_WINDOW>()
        .0
        .iter()
        .enumerate()
        .min_by_key(|(_, window)| energy(window.as_slice()))
        .map_or(samples.len(), |(i, _)| {
            from + i * CUT_WINDOW + CUT_WINDOW / 2
        })
}

/// Wraps 16 kHz mono samples in a WAV header.
pub fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SPEECH_RATE.to_le_bytes());
    out.extend_from_slice(&(SPEECH_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;

    use super::*;

    fn stereo(secs: usize, quiet_at: Option<f64>) -> SpeechReader {
        let samples: Vec<f32> = (0..44_100 * secs)
            .flat_map(|i| {
                let t = i as f64 / 44_100.0;
                let on = quiet_at.is_none_or(|q| (t - q).abs() > 0.5);
                let v = if on {
                    (t * 440.0 * std::f64::consts::TAU).sin() * 0.5
                } else {
                    0.0
                };
                [v as f32, v as f32]
            })
            .collect();
        let (channels, rate) = (NonZero::new(2).unwrap(), NonZero::new(44_100).unwrap());
        SpeechReader::from_source(Box::new(rodio::buffer::SamplesBuffer::new(
            channels, rate, samples,
        )))
    }

    #[test]
    fn decoding_keeps_the_song_length_and_level() {
        let mut reader = stereo(3, None);
        let piece = reader.next_piece().unwrap();
        assert_eq!(piece.start_secs, 0.0);
        assert!((piece.samples.len() as i64 - 48_000).abs() <= 1);
        let peak = piece
            .samples
            .iter()
            .map(|s| s.unsigned_abs())
            .max()
            .unwrap();
        assert!((15_000..17_000).contains(&peak), "{peak}");
        assert!(reader.next_piece().is_none());
        assert!((reader.decoded_secs() - 3.0).abs() < 0.01);
    }

    #[test]
    fn long_songs_are_cut_in_a_quiet_moment_without_losing_time() {
        let mut reader = stereo(310, Some(292.0));
        let first = reader.next_piece().unwrap();
        let second = reader.next_piece().unwrap();
        assert!(
            (second.start_secs - 292.0).abs() < 0.6,
            "{}",
            second.start_secs
        );
        let total = first.samples.len() + second.samples.len();
        assert!((total as f64 / 16_000.0 - 310.0).abs() < 0.01);
        assert!(reader.next_piece().is_none());
    }

    #[test]
    fn wav_header_describes_the_data() {
        let wav = wav_bytes(&[1, -1, 300]);
        assert_eq!(wav.len(), 50);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[24..28], &16_000u32.to_le_bytes());
        assert_eq!(&wav[40..44], &6u32.to_le_bytes());
        assert_eq!(&wav[46..48], &(-1i16).to_le_bytes());
    }
}
