pub mod analyze;
pub mod clean;
pub mod error;
pub mod fsx;
pub mod protect;
pub mod service;
pub mod tree;

pub use analyze::{
    analyze, analyze_skipping, classify, default_locations, Analysis, Category, Group, Item, Kind,
    Options, Root, Summary,
};
pub use clean::{
    Batch, CleanReport, Confirm, Entry, HistoryEntry, Interrupted, Method, PurgeReport,
    RecoveryReport, RestoreRun, RestoredAs, Settings, State, Store, Usage, VerifyReport,
};
pub use error::{Error, Result};
pub use protect::{is_document, protected};
