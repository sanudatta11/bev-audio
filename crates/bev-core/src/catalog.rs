//! Music catalog metadata adapters (Spotify, Apple Music, optional Amazon Music)
//! and OS credential-store abstraction.
//!
//! Strictly keeps credentials and query tokens out of shared manifests, SQLite, and logs.
//! Never extracts offline subscription caches or downloads DRM-protected streams.

use crate::error::{BevError, Result};
use crate::models::{Playlist, PlaylistEntry};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MusicProvider {
    Spotify,
    AppleMusic,
    YouTubeMusic,
    AmazonMusic,
}

impl MusicProvider {
    pub fn id(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::AppleMusic => "apple-music",
            Self::YouTubeMusic => "youtube-music",
            Self::AmazonMusic => "amazon-music",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::AppleMusic => "Apple Music",
            Self::YouTubeMusic => "YouTube Music",
            Self::AmazonMusic => "Amazon Music",
        }
    }

    pub fn is_optional(self) -> bool {
        matches!(self, Self::AmazonMusic)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedPlaylistUrl {
    pub provider: MusicProvider,
    pub optional: bool,
    pub playlist_id: String,
    pub canonical_url: String,
}

fn strip_query(raw: &str) -> &str {
    raw.split(['?', '#']).next().unwrap_or(raw)
}

/// Parses and validates a Spotify, Apple Music, or optional Amazon Music playlist URL/URI.
/// Strips query parameters and fragments so tracking or auth tokens are never retained.
pub fn parse_playlist_url(input: &str) -> Result<ParsedPlaylistUrl> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(BevError::InvalidArgument("playlist URL cannot be empty".to_string()));
    }

    // Spotify URI: spotify:playlist:<id>
    if let Some(id) = trimmed.strip_prefix("spotify:playlist:") {
        let clean_id = strip_query(id).trim();
        if clean_id.is_empty() || !clean_id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(BevError::InvalidArgument("invalid Spotify playlist URI".to_string()));
        }
        return Ok(ParsedPlaylistUrl {
            provider: MusicProvider::Spotify,
            optional: false,
            playlist_id: clean_id.to_string(),
            canonical_url: format!("https://open.spotify.com/playlist/{clean_id}"),
        });
    }

    // YouTube Music: music.youtube.com/playlist?list=<id> (keep only `list`, strip tracking params)
    if let Some(after_https) = trimmed.strip_prefix("https://") {
        let no_frag = after_https.split('#').next().unwrap_or(after_https);
        let (raw_host, raw_path_query) = no_frag.split_once('/').unwrap_or((no_frag, ""));
        if raw_host.eq_ignore_ascii_case("music.youtube.com") {
            let (yt_path, yt_query) = raw_path_query.split_once('?').unwrap_or((raw_path_query, ""));
            if yt_path == "playlist" {
                let list_id = yt_query
                    .split('&')
                    .filter_map(|kv| kv.split_once('='))
                    .find(|(k, _)| *k == "list")
                    .map(|(_, v)| v.trim())
                    .filter(|v| !v.is_empty());
                if let Some(id) = list_id {
                    return Ok(ParsedPlaylistUrl {
                        provider: MusicProvider::YouTubeMusic,
                        optional: false,
                        playlist_id: id.to_string(),
                        canonical_url: format!("https://music.youtube.com/playlist?list={id}"),
                    });
                }
            }
            return Err(BevError::InvalidArgument(
                "not a valid YouTube Music playlist URL (expected /playlist?list=...)".to_string(),
            ));
        }
    }

    let clean = strip_query(trimmed);
    let Some(rest) = clean.strip_prefix("https://") else {
        return Err(BevError::InvalidArgument(
            "playlist URL must use https:// (Spotify, Apple Music, or Amazon Music)".to_string(),
        ));
    };

    let (host, path) = rest
        .split_once('/')
        .ok_or_else(|| BevError::InvalidArgument("playlist URL is missing a path".to_string()))?;
    let host_l = host.to_ascii_lowercase();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    // Spotify: open.spotify.com/(intl-xx/)?playlist/<id>
    if host_l == "open.spotify.com" {
        if let Some(pos) = segments.iter().position(|s| *s == "playlist") {
            if let Some(id) = segments.get(pos + 1) {
                return Ok(ParsedPlaylistUrl {
                    provider: MusicProvider::Spotify,
                    optional: false,
                    playlist_id: (*id).to_string(),
                    canonical_url: format!("https://open.spotify.com/playlist/{id}"),
                });
            }
        }
        return Err(BevError::InvalidArgument("not a valid Spotify playlist URL".to_string()));
    }

    // Apple Music: music.apple.com/<storefront>/playlist/<slug>/<id>
    if host_l == "music.apple.com" {
        if let Some(pos) = segments.iter().position(|s| *s == "playlist") {
            if let Some(id) = segments.get(pos + 2).or_else(|| segments.get(pos + 1)) {
                return Ok(ParsedPlaylistUrl {
                    provider: MusicProvider::AppleMusic,
                    optional: false,
                    playlist_id: (*id).to_string(),
                    canonical_url: format!("https://{host_l}/{path}"),
                });
            }
        }
        return Err(BevError::InvalidArgument("not a valid Apple Music playlist URL".to_string()));
    }

    // Amazon Music (optional): music.amazon.<tld>/(user-)?playlists/<id>
    if host_l.starts_with("music.amazon.") {
        if let Some(pos) = segments
            .iter()
            .position(|s| *s == "playlists" || *s == "user-playlists")
        {
            if let Some(id) = segments.get(pos + 1) {
                return Ok(ParsedPlaylistUrl {
                    provider: MusicProvider::AmazonMusic,
                    optional: true,
                    playlist_id: (*id).to_string(),
                    canonical_url: format!("https://{host_l}/{path}"),
                });
            }
        }
        return Err(BevError::InvalidArgument("not a valid Amazon Music playlist URL".to_string()));
    }

    Err(BevError::InvalidArgument(
        "unsupported music service URL (supported: Spotify, Apple Music, YouTube Music, Amazon Music)"
            .to_string(),
    ))
}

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

