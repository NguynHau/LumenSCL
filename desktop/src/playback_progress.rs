// SPDX-FileCopyrightText: Copyright (C) 2026 Motlysuana and MotlySCL contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Remembers the last played track so the next launch shows it ready on the player bar.
//!
//! Only the track is kept, never the position inside it: playback always starts from `0:00`.
//!
//! - Event-driven persistence to `<cfg_dir>/playback_progress.json` (never touches `config.json`).
//! - Coalesced async background writer (`ProgressDiskSaver`) ensures at most one disk write in
//!   flight at a time and never stalls the UI thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

use serde::{Deserialize, Serialize};

use crate::config::write_atomic_private_opts;
use crate::models::Track;

/// Restorable last active track for instant startup presentation without audio decode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastSession {
    pub track: Track,
}

/// The last played track. Listening positions written by older versions are ignored on load and
/// disappear with the next save.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackProgressStore {
    last_session: Option<LastSession>,
}

pub fn progress_path(cfg_path: &Path) -> PathBuf {
    cfg_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("playback_progress.json")
}

impl PlaybackProgressStore {
    /// Loads the last session from `<cfg_dir>/playback_progress.json`, dropping a track without an id.
    pub fn load(cfg_path: &Path) -> Self {
        let path = progress_path(cfg_path);
        let Ok(raw) = crate::config::read_file_to_string_bounded(
            &path,
            crate::config::MAX_SMALL_JSON_BYTES,
        ) else {
            return Self::default();
        };
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let mut store = serde_json::from_str::<Self>(raw).unwrap_or_default();
        store.last_session = store.last_session.filter(|sess| sess.track.id != 0);
        store
    }

    /// Serializes the store into compact JSON bytes (~1 KB).
    pub fn serialize_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| format!("Failed to serialize playback progress: {e}"))
    }

    /// Synchronously commits the store with `sync_all()` (for clean app shutdown).
    pub fn save_sync(&self, cfg_path: &Path) -> Result<(), String> {
        let bytes = self.serialize_bytes()?;
        save_bytes_atomic(cfg_path, &bytes, true)
    }

    pub fn last_session(&self) -> Option<&LastSession> {
        self.last_session.as_ref()
    }

    /// Updates the startup-restorable track; returns `true` when it is a different one.
    pub fn set_last_track(&mut self, track: Track) -> bool {
        if track.id == 0
            || self
                .last_session
                .as_ref()
                .is_some_and(|s| s.track.id == track.id)
        {
            return false;
        }
        self.last_session = Some(LastSession { track });
        true
    }

    /// Forgets the last track (used when the feature toggle is turned OFF).
    pub fn clear(&mut self) {
        self.last_session = None;
    }
}

pub fn save_bytes_atomic(cfg_path: &Path, bytes: &[u8], durable_fsync: bool) -> Result<(), String> {
    let path = progress_path(cfg_path);
    write_atomic_private_opts(&path, bytes, false, durable_fsync)
}

#[derive(Default)]
struct SaverState {
    pending: Option<(PathBuf, Vec<u8>, bool)>,
    in_flight: bool,
    quiesced: bool,
}

/// Coalesced background disk writer: at most one blocking write task runs at any time,
/// newer snapshots overwrite pending unstarted snapshots, and zero idle threads exist.
#[derive(Clone, Default)]
pub struct ProgressDiskSaver {
    inner: Arc<(Mutex<SaverState>, Condvar)>,
}

