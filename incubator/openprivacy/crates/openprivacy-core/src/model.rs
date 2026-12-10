use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    On,
    Off,
    Limited,
    NotSet,
    Info,
    Unavailable,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Diagnostics,
    Advertising,
    Permissions,
    Activity,
    Startup,
    Tasks,
    Defaults,
    General,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Linux,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReadStatus {
    Read,
    Missing,
    Denied,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryState {
    Allow,
    Deny,
    Enabled,
    Disabled,
    Unknown,
    Listed,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SourceRead {
    pub location: String,
    pub name: String,
    pub status: ReadStatus,
    pub raw: Option<String>,
    pub detail: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub value: String,
    pub state: EntryState,
    pub location: String,
    pub detail: Option<String>,
    pub last_used: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub category: Category,
    pub platform: Platform,
    pub title: String,
    pub state: State,
    pub value: String,
    pub meaning: String,
    pub change: String,
    pub note: Option<String>,
    pub sources: Vec<SourceRead>,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub setting: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Live,
    Fixture,
    Simulated,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Changes {
    pub available: bool,
    pub simulated: bool,
    pub reason: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Inventory {
    pub app: String,
    pub version: String,
    pub lang: String,
    pub host_os: String,
    pub platform: Option<Platform>,
    pub origin: Origin,
    pub fixture: Option<String>,
    pub collected_at: i64,
    pub read_only: String,
    pub notice: Option<String>,
    pub changes: Changes,
    pub items: Vec<Item>,
}