/// Auto-detects Apple Music, Spotify, or optional Amazon Music JSON payloads.
pub fn parse_catalog_playlist_json(
    name: &str,
    payload: &Value,
) -> Result<(MusicProvider, Playlist, Vec<CatalogAudioVariant>)> {
    if payload.pointer("/data/0/relationships/tracks/data").is_some() {
        let (pl, v) = parse_apple_music_playlist_json(name, payload)?;
        return Ok((MusicProvider::AppleMusic, pl, v));
    }

    let is_spotify = payload
        .pointer("/tracks/items/0/track")
        .or_else(|| payload.pointer("/items/0/track"))
        .is_some();
    if is_spotify {
        let (pl, v) = parse_spotify_playlist_json(name, payload)?;
        return Ok((MusicProvider::Spotify, pl, v));
    }

    if payload.pointer("/items/0/snippet/title").is_some()
        || payload.get("provider").and_then(|v| v.as_str()) == Some("youtube-music")
    {
        let (pl, v) = parse_youtube_music_playlist_json(name, payload)?;
        return Ok((MusicProvider::YouTubeMusic, pl, v));
    }

    if payload.get("provider").and_then(|v| v.as_str()) == Some("amazon-music")
        || payload.get("amazon_music").is_some()
    {
        let (pl, v) = parse_amazon_music_playlist_json(name, payload)?;
        return Ok((MusicProvider::AmazonMusic, pl, v));
    }

    Err(BevError::InvalidArgument(
        "unrecognized catalog playlist JSON (supported: Apple Music, Spotify, YouTube Music, Amazon Music)"
            .to_string(),
    ))
}

/// Parses a Spotify Web API playlist JSON payload into a local `Playlist`
/// preserving track order, ISRCs, duration, and token-stripped public URLs.
pub fn parse_spotify_playlist_json(
    name: &str,
    payload: &Value,
) -> Result<(Playlist, Vec<CatalogAudioVariant>)> {
    let items = payload
        .pointer("/tracks/items")
        .or_else(|| payload.pointer("/items"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            BevError::InvalidArgument("invalid Spotify playlist JSON: missing items".to_string())
        })?;

    let mut entries = Vec::with_capacity(items.len());
    let mut variants = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        let track = item.get("track").unwrap_or(item);
        let title = track
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let artist = track
            .get("artists")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let album = track
            .pointer("/album/name")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let isrc = track
            .pointer("/external_ids/isrc")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let duration_secs = track
            .get("duration_ms")
            .and_then(|v| v.as_f64())
            .map(|ms| ms / 1000.0);
        let public_url = track
            .pointer("/external_urls/spotify")
            .and_then(|v| v.as_str())
            .map(|u| strip_query(u).to_string());

        entries.push(PlaylistEntry {
            position: idx + 1,
            isrc,
            title,
            artist,
            album,
            edition: None,
            duration_secs,
            preferred_format: Some("stereo".to_string()),
            public_url,
            matched_track_id: None,
            match_reason: None,
        });

        variants.push(CatalogAudioVariant {
            has_atmos: false,
            has_lossless: false,
            has_high_res_lossless: false,
            availability: "spotify-catalog (requires accessible matching local file)".to_string(),
        });
    }

    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: name.to_string(),
        source_kind: "spotify-catalog".to_string(),
        entries,
        updated_at: Utc::now(),
    };

    Ok((playlist, variants))
}

