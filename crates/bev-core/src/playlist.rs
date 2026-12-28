use crate::db::Database;
use crate::error::Result;
use crate::models::{
    AtmosConfidence, AudioCategory, Playlist, PlaylistEntry, PortablePlaylist,
    PortablePlaylistItem, QualityPreference, TrackRecord,
};
use chrono::Utc;
use std::fs;
use std::path::Path;
use uuid::Uuid;

fn normalize_token(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn is_stereo_candidate(track: &TrackRecord) -> bool {
    matches!(track.category, AudioCategory::Lossless | AudioCategory::StereoLossy)
        && !matches!(track.channels, Some(0 | 3..))
}

/// Rejects silent substitution of live, remix, explicit, or clean editions.
fn edition_compatible(wanted: Option<&str>, candidate: Option<&str>) -> bool {
    match (wanted.map(normalize_token), candidate.map(normalize_token)) {
        (Some(w), Some(c)) if !w.is_empty() && !c.is_empty() => w == c,
        (Some(w), None) if !w.is_empty() => false,
        (None, Some(c)) if !c.is_empty() => {
            !matches!(c.as_str(), "live" | "remix" | "explicit" | "clean")
        }
        _ => true,
    }
}

fn duration_compatible(wanted: Option<f64>, candidate: Option<f64>) -> bool {
    match (wanted, candidate) {
        (Some(w), Some(c)) => (w - c).abs() <= 5.0,
        _ => true,
    }
}

/// Selects the best matching track from `library` according to:
/// 1. Exact ISRC + edition + duration
/// 2. Normalized artist + title + edition + duration
/// Preference order:
/// - AtmosPreferred: ConfirmedJoc Atmos -> Lossless FLAC -> StereoLossy
/// - AtmosOnly: ConfirmedJoc Atmos only (never silently downgrade)
/// - Stereo: Lossless FLAC -> StereoLossy
pub fn match_entry<'a>(
    entry: &PlaylistEntry,
    library: &'a [TrackRecord],
    pref: &QualityPreference,
) -> (Option<&'a TrackRecord>, &'static str) {
    let mut candidates: Vec<(&'a TrackRecord, u8)> = Vec::new();
    let want_title = normalize_token(&entry.title);
    let want_artist = normalize_token(&entry.artist);

    for track in library {
        if matches!(track.category, AudioCategory::Corrupt) {
            continue;
        }
        if !edition_compatible(entry.edition.as_deref(), track.edition.as_deref()) {
            continue;
        }
        if !duration_compatible(entry.duration_secs, track.duration_secs) {
            continue;
        }

        let isrc_match = match (&entry.isrc, &track.isrc) {
            (Some(a), Some(b)) if !a.is_empty() && a.eq_ignore_ascii_case(b) => true,
            _ => false,
        };

        let meta_match = normalize_token(&track.title) == want_title
            && (want_artist.is_empty() || normalize_token(&track.artist) == want_artist);

        if entry.matched_track_id.as_ref() == Some(&track.id) && (isrc_match || meta_match) {
            candidates.push((track, 3));
        } else if isrc_match {
            candidates.push((track, 2));
        } else if meta_match {
            candidates.push((track, 1));
        }
    }

    if candidates.is_empty() {
        return (None, "no matching local file");
    }

    let rank_quality = |t: &TrackRecord| -> Option<u8> {
        match pref {
            QualityPreference::AtmosPreferred => {
                if t.category == AudioCategory::Atmos
                    && t.atmos_confidence == AtmosConfidence::ConfirmedJoc
                {
                    Some(30)
                } else if t.category == AudioCategory::Lossless {
                    Some(20)
                } else if t.category == AudioCategory::StereoLossy {
                    Some(10)
                } else {
                    None
                }
            }
            QualityPreference::AtmosOnly => {
                if t.category == AudioCategory::Atmos
                    && t.atmos_confidence == AtmosConfidence::ConfirmedJoc
                {
                    Some(30)
                } else {
                    None
                }
            }
            QualityPreference::Stereo => {
                if !is_stereo_candidate(t) {
                    None
                } else if t.category == AudioCategory::Lossless {
                    Some(20)
                } else if t.category == AudioCategory::StereoLossy {
                    Some(10)
                } else {
                    None
                }
            }
        }
    };

    let mut ranked: Vec<(&'a TrackRecord, u8, u8)> = candidates
        .into_iter()
        .filter_map(|(t, id_score)| rank_quality(t).map(|q| (t, id_score, q)))
        .collect();

    if ranked.is_empty() {
        return (None, "excluded by quality preference");
    }

    ranked.sort_by(|a, b| (b.1, b.2).cmp(&(a.1, a.2)));
    let (best, id_score, q_score) = ranked[0];
    let reason = match (id_score, q_score) {
        (3, _) => "selected local track",
        (2, 30) => "matched ISRC (confirmed Atmos)",
        (2, 20) => "matched ISRC (lossless FLAC)",
        (2, 10) => "matched ISRC (stereo lossy)",
        (_, 30) => "matched title/artist (confirmed Atmos)",
        (_, 20) => "matched title/artist (lossless FLAC)",
        _ => "matched title/artist (stereo lossy)",
    };
    (Some(best), reason)
}

/// Imports a local M3U8 file into SQLite as a named playlist.
pub fn import_m3u8(db: &Database, path: &Path, name: &str) -> Result<Playlist> {
    let text = fs::read_to_string(path)?;
    let mut entries = Vec::new();
    let mut last_extinf: Option<(Option<f64>, String, String)> = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let (dur_str, label) = rest.split_once(',').unwrap_or(("0", rest));
            let dur = dur_str.trim().parse::<f64>().ok().filter(|&d| d > 0.0);
            let (artist, title) = label
                .split_once(" - ")
                .map(|(a, t)| (a.trim().to_string(), t.trim().to_string()))
                .unwrap_or_else(|| ("".to_string(), label.trim().to_string()));
            last_extinf = Some((dur, artist, title));
        } else if !line.starts_with('#') {
            let (dur, artist, title) = last_extinf.take().unwrap_or_else(|| {
                let stem = Path::new(line)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(line);
                ("".to_string(), stem.to_string()).into_with_dur()
            });
            entries.push(PlaylistEntry {
                position: entries.len() + 1,
                isrc: None,
                title,
                artist,
                album: None,
                edition: None,
                duration_secs: dur,
                preferred_format: None,
                public_url: None,
                matched_track_id: None,
                match_reason: None,
            });
        }
    }

    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: name.to_string(),
        source_kind: "m3u8".to_string(),
        entries,
        updated_at: Utc::now(),
    };
    db.save_playlist(&playlist)?;
    Ok(playlist)
}

