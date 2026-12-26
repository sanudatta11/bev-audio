//! Apple Music catalog metadata parser and OS credential-store abstraction.
//!
//! Strictly keeps credentials out of shared manifests, SQLite, and logs.
//! Never extracts offline subscription caches.

use crate::error::{Be6Error, Result};
use crate::models::{Playlist, PlaylistEntry};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

pub trait CredentialStore: Send + Sync {
    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>>;
    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<()>;
    fn delete_secret(&self, service: &str, account: &str) -> Result<()>;
}

/// In-memory credential store used in unit/integration tests.
#[derive(Default)]
pub struct InMemoryCredentialStore {
    entries: Mutex<HashMap<(String, String), String>>,
}

impl CredentialStore for InMemoryCredentialStore {
    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>> {
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }

    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<()> {
        self.entries
            .lock()
            .unwrap()
            .insert((service.to_string(), account.to_string()), secret.to_string());
        Ok(())
    }

    fn delete_secret(&self, service: &str, account: &str) -> Result<()> {
        self.entries
            .lock()
            .unwrap()
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogAudioVariant {
    pub has_atmos: bool,
    pub has_lossless: bool,
    pub has_high_res_lossless: bool,
    pub availability: String,
}

/// Parses an Apple Music API playlist JSON payload (storefront `in`) into a local `Playlist`
/// preserving track order, ISRCs, duration, and song-level `audioVariants`.
pub fn parse_apple_music_playlist_json(name: &str, payload: &Value) -> Result<(Playlist, Vec<CatalogAudioVariant>)> {
    let tracks = payload
        .pointer("/data/0/relationships/tracks/data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| Be6Error::InvalidArgument("invalid Apple Music playlist JSON: missing tracks".to_string()))?;

    let mut entries = Vec::with_capacity(tracks.len());
    let mut variants = Vec::with_capacity(tracks.len());

    for (idx, item) in tracks.iter().enumerate() {
        let attrs = item.get("attributes").unwrap_or(&Value::Null);
        let title = attrs
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let artist = attrs
            .get("artistName")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Artist")
            .to_string();
        let album = attrs
            .get("albumName")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let isrc = attrs
            .get("isrc")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let duration_secs = attrs
            .get("durationInMillis")
            .and_then(|v| v.as_f64())
            .map(|ms| ms / 1000.0);
        let public_url = attrs
            .get("url")
            .and_then(|v| v.as_str())
            .map(|u| u.split('?').next().unwrap_or(u).to_string());

        let av = attrs
            .get("audioVariants")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .map(|s| s.to_ascii_lowercase())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let has_atmos = av.iter().any(|v| v == "dolby-atmos" || v == "atmos");
        let has_high_res = av.iter().any(|v| v == "hi-res-lossless");
        let has_lossless = has_high_res || av.iter().any(|v| v == "lossless");

        let preferred_format = if has_atmos {
            Some("atmos".to_string())
        } else if has_lossless {
            Some("lossless".to_string())
        } else {
            Some("stereo".to_string())
        };

        entries.push(PlaylistEntry {
            position: idx + 1,
            isrc,
            title,
            artist,
            album,
            edition: None,
            duration_secs,
            preferred_format,
            public_url,
            matched_track_id: None,
            match_reason: None,
        });

        variants.push(CatalogAudioVariant {
            has_atmos,
            has_lossless,
            has_high_res_lossless: has_high_res,
            availability: "catalog-only (requires accessible matching file)".to_string(),
        });
    }

    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: name.to_string(),
        source_kind: "apple-music-catalog".to_string(),
        entries,
        updated_at: Utc::now(),
    };

    Ok((playlist, variants))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_apple_music_playlist_audio_variants() {
        let payload = json!({
            "data": [{
                "relationships": {
                    "tracks": {
                        "data": [
                            {
                                "attributes": {
                                    "name": "Starboy",
                                    "artistName": "The Weeknd",
                                    "albumName": "Starboy",
                                    "isrc": "USUG11600976",
                                    "durationInMillis": 230000,
                                    "url": "https://music.apple.com/in/album/starboy/123?token=dropme",
                                    "audioVariants": ["dolby-atmos", "lossless"]
                                }
                            }
                        ]
                    }
                }
            }]
        });

        let (pl, variants) = parse_apple_music_playlist_json("IndiaAtmos", &payload).unwrap();
        assert_eq!(pl.entries.len(), 1);
        assert_eq!(pl.entries[0].isrc.as_deref(), Some("USUG11600976"));
        assert_eq!(pl.entries[0].preferred_format.as_deref(), Some("atmos"));
        assert_eq!(
            pl.entries[0].public_url.as_deref(),
            Some("https://music.apple.com/in/album/starboy/123")
        );
        assert!(variants[0].has_atmos);
        assert!(variants[0].has_lossless);
    }

    #[test]
    fn credential_store_roundtrip() {
        let store = InMemoryCredentialStore::default();
        store.set_secret("be6-usb", "apple-music-token", "secret123").unwrap();
        assert_eq!(
            store.get_secret("be6-usb", "apple-music-token").unwrap().as_deref(),
            Some("secret123")
        );
        store.delete_secret("be6-usb", "apple-music-token").unwrap();
        assert!(store.get_secret("be6-usb", "apple-music-token").unwrap().is_none());
    }
}
