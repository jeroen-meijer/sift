pub mod decode;
pub mod decode_cache;
pub mod jit;
pub mod peaks;
pub mod player;
pub mod zero_cross;

#[cfg(feature = "desktop")]
pub use decode::decode_file;
pub use decode::to_mono;
#[cfg(feature = "desktop")]
pub use decode_cache::DecodeCache;
#[cfg(feature = "desktop")]
pub use player::PlayerEngine;