trait IntoWithDur {
    fn into_with_dur(self) -> (Option<f64>, String, String);
}
impl IntoWithDur for (String, String) {
    fn into_with_dur(self) -> (Option<f64>, String, String) {
        (None, self.0, self.1)
    }
}

/// Exports a playlist to portable JSON with zero audio bytes, private paths,
/// signed URLs, or credentials.
pub fn export_portable_playlist(playlist: &Playlist) -> PortablePlaylist {
    PortablePlaylist {
        schema_version: 1,
        name: playlist.name.clone(),
        exported_at: Utc::now(),
        items: playlist
            .entries
            .iter()
            .map(|e| PortablePlaylistItem {
                position: e.position,
                isrc: e.isrc.clone(),
                title: e.title.clone(),
                artist: e.artist.clone(),
                edition: e.edition.clone(),
                duration_secs: e.duration_secs,
                preferred_format: e.preferred_format.clone(),
                // Strip any query string that might carry signed URL tokens.
                public_catalog_url: e
                    .public_url
                    .as_deref()
                    .map(|u| u.split('?').next().unwrap_or(u).to_string()),
            })
            .collect(),
    }
}

/// Imports a portable JSON playlist into SQLite.
pub fn import_portable_playlist(db: &Database, path: &Path, name_override: Option<&str>) -> Result<Playlist> {
    let text = fs::read_to_string(path)?;
    let portable: PortablePlaylist = serde_json::from_str(&text)?;
    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: name_override.unwrap_or(&portable.name).to_string(),
        source_kind: "portable-json".to_string(),
        entries: portable
            .items
            .into_iter()
            .map(|i| PlaylistEntry {
                position: i.position,
                isrc: i.isrc,
                title: i.title,
                artist: i.artist,
                album: None,
                edition: i.edition,
                duration_secs: i.duration_secs,
                preferred_format: i.preferred_format,
                public_url: i.public_catalog_url,
                matched_track_id: None,
                match_reason: None,
            })
            .collect(),
        updated_at: Utc::now(),
    };
    db.save_playlist(&playlist)?;
    Ok(playlist)
}
