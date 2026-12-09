pub mod analyze;
pub mod clean;
pub mod error;
pub mod protect;
pub mod service;

pub use analyze::{analyze, default_locations, Analysis, Category, Group, Item, Options, Summary};
pub use clean::{Batch, CleanReport, HistoryEntry, Store};
pub use error::{Error, Result};
pub use protect::{is_document, protected};
