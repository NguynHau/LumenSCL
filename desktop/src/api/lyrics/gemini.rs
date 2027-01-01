// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in AI lyrics: Google Gemini listens to the cached song and returns every sung word with its
//! start and end time. Runs only when the user asks for it, with the user's own API key.
//!
//! When plain lyrics are already known, their wording is kept and only the timing comes from the
//! transcript.

use std::path::PathBuf;
use std::time::Duration;

use reqwest::header::{HeaderValue, CONTENT_TYPE, USER_AGENT};
use reqwest::{Client, StatusCode};
use serde_json::Value;

use super::{LyricLine, LyricWord, SyncPrecision, TrackLyrics, LYRICS_USER_AGENT};
use crate::audio::speech::{wav_bytes, SpeechPiece, SpeechReader};

pub const GEMINI_KEY_PAGE: &str = "https://aistudio.google.com/apikey";
pub const GEMINI_SOURCE: &str = "Gemini";

const ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
const MODEL: &str = "gemini-transcribe-1";
const MAX_SONG_SECS: f64 = 30.0 * 60.0;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
/// How long to wait for the playing song to finish downloading.
const AUDIO_WAIT_SECS: u32 = 90;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(12)];

const LINE_GAP_SECS: f64 = 1.0;
const SENTENCE_GAP_SECS: f64 = 0.15;
const MAX_LINE_CHARS: usize = 44;
const MAX_LINE_SECS: f64 = 9.0;
const MAX_WORD_SECS: f64 = 8.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiLyricsError {
    /// The song is not fully downloaded yet.
    NoAudio,
    /// Only a preview of the song is available.
    PreviewOnly,
    TooLong,
    BadKey,
    Denied,
    Quota,
    Unavailable,
    Network,
    NoVocals,
    Rejected(String),
}

pub struct AiLyricsRequest {
    pub api_key: String,
    pub audio_cache_dir: PathBuf,
    pub track_id: u64,
    pub duration_secs: f64,
    /// Known lyrics without timing.
    pub plain: Option<String>,
}

/// Accepts a pasted API key, or `None` when it cannot be one.
pub fn normalize_gemini_key(raw: &str) -> Option<String> {
    let key = raw.trim().trim_matches(['"', '\'']).trim();
    let valid = (16..=256).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic());
    valid.then(|| key.to_string())
}

pub async fn create_ai_lyrics(
    http: &Client,
    req: AiLyricsRequest,
) -> Result<TrackLyrics, AiLyricsError> {
    if req.duration_secs > MAX_SONG_SECS {
        return Err(AiLyricsError::TooLong);
    }
    let path = wait_for_audio(&req).await?;
    let mut reader = blocking(move || SpeechReader::open(&path))
        .await?
        .ok_or(AiLyricsError::NoAudio)?;
    let mut words = Vec::new();
    loop {
        let (next, piece) = blocking(move || {
            let piece = reader.next_piece();
            (reader, piece)
        })
        .await?;
        reader = next;
        let Some(piece) = piece else { break };
        if reader.decoded_secs() > MAX_SONG_SECS {
            return Err(AiLyricsError::TooLong);
        }
        // A preview is a single short piece, so nothing is sent for it.
        if piece.start_secs == 0.0 && is_preview(reader.decoded_secs(), req.duration_secs) {
            return Err(AiLyricsError::PreviewOnly);
        }
        let start = piece.start_secs;
        let body = blocking(move || request_body(&piece)).await?;
        let reply = send(http, &req.api_key, body).await?;
        words.extend(parse_words(&reply, start)?);
    }
    let lines = req
        .plain
        .as_deref()
        .and_then(|plain| align_plain(plain, &words))
        .unwrap_or_else(|| lines_from_words(words));
    if lines.is_empty() {
        return Err(AiLyricsError::NoVocals);
    }
    Ok(TrackLyrics {
        track_id: req.track_id,
        synced: lines,
        plain: None,
        instrumental: false,
        source: Some(GEMINI_SOURCE.to_string()),
        precision: SyncPrecision::Word,
    })
}

fn is_preview(decoded_secs: f64, song_secs: f64) -> bool {
    decoded_secs < 60.0 && decoded_secs < song_secs * 0.85
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AiLyricsError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| AiLyricsError::NoAudio)
}

