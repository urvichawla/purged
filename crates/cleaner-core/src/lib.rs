pub const APP_NAME: &str = "Purged";
pub const APP_ID: &str = "io.github.urvichawla.purged";

pub mod access;
pub mod apps;
pub mod bin;
pub mod browse;
pub mod demo;
pub mod disk;
pub mod duplicates;
pub mod fsize;
pub mod history;
pub mod icons;
pub mod junk;
pub mod last_used;
pub mod login;
pub mod maintenance;
pub mod model;
mod platform;
pub mod preview;
pub mod projects;
pub mod safety;
pub mod scan;
pub mod settings;
pub mod startup;
pub mod trash;
pub mod units;
pub mod update;
pub mod usage;
pub mod wipe;

pub use disk::{DiskUsage, Drive};
pub use model::{
    CategoryKind, CleanupSummary, Reclaimable, ScanSummary, Snapshot, StorageCategory, StorageItem,
};