/// Parses a YouTube Music / YouTube Data API playlist JSON payload into a local `Playlist`.
pub fn parse_youtube_music_playlist_json(
    name: &str,
    payload: &Value,
) -> Result<(Playlist, Vec<CatalogAudioVariant>)> {
    let items = payload
        .get("items")
        .or_else(|| payload.get("tracks"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            BevError::InvalidArgument(
                "invalid YouTube Music playlist JSON: missing items/tracks".to_string(),
            )
        })?;

    let mut entries = Vec::with_capacity(items.len());
    let mut variants = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        let snippet = item.get("snippet").unwrap_or(item);
        let title = snippet
            .get("title")
            .or_else(|| snippet.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let artist = snippet
            .get("videoOwnerChannelTitle")
            .or_else(|| snippet.get("channelTitle"))
            .or_else(|| snippet.get("artist"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim_end_matches(" - Topic").to_string())
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let album = snippet
            .get("album")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let video_id = snippet
            .pointer("/resourceId/videoId")
            .or_else(|| item.get("videoId"))
            .and_then(|v| v.as_str());
        let public_url = video_id
            .map(|id| format!("https://music.youtube.com/watch?v={id}"))
            .or_else(|| {
                snippet
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(|u| strip_query(u).to_string())
            });

        entries.push(PlaylistEntry {
            position: idx + 1,
            isrc: None,
            title,
            artist,
            album,
            edition: None,
            duration_secs: None,
            preferred_format: Some("stereo".to_string()),
            public_url,
            matched_track_id: None,
            match_reason: None,
        });

        variants.push(CatalogAudioVariant {
            has_atmos: false,
            has_lossless: false,
            has_high_res_lossless: false,
            availability: "youtube-music-catalog (requires accessible matching local file)"
                .to_string(),
        });
    }

    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: name.to_string(),
        source_kind: "youtube-music-catalog".to_string(),
        entries,
        updated_at: Utc::now(),
    };

    Ok((playlist, variants))
}