impl ProgressDiskSaver {
    /// Enters quiesced mode (dropping any new `schedule` calls), discards queued unstarted
    /// snapshots, and waits (bounded to 3s so a stalled volume can never freeze the UI) for any
    /// in-flight write to finish. Returns `true` if no write remained in flight.
    pub fn begin_quiesce_and_drain(&self) -> bool {
        let (lock, cvar) = &*self.inner;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        g.quiesced = true;
        g.pending = None;
        while g.in_flight {
            let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now())
            else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            let (guard, timeout) = cvar
                .wait_timeout(g, remaining)
                .unwrap_or_else(|e| e.into_inner());
            g = guard;
            if timeout.timed_out() && g.in_flight {
                return false;
            }
        }
        true
    }

    /// Re-enables background progress persistence after a clean Reset once new playback begins.
    pub fn resume_writes(&self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        g.quiesced = false;
    }

    #[cfg(test)]
    fn wait_until_idle(&self) {
        let (lock, cvar) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        while g.in_flight || g.pending.is_some() {
            g = cvar.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }

    pub fn schedule(
        &self,
        rt: &tokio::runtime::Handle,
        cfg_path: PathBuf,
        bytes: Vec<u8>,
        durable_fsync: bool,
    ) {
        let should_spawn = {
            let (lock, _) = &*self.inner;
            let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
            if g.quiesced {
                return;
            }
            let merged_fsync = g
                .pending
                .as_ref()
                .map(|(_, _, prev)| *prev || durable_fsync)
                .unwrap_or(durable_fsync);
            g.pending = Some((cfg_path, bytes, merged_fsync));
            if g.in_flight {
                false
            } else {
                g.in_flight = true;
                true
            }
        };

        if !should_spawn {
            return;
        }

        let inner = self.inner.clone();
        rt.spawn_blocking(move || loop {
            let next = {
                let (lock, cvar) = &*inner;
                let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                match g.pending.take() {
                    Some(job) => Some(job),
                    None => {
                        g.in_flight = false;
                        cvar.notify_all();
                        None
                    }
                }
            };
            let Some((cfg_path, bytes, durable_fsync)) = next else {
                break;
            };
            let _ = save_bytes_atomic(&cfg_path, &bytes, durable_fsync);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn dummy_track(id: u64, duration_ms: u64) -> Track {
        Track {
            id,
            urn: format!("soundcloud:tracks:{id}"),
            title: format!("Track {id}"),
            artist: "Artist".to_string(),
            artist_id: Some(1),
            duration_ms,
            ..Default::default()
        }
    }

    #[test]
    fn last_track_roundtrips_without_a_position() {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("motly_progress_{}_{}", std::process::id(), seq));
        let cfg_path = dir.join("config.json");

        let mut store = PlaybackProgressStore::default();
        assert!(store.set_last_track(dummy_track(42, 300_000)));
        assert!(!store.set_last_track(dummy_track(42, 300_000)));
        assert!(!store.set_last_track(dummy_track(0, 300_000)));
        store.save_sync(&cfg_path).expect("save_sync");

        let raw = std::fs::read_to_string(progress_path(&cfg_path)).expect("saved file");
        assert!(!raw.contains("position"));
        let loaded = PlaybackProgressStore::load(&cfg_path);
        assert_eq!(loaded.last_session().map(|s| s.track.id), Some(42));

        store.clear();
        assert!(store.last_session().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_with_positions_from_older_versions_still_load_the_track() {
        let track = serde_json::to_string(&dummy_track(7, 180_000)).expect("track json");
        let raw = format!(
            r#"{{"entries":[{{"track_id":7,"position_ms":90000,"duration_ms":180000,"updated_at":1,"completed":false}}],"last_session":{{"track":{track},"position_secs":90.0}}}}"#
        );
        let store: PlaybackProgressStore = serde_json::from_str(&raw).expect("old file");
        assert_eq!(store.last_session().map(|s| s.track.id), Some(7));
        let saved = String::from_utf8(store.serialize_bytes().expect("bytes")).expect("utf8");
        assert!(!saved.contains("entries") && !saved.contains("position"));
    }

    #[test]
    fn progress_disk_saver_quiesce_and_drain_blocks_stale_writes_until_resumed() {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "motly_progress_drain_{}_{}",
            std::process::id(),
            seq
        ));
        let cfg_path = dir.join("config.json");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let saver = ProgressDiskSaver::default();
        saver.schedule(rt.handle(), cfg_path.clone(), b"{}".to_vec(), false);
        saver.begin_quiesce_and_drain();
        // After quiescing + purging, any late stale schedule MUST be dropped without recreating files.
        let _ = std::fs::remove_dir_all(&dir);
        saver.schedule(rt.handle(), cfg_path.clone(), b"{}".to_vec(), true);
        std::thread::sleep(std::time::Duration::from_millis(25));
        assert!(!progress_path(&cfg_path).exists());

        // Once explicitly resumed, new writes persist normally again.
        saver.resume_writes();
        saver.schedule(rt.handle(), cfg_path.clone(), b"{}".to_vec(), true);
        saver.wait_until_idle();
        assert!(progress_path(&cfg_path).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
