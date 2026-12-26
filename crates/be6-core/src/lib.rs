pub mod catalog;
pub mod db;
pub mod drive;
pub mod error;
pub mod helper;
pub mod inspect;
pub mod job;
pub mod library;
pub mod models;
pub mod pack;
pub mod playlist;
pub mod safety;
pub mod sources;
pub mod sync;
pub mod tests_stage;

pub use be6_rules;
pub use db::Database;
pub use error::{Be6Error, Result};

pub const APP_NAME: &str = "be6-usb-music";
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Expected top-level directories on the MUSIC volume per MAHINDRA-BE6-AUDIO-GUIDE.md.
pub const DIR_AM_ATMOS: &str = "AM-Atmos";
pub const DIR_AM_LOSSLESS: &str = "AM-Lossless";
pub const DIR_PLAYLISTS: &str = "Playlists";
pub const DIR_TESTS: &str = "BE6-Tests";

/// Expected track counts and approximate sizes from MAHINDRA-BE6-AUDIO-GUIDE.md.
pub const EXPECTED_ATMOS_TRACKS: usize = 1_009;
pub const EXPECTED_LOSSLESS_TRACKS: usize = 2_226;
pub const EXPECTED_TOTAL_TRACKS: usize = EXPECTED_ATMOS_TRACKS + EXPECTED_LOSSLESS_TRACKS;
pub const EXPECTED_ATMOS_BYTES_APPROX: u64 = 25_400_000_000;
pub const EXPECTED_LOSSLESS_BYTES_APPROX: u64 = 83_900_000_000;
pub const EXPECTED_PACK_PARTS: usize = 11;
pub const FAT32_MAX_FILE_BYTES: u64 = 4_294_967_295; // 4 GiB - 1
pub const DASHCAM_DEFAULT_BYTES: u64 = 2_000_000_000;
pub const DASHCAM_MIN_BYTES: u64 = 1_500_000_000;
pub const DASHCAM_MAX_BYTES: u64 = 2_000_000_000;
pub const DASHCAM_CLUSTER_BYTES: u64 = 128 * 1024;
pub const MUSIC_CLUSTER_BYTES: u64 = 32 * 1024;