async fn wait_for_audio(req: &AiLyricsRequest) -> Result<PathBuf, AiLyricsError> {
    for _ in 0..AUDIO_WAIT_SECS {
        let (dir, id) = (req.audio_cache_dir.clone(), req.track_id);
        let found =
            blocking(move || crate::audio::cache::AudioCache::new(dir).resolve_valid_cached(id))
                .await?;
        if let Some(path) = found {
            return Ok(path);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(AiLyricsError::NoAudio)
}

fn request_body(piece: &SpeechPiece) -> String {
    let audio = crate::platform::secrets::encode_base64(&wav_bytes(&piece.samples));
    // Assembled by hand so the audio is never copied into a JSON tree.
    [
        r#"{"model":""#,
        MODEL,
        r#"","store":false,"input":[{"type":"audio","mime_type":"audio/wav","data":""#,
        &audio,
        r#""}],"generation_config":{"transcription_config":{"mode":"#,
        r#"{"type":"verbatim","timestamp_granularities":["word"]}}}}"#,
    ]
    .concat()
}

async fn send(http: &Client, api_key: &str, body: String) -> Result<Value, AiLyricsError> {
    let mut key = HeaderValue::from_str(api_key).map_err(|_| AiLyricsError::BadKey)?;
    key.set_sensitive(true);
    let mut delays = RETRY_DELAYS.iter();
    loop {
        let sent = http
            .post(ENDPOINT)
            .header("x-goog-api-key", key.clone())
            .header(CONTENT_TYPE, "application/json")
            .header(USER_AGENT, LYRICS_USER_AGENT)
            .body(body.clone())
            .send()
            .await;
        let (error, retry) = match sent {
            Ok(mut resp) => {
                let status = resp.status();
                let mut raw = Vec::new();
                while let Some(chunk) = resp.chunk().await.map_err(|_| AiLyricsError::Network)? {
                    if raw.len() + chunk.len() > MAX_RESPONSE_BYTES {
                        return Err(AiLyricsError::Rejected("response too large".into()));
                    }
                    raw.extend_from_slice(&chunk);
                }
                let json = unwrap_single(serde_json::from_slice(&raw).unwrap_or(Value::Null));
                if status.is_success() {
                    return Ok(json);
                }
                let retry = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
                (error_from(status, &json), retry)
            }
            Err(e) => (AiLyricsError::Network, e.is_connect()),
        };
        match delays.next() {
            Some(delay) if retry => tokio::time::sleep(*delay).await,
            _ => return Err(error),
        }
    }
}

/// Some error replies arrive as `[{"error": …}]`.
fn unwrap_single(reply: Value) -> Value {
    match reply {
        Value::Array(mut items) if items.len() == 1 => items.remove(0),
        other => other,
    }
}

fn error_from(status: StatusCode, body: &Value) -> AiLyricsError {
    let message = body["error"]["message"].as_str().unwrap_or_default();
    let lower = message.to_lowercase();
    match status.as_u16() {
        401 => AiLyricsError::BadKey,
        400 if lower.contains("api key") || lower.contains("api_key") => AiLyricsError::BadKey,
        403 => AiLyricsError::Denied,
        402 | 429 => AiLyricsError::Quota,
        500..=599 => AiLyricsError::Unavailable,
        code => {
            let text: String = message.chars().take(160).collect();
            AiLyricsError::Rejected(format!("HTTP {code} {text}").trim().to_string())
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct TimedWord {
    start: f64,
    end: f64,
    text: String,
    space_after: bool,
    break_after: bool,
}

fn seconds(value: &Value) -> Option<f64> {
    let secs = match value {
        Value::String(s) => s.trim().trim_end_matches('s').parse::<f64>().ok()?,
        other => other.as_f64()?,
    };
    (secs.is_finite() && secs >= 0.0).then_some(secs)
}

/// Reads the word timings of one piece and moves them to song time.
fn parse_words(reply: &Value, offset_secs: f64) -> Result<Vec<TimedWord>, AiLyricsError> {
    if let Some(status) = reply["status"].as_str() {
        if status != "completed" {
            return Err(AiLyricsError::Rejected(format!("status: {status}")));
        }
    }
    let Some(steps) = reply["steps"].as_array() else {
        return Err(AiLyricsError::Rejected("unreadable response".into()));
    };
    let mut out: Vec<TimedWord> = Vec::new();
    let contents = steps
        .iter()
        .filter_map(|step| step["content"].as_array())
        .flatten();
    for content in contents {
        let full = content["text"].as_str().unwrap_or_default();
        let Some(annotations) = content["annotations"].as_array() else {
            continue;
        };
        let infos: Vec<&Value> = annotations
            .iter()
            .filter(|a| a["type"].as_str() == Some("word_info"))
            .collect();
        for (i, info) in infos.iter().enumerate() {
            let Some(start) = seconds(&info["start_offset"]) else {
                continue;
            };
            let end = seconds(&info["end_offset"]).unwrap_or(start + 0.3);
            // The slice up to the next word also holds the punctuation and spacing after it.
            let from = info["start_index"].as_u64().map(|v| v as usize);
            let to = match infos.get(i + 1) {
                Some(next) => next["start_index"].as_u64().map(|v| v as usize),
                None => Some(full.len()),
            };
            let slice = from
                .zip(to)
                .and_then(|(a, b)| full.get(a..b))
                .filter(|s| !s.trim().is_empty());
            let own = info["text"].as_str().unwrap_or_default();
            let raw = slice.unwrap_or(own);
            let text = raw.trim();
            if text.is_empty() || !text.chars().any(char::is_alphanumeric) || is_sound_tag(text) {
                continue;
            }
            out.push(TimedWord {
                start: start + offset_secs,
                end: end.max(start) + offset_secs,
                text: text.to_string(),
                space_after: match slice {
                    Some(s) => s.ends_with(char::is_whitespace),
                    None => !text.chars().last().is_some_and(is_cjk),
                },
                break_after: raw.ends_with(['\n', '\r']),
            });
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(out)
}

/// `[music]`, `(applause)` and similar notes are not sung.
fn is_sound_tag(text: &str) -> bool {
    (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')'))
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// Display width in characters; ideographs count twice.
fn width(words: &[TimedWord]) -> usize {
    words
        .iter()
        .map(|w| {
            let chars: usize = w.text.chars().map(|c| 1 + usize::from(is_cjk(c))).sum();
            chars + usize::from(w.space_after)
        })
        .sum()
}

fn gap_after(words: &[TimedWord], i: usize) -> f64 {
    words
        .get(i + 1)
        .map_or(0.0, |next| next.start - words[i].end)
}

fn lines_from_words(words: Vec<TimedWord>) -> Vec<LyricLine> {
    let mut groups: Vec<Vec<TimedWord>> = Vec::new();
    let mut current: Vec<TimedWord> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let gap = gap_after(&words, i);
        let sentence = word.text.ends_with(['.', '?', '!', '…', '。', '？', '！']);
        let ends =
            word.break_after || gap >= LINE_GAP_SECS || (sentence && gap >= SENTENCE_GAP_SECS);
        current.push(word.clone());
        if ends {
            groups.push(std::mem::take(&mut current));
        }
    }
    groups.push(current);
    let mut short = Vec::new();
    for group in groups {
        split_long(group, &mut short);
    }
    build_lines(short)
}

/// Splits an overlong group where the singer pauses, preferring the middle.
fn split_long(mut group: Vec<TimedWord>, out: &mut Vec<Vec<TimedWord>>) {
    if group.is_empty() {
        return;
    }
    let secs = group[group.len() - 1].end - group[0].start;
    if group.len() < 4 || (width(&group) <= MAX_LINE_CHARS && secs <= MAX_LINE_SECS) {
        out.push(group);
        return;
    }
    let n = group.len() as f64;
    let score = |i: usize| {
        let pause = gap_after(&group, i).clamp(0.0, 1.0) * 2.0;
        let comma = group[i].text.ends_with([',', ';', ':', '，', '、', '-']);
        let off_center = ((i + 1) as f64 / n - 0.5).abs();
        pause + if comma { 0.6 } else { 0.0 } - off_center
    };
    let cut = (1..group.len() - 2)
        .max_by(|&a, &b| score(a).total_cmp(&score(b)))
        .unwrap_or(group.len() / 2);
    let tail = group.split_off(cut + 1);
    split_long(group, out);
    split_long(tail, out);
}

fn build_lines(groups: Vec<Vec<TimedWord>>) -> Vec<LyricLine> {
    let starts: Vec<f64> = groups
        .iter()
        .skip(1)
        .filter_map(|g| g.first().map(|w| w.start))
        .collect();
    let mut lines = Vec::with_capacity(groups.len());
    for (g, group) in groups.iter().enumerate() {
        let Some(first) = group.first() else { continue };
        let limit = starts.get(g).copied().unwrap_or(f64::MAX);
        let mut words = Vec::with_capacity(group.len());
        for (i, w) in group.iter().enumerate() {
            let last = i + 1 == group.len();
            let next = group.get(i + 1).map_or(limit, |n| n.start);
            let secs = (w.end.min(next) - w.start).clamp(0.05, MAX_WORD_SECS);
            let space = if w.space_after && !last { " " } else { "" };
            words.push(LyricWord {
                time_secs: w.start,
                duration_secs: secs,
                text: format!("{}{space}", w.text),
            });
        }
        let text: String = words.iter().map(|w| w.text.as_str()).collect();
        let end = words.last().map(|w| w.time_secs + w.duration_secs);
        lines.push(LyricLine {
            time_secs: first.start,
            end_secs: end,
            text,
            words,
            is_background: false,
            singer: None,
        });
    }
    lines
}

fn fold(token: &str) -> String {
    token
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `2` for the same word, `1` for a likely mishearing of it, `-1` otherwise.
fn similarity(a: &str, b: &str) -> i32 {
    if a == b {
        return 2;
    }
    let same_head = a.chars().zip(b.chars()).take_while(|(x, y)| x == y);
    let head = same_head.count();
    let (la, lb) = (a.chars().count(), b.chars().count());
    let room = la.min(lb) - head;
    let same_tail = a.chars().rev().zip(b.chars().rev()).take(room);
    let tail = same_tail.take_while(|(x, y)| x == y).count();
    if (head + tail) * 2 >= la.max(lb) {
        1
    } else {
        -1
    }
}

/// Puts the timing of the heard words onto known lyrics. `None` when the two texts differ too much
/// to belong together, for example another version or a translation.
fn align_plain(plain: &str, heard: &[TimedWord]) -> Option<Vec<LyricLine>> {
    let mut tokens: Vec<(usize, &str, String)> = Vec::new();
    for (line, text) in plain.lines().map(str::trim).enumerate() {
        if is_sound_tag(text) {
            continue;
        }
        for token in text.split_whitespace() {
            tokens.push((line, token, fold(token)));
        }
    }
    let known: Vec<usize> = (0..tokens.len())
        .filter(|&i| !tokens[i].2.is_empty())
        .collect();
    let spoken: Vec<String> = heard.iter().map(|w| fold(&w.text)).collect();
    let (n, m) = (known.len(), spoken.len());
    if n < 4 || m < 4 || n.saturating_mul(m) > 9_000_000 {
        return None;
    }

    // Global alignment; `from` remembers the best step into each cell.
    const SKIP_KNOWN: u8 = 1;
    const SKIP_HEARD: u8 = 2;
    let mut row: Vec<i32> = (0..=m as i32).map(|j| -j).collect();
    let mut from = vec![0u8; (n + 1) * (m + 1)];
    from[1..=m].fill(SKIP_HEARD);
    for i in 1..=n {
        let mut diagonal = row[0];
        row[0] = -(i as i32);
        from[i * (m + 1)] = SKIP_KNOWN;
        for j in 1..=m {
            let pair = diagonal + similarity(&tokens[known[i - 1]].2, &spoken[j - 1]);
            diagonal = row[j];
            let (up, left) = (row[j] - 1, row[j - 1] - 1);
            let best = pair.max(up).max(left);
            from[i * (m + 1) + j] = if best == pair {
                0
            } else if best == up {
                SKIP_KNOWN
            } else {
                SKIP_HEARD
            };
            row[j] = best;
        }
    }
    let mut times: Vec<Option<(f64, f64)>> = vec![None; tokens.len()];
    let (mut i, mut j, mut matched) = (n, m, 0usize);
    while i > 0 && j > 0 {
        match from[i * (m + 1) + j] {
            SKIP_KNOWN => i -= 1,
            SKIP_HEARD => j -= 1,
            _ => {
                if similarity(&tokens[known[i - 1]].2, &spoken[j - 1]) > 0 {
                    times[known[i - 1]] = Some((heard[j - 1].start, heard[j - 1].end));
                    matched += 1;
                }
                i -= 1;
                j -= 1;
            }
        }
    }
    if matched * 10 < n.max(m) * 6 {
        return None;
    }

    let lines: Vec<usize> = tokens.iter().map(|t| t.0).collect();
    let times = fill_missing_times(&times, &lines);
    let mut groups: Vec<Vec<TimedWord>> = Vec::new();
    let mut last_line = None;
    for ((line, token, _), (start, end)) in tokens.iter().zip(times) {
        if last_line != Some(*line) {
            groups.push(Vec::new());
            last_line = Some(*line);
        }
        if let Some(group) = groups.last_mut() {
            group.push(TimedWord {
                start,
                end,
                text: (*token).to_string(),
                space_after: true,
                break_after: false,
            });
        }
    }
    Some(build_lines(groups))
}

/// Gives unheard words a time between their neighbours, next to the words of their own line.
fn fill_missing_times(times: &[Option<(f64, f64)>], lines: &[usize]) -> Vec<(f64, f64)> {
    const GUESS_SECS: f64 = 0.35;
    let mut out: Vec<(f64, f64)> = times.iter().map(|t| t.unwrap_or_default()).collect();
    let mut i = 0;
    while i < times.len() {
        if times[i].is_some() {
            i += 1;
            continue;
        }
        let run_end = (i..times.len())
            .find(|&k| times[k].is_some())
            .unwrap_or(times.len());
        let count = (run_end - i) as f64;
        let before = i.checked_sub(1).map(|k| out[k].1);
        let after = times.get(run_end).copied().flatten().map(|t| t.0);
        let (from, to) = match (before, after) {
            (Some(a), Some(b)) => (a.min(b), b),
            (Some(a), None) => (a, a + GUESS_SECS * count),
            (None, Some(b)) => ((b - GUESS_SECS * count).max(0.0), b),
            (None, None) => (0.0, GUESS_SECS * count),
        };
        let step = ((to - from) / count).min(GUESS_SECS);
        for k in i..run_end {
            let with_next = lines.get(run_end) == Some(&lines[k]);
            let start = if with_next {
                to - step * (run_end - k) as f64
            } else {
                from + step * (k - i) as f64
            };
            out[k] = (start, start + step);
        }
        i = run_end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(start: f64, end: f64, text: &str) -> TimedWord {
        TimedWord {
            start,
            end,
            text: text.to_string(),
            space_after: true,
            break_after: false,
        }
    }

    fn texts(lines: &[LyricLine]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn word_timings_become_song_timed_lines_with_punctuation() {
        let full = "Em ơi, về đây. Nắng";
        let mut at = 0;
        let mut annotations = Vec::new();
        for (i, w) in ["Em", "ơi", "về", "đây", "Nắng"].iter().enumerate() {
            let start = at + full[at..].find(w).unwrap();
            at = start + w.len();
            let from = i as f64 * 0.5;
            annotations.push(serde_json::json!({
                "type": "word_info", "text": w,
                "start_offset": format!("{from:.3}s"), "end_offset": format!("{:.3}s", from + 0.3),
                "start_index": start, "end_index": at,
            }));
        }
        let reply = serde_json::json!({
            "status": "completed",
            "steps": [{"content": [{"type": "text", "text": full, "annotations": annotations}]}],
        });
        let words = parse_words(&reply, 300.0).unwrap();
        assert_eq!(words.len(), 5);
        assert_eq!(words[1].text, "ơi,");
        assert!((words[4].start - 302.0).abs() < 1e-9);
        let lines = lines_from_words(words);
        assert_eq!(texts(&lines), ["Em ơi, về đây.", "Nắng"]);
        assert_eq!(lines[0].time_secs, 300.0);
        let joined: String = lines[0].words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(joined, lines[0].text);
    }

    #[test]
    fn sound_notes_are_dropped_and_bad_replies_are_errors() {
        let reply = serde_json::json!({"status": "completed", "steps": [{"content": [{
            "text": "[music]",
            "annotations": [{"type": "word_info", "text": "[music]", "start_offset": "1s",
                "end_offset": "2s", "start_index": 0, "end_index": 7}],
        }]}]});
        assert_eq!(parse_words(&reply, 0.0), Ok(vec![]));
        assert!(lines_from_words(vec![]).is_empty());
        assert!(parse_words(&serde_json::json!({"status": "failed"}), 0.0).is_err());
        assert!(parse_words(&Value::Null, 0.0).is_err());
    }

    #[test]
    fn long_phrases_split_at_the_pause() {
        let mut words = Vec::new();
        for i in 0..14 {
            let pause = if i >= 6 { 0.4 } else { 0.0 };
            let start = f64::from(i) * 0.3 + pause;
            words.push(word(start, start + 0.28, "motmot"));
        }
        let lines = lines_from_words(words);
        assert!(lines
            .iter()
            .all(|l| l.text.chars().count() <= MAX_LINE_CHARS));
        assert_eq!(lines[0].words.len(), 6);
        assert!(lines
            .windows(2)
            .all(|p| p[0].end_secs.unwrap() <= p[1].time_secs));
    }

    #[test]
    fn known_lyrics_keep_their_wording_and_take_the_heard_timing() {
        let plain = "[Chorus]\nEm của ngày hôm qua\n\nXin em đừng quay lại";
        let heard: Vec<TimedWord> = [
            "em", "của", "ngày", "hôm", "qua", "xin", "anh", "đừng", "lại",
        ]
        .iter()
        .enumerate()
        .map(|(i, w)| word(10.0 + i as f64, 10.5 + i as f64, w))
        .collect();
        let lines = align_plain(plain, &heard).unwrap();
        assert_eq!(
            texts(&lines),
            ["Em của ngày hôm qua", "Xin em đừng quay lại"]
        );
        assert_eq!(lines[0].time_secs, 10.0);
        assert_eq!(lines[1].time_secs, 15.0);
        let starts: Vec<f64> = lines[1].words.iter().map(|w| w.time_secs).collect();
        assert!(starts.windows(2).all(|p| p[0] <= p[1]), "{starts:?}");
        assert_eq!(starts[4], 18.0);
    }

    #[test]
    fn unrelated_lyrics_are_not_forced_onto_the_song() {
        let heard: Vec<TimedWord> = (0..8)
            .map(|i| word(f64::from(i), f64::from(i) + 0.5, "xyz"))
            .collect();
        assert!(align_plain("one two three four five six seven", &heard).is_none());
    }

    #[test]
    fn errors_map_to_what_the_user_can_do() {
        let body = |m: &str| serde_json::json!({"error": {"message": m}});
        let map = |code: u16, m: &str| error_from(StatusCode::from_u16(code).unwrap(), &body(m));
        assert_eq!(map(401, ""), AiLyricsError::BadKey);
        assert_eq!(map(400, "API key not valid."), AiLyricsError::BadKey);
        let wrapped = unwrap_single(serde_json::json!([body("API key not valid.")]));
        let status = StatusCode::BAD_REQUEST;
        assert_eq!(error_from(status, &wrapped), AiLyricsError::BadKey);
        assert_eq!(map(403, ""), AiLyricsError::Denied);
        assert_eq!(map(429, ""), AiLyricsError::Quota);
        assert_eq!(map(503, ""), AiLyricsError::Unavailable);
        assert!(
            matches!(map(400, "bad audio"), AiLyricsError::Rejected(m) if m.contains("bad audio"))
        );
    }

    #[test]
    fn request_body_is_valid_json_and_keys_are_checked() {
        let piece = SpeechPiece {
            start_secs: 0.0,
            samples: vec![0; 8],
        };
        let body: Value = serde_json::from_str(&request_body(&piece)).unwrap();
        assert_eq!(body["model"], MODEL);
        assert_eq!(body["input"][0]["mime_type"], "audio/wav");
        let mode = &body["generation_config"]["transcription_config"]["mode"];
        assert_eq!(mode["timestamp_granularities"][0], "word");
        let key = "k".repeat(39);
        assert_eq!(normalize_gemini_key(&format!(" \"{key}\"\n")), Some(key));
        assert_eq!(normalize_gemini_key("short"), None);
        assert_eq!(normalize_gemini_key(&"a b".repeat(12)), None);
    }

    #[test]
    fn previews_are_recognised() {
        assert!(is_preview(30.0, 200.0));
        assert!(!is_preview(199.0, 200.0));
        assert!(!is_preview(28.0, 29.0));
        assert!(!is_preview(295.0, 600.0));
    }
}
