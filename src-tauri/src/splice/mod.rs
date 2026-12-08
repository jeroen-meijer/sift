//! Read-only access to Splice Desktop's local `sounds.db`.

mod catalog;
mod detect;
mod map;

pub use catalog::CatalogStatus;
pub use catalog::{SpliceHit, lookup, refresh_catalog_status};