/// Parses an optional Amazon Music playlist JSON payload into a local `Playlist`.
pub fn parse_amazon_music_playlist_json(
    name: &str,
    payload: &Value,
) -> Result<(Playlist, Vec<CatalogAudioVariant>)> {
    let items = payload
        .get("tracks")
        .or_else(|| payload.get("items"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            BevError::InvalidArgument(
                "invalid Amazon Music playlist JSON: missing tracks/items".to_string(),
            )
        })?;

    let mut entries = Vec::with_capacity(items.len());
    let mut variants = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        let title = item
            .get("title")
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let artist = item
            .get("artist")
            .or_else(|| item.get("artistName"))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Artist")
            .to_string();
        let album = item
            .get("album")
            .or_else(|| item.get("albumName"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let isrc = item
            .get("isrc")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let duration_secs = item
            .get("duration_secs")
            .and_then(|v| v.as_f64())
            .or_else(|| item.get("durationMs").and_then(|v| v.as_f64()).map(|ms| ms / 1000.0));
        let public_url = item
            .get("url")
            .and_then(|v| v.as_str())
            .map(|u| strip_query(u).to_string());

        let fmt_raw = item
            .get("audioFormat")
            .or_else(|| item.get("format"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let has_atmos = fmt_raw.contains("atmos") || fmt_raw.contains("360");
        let has_high_res = fmt_raw.contains("ultra") || fmt_raw.contains("hi-res");
        let has_lossless = has_high_res || fmt_raw.contains("hd") || fmt_raw.contains("flac");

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
            availability: "amazon-music-optional (requires accessible matching local file)"
                .to_string(),
        });
    }

    let playlist = Playlist {
        id: format!("pl-{}", &Uuid::new_v4().to_string()[..8]),
        name: name.to_string(),
        source_kind: "amazon-music-catalog".to_string(),
        entries,
        updated_at: Utc::now(),
    };

    Ok((playlist, variants))
}

/// Parses an Apple Music API playlist JSON payload (storefront `in`) into a local `Playlist`
/// preserving track order, ISRCs, duration, and song-level `audioVariants`.
pub fn parse_apple_music_playlist_json(
    name: &str,
    payload: &Value,
) -> Result<(Playlist, Vec<CatalogAudioVariant>)> {
    let tracks = payload
        .pointer("/data/0/relationships/tracks/data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            BevError::InvalidArgument(
                "invalid Apple Music playlist JSON: missing tracks".to_string(),
            )
        })?;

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
            .map(|u| strip_query(u).to_string());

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
    fn parses_spotify_apple_and_optional_amazon_urls_without_tokens() {
        let sp = parse_playlist_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=secret123").unwrap();
        assert_eq!(sp.provider, MusicProvider::Spotify);
        assert!(!sp.optional);
        assert_eq!(sp.playlist_id, "37i9dQZF1DXcBWIGoYBM5M");
        assert_eq!(sp.canonical_url, "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M");

        let sp_uri = parse_playlist_url("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M").unwrap();
        assert_eq!(sp_uri.provider, MusicProvider::Spotify);

        let ap = parse_playlist_url("https://music.apple.com/in/playlist/dolby-atmos/pl.123abc?l=en").unwrap();
        assert_eq!(ap.provider, MusicProvider::AppleMusic);
        assert!(!ap.optional);
        assert_eq!(ap.playlist_id, "pl.123abc");
        assert!(!ap.canonical_url.contains("?l="));

        let amz = parse_playlist_url("https://music.amazon.in/playlists/B08XYZ123?tag=dropme").unwrap();
        assert_eq!(amz.provider, MusicProvider::AmazonMusic);
        assert!(amz.optional);
        assert_eq!(amz.playlist_id, "B08XYZ123");
        assert!(!amz.canonical_url.contains("?tag="));

        let yt = parse_playlist_url("https://music.youtube.com/playlist?list=PLbe6atmos123&si=dropme").unwrap();
        assert_eq!(yt.provider, MusicProvider::YouTubeMusic);
        assert!(!yt.optional);
        assert_eq!(yt.playlist_id, "PLbe6atmos123");
        assert_eq!(yt.canonical_url, "https://music.youtube.com/playlist?list=PLbe6atmos123");

        assert!(parse_playlist_url("https://example.com/playlist/123").is_err());
    }

    #[test]
    fn parses_youtube_music_playlist_json() {
        let payload = json!({
            "items": [
                {
                    "snippet": {
                        "title": "Night Drive",
                        "videoOwnerChannelTitle": "Aarav Menon - Topic",
                        "resourceId": { "videoId": "abc123XYZ" }
                    }
                }
            ]
        });

        let (provider, pl, variants) = parse_catalog_playlist_json("YTDrive", &payload).unwrap();
        assert_eq!(provider, MusicProvider::YouTubeMusic);
        assert_eq!(pl.source_kind, "youtube-music-catalog");
        assert_eq!(pl.entries[0].artist, "Aarav Menon");
        assert_eq!(
            pl.entries[0].public_url.as_deref(),
            Some("https://music.youtube.com/watch?v=abc123XYZ")
        );
        assert!(!variants[0].has_atmos);
    }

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

        let (provider, pl, variants) = parse_catalog_playlist_json("IndiaAtmos", &payload).unwrap();
        assert_eq!(provider, MusicProvider::AppleMusic);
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
    fn parses_spotify_playlist_json_and_strips_query_tokens() {
        let payload = json!({
            "tracks": {
                "items": [
                    {
                        "track": {
                            "name": "Blinding Lights",
                            "artists": [{ "name": "The Weeknd" }],
                            "album": { "name": "After Hours" },
                            "external_ids": { "isrc": "USUG11904206" },
                            "duration_ms": 200040,
                            "external_urls": {
                                "spotify": "https://open.spotify.com/track/0VjIjW4GlUZAMYd2vXMi3b?si=dropme"
                            }
                        }
                    }
                ]
            }
        });

        let (provider, pl, variants) = parse_catalog_playlist_json("DriveMix", &payload).unwrap();
        assert_eq!(provider, MusicProvider::Spotify);
        assert_eq!(pl.source_kind, "spotify-catalog");
        assert_eq!(pl.entries.len(), 1);
        assert_eq!(pl.entries[0].artist, "The Weeknd");
        assert_eq!(pl.entries[0].isrc.as_deref(), Some("USUG11904206"));
        assert_eq!(
            pl.entries[0].public_url.as_deref(),
            Some("https://open.spotify.com/track/0VjIjW4GlUZAMYd2vXMi3b")
        );
        assert!(!variants[0].has_atmos);
    }

    #[test]
    fn parses_optional_amazon_music_playlist_json() {
        let payload = json!({
            "provider": "amazon-music",
            "tracks": [
                {
                    "title": "Midnight Drive",
                    "artist": "BE 6 Lab",
                    "album": "Night Sessions",
                    "isrc": "INB6E2600001",
                    "durationMs": 195000,
                    "audioFormat": "Ultra HD Dolby Atmos",
                    "url": "https://music.amazon.in/albums/B08XYZ?ref=dropme"
                }
            ]
        });

        let (provider, pl, variants) = parse_catalog_playlist_json("AmazonAtmos", &payload).unwrap();
        assert_eq!(provider, MusicProvider::AmazonMusic);
        assert!(provider.is_optional());
        assert_eq!(pl.source_kind, "amazon-music-catalog");
        assert_eq!(pl.entries[0].preferred_format.as_deref(), Some("atmos"));
        assert_eq!(
            pl.entries[0].public_url.as_deref(),
            Some("https://music.amazon.in/albums/B08XYZ")
        );
        assert!(variants[0].has_atmos);
        assert!(variants[0].has_high_res_lossless);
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
