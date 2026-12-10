use chrono::{DateTime, Utc};
use semver::Version;
use serde::Serialize;

use std::collections::BTreeMap;

use crate::catalog::{App, ArtifactKind, Channel, Release};
use crate::detect::External;
use crate::error::{Error, ErrorInfo};
use crate::hub::{
    FileCheck, Format, Hub, Installed, PublisherKeys, RefreshRecord, SourceConfig, SourceStatus,
};
use crate::tuf::TufState;

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseView {
    pub version: Version,
    pub channel: Channel,
    pub published: DateTime<Utc>,
    pub notes: String,
    pub size: Option<u64>,
    pub kind: Option<ArtifactKind>,
    pub sha256: Option<String>,
    pub publisher: Option<String>,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub category: String,
    pub summary: String,
    pub homepage: String,
    pub license: String,
    pub latest: Option<ReleaseView>,
    pub installed: Option<Installed>,
    pub update: bool,
    pub can_rollback: bool,
    pub can_launch: bool,
    pub releases: Vec<ReleaseView>,
    pub in_catalog: bool,
    pub files: Option<FileCheck>,
    pub publisher_keys: PublisherKeys,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceView {
    pub source: String,
    pub name: String,
    pub enabled: bool,
    pub status: Option<SourceStatus>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fresh {
    Current,
    Offline,
    RefreshFailed,
    Expired,
    Missing,
    Invalid,
}

#[derive(Debug, Clone, Serialize)]
pub struct Freshness {
    pub state: Fresh,
    pub verified_at: Option<DateTime<Utc>>,
    pub age_seconds: Option<i64>,
    pub expires: Option<DateTime<Utc>>,
    pub last_refresh: Option<RefreshRecord>,
    pub error: Option<ErrorInfo>,
    pub can_install: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub format: Format,
    pub tuf: Option<TufState>,
    pub source_status: Vec<SourceView>,
    pub platform: String,
    pub channel: Channel,
    pub sources: Vec<String>,
    pub key_ids: Vec<String>,
    pub sequence: Option<u64>,
    pub issued: Option<DateTime<Utc>>,
    pub expires: Option<DateTime<Utc>>,
    pub error: Option<String>,
    pub signed_by: Vec<String>,
    pub threshold: usize,
    pub keep_installers: usize,
    pub proxy: String,
    pub proxy_in_use: String,
    pub roots: crate::net::Roots,
    pub ca_file: Option<String>,
    pub start_menu: bool,
    pub start_menu_supported: bool,
    pub apps: Vec<AppView>,
    pub orphans: Vec<String>,
    pub source_configs: Vec<SourceConfig>,
    pub freshness: Freshness,
    pub publisher_keys: BTreeMap<String, Vec<String>>,
    pub known_keys: Vec<String>,
    pub external: External,
}

fn release_view(r: &Release, platform: &str) -> ReleaseView {
    let a = r.artifact_for(platform);
    ReleaseView {
        version: r.version.clone(),
        channel: r.channel,
        published: r.published,
        notes: r.notes.clone(),
        size: a.map(|a| a.size),
        kind: a.map(|a| a.kind.clone()),
        sha256: a.map(|a| a.sha256.clone()),
        publisher: a.and_then(|a| a.publisher.clone()),
        available: a.is_some(),
    }
}

fn installed_view(hub: &Hub, id: &str, inst: &Installed, now: DateTime<Utc>) -> AppView {
    let app_dir = hub.root().join("apps").join(id);
    AppView {
        id: id.to_string(),
        name: inst.name.clone().unwrap_or_else(|| id.to_string()),
        category: String::new(),
        summary: String::new(),
        homepage: String::new(),
        license: String::new(),
        latest: None,
        update: false,
        can_rollback: inst
            .previous
            .iter()
            .any(|v| app_dir.join(v.to_string()).is_dir()),
        can_launch: inst.entry.is_some(),
        installed: Some(inst.clone()),
        releases: vec![],
        in_catalog: false,
        files: hub.check_files(id, false, now).ok(),
        publisher_keys: PublisherKeys::Unrestricted,
    }
}

fn app_view(hub: &Hub, app: &App, signers: &[String], now: DateTime<Utc>) -> AppView {
    let platform = &hub.config.platform;
    let latest = app.latest(hub.config.channel, platform);
    let installed = hub.state.installed.get(&app.id).cloned();
    let mut releases: Vec<_> = app
        .releases
        .iter()
        .map(|r| release_view(r, platform))
        .collect();
    releases.sort_by(|a, b| b.version.cmp(&a.version));
    let app_dir = hub.root().join("apps").join(&app.id);
    AppView {
        id: app.id.clone(),
        name: app.name.clone(),
        category: app.category.clone(),
        summary: app.summary.clone(),
        homepage: app.homepage.clone(),
        license: app.license.clone(),
        update: matches!((&installed, latest), (Some(i), Some(l)) if l.version > i.version),
        can_rollback: installed.as_ref().is_some_and(|i| {
            i.previous
                .iter()
                .any(|v| app_dir.join(v.to_string()).is_dir())
        }),
        can_launch: installed.as_ref().is_some_and(|i| i.entry.is_some()),
        latest: latest.map(|r| release_view(r, platform)),
        files: installed
            .as_ref()
            .and_then(|_| hub.check_files(&app.id, false, now).ok()),
        installed,
        releases,
        in_catalog: true,
        publisher_keys: hub.config.publisher_check(&app.id, signers),
    }
}

fn freshness(
    hub: &Hub,
    res: Result<(), &Error>,
    expires: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Freshness {
    let verified_at = match (&hub.config.format, &hub.state.tuf) {
        (Format::Tuf, Some(t)) => Some(t.verified_at),
        (Format::Tuf, None) => None,
        _ => hub
            .config
            .urls()
            .iter()
            .filter_map(|u| hub.state.sources.get(u).and_then(|s| s.verified))
            .max(),
    };
    let last = hub.state.last_refresh.clone();
    let failed = last.as_ref().filter(|r| !r.ok);
    let state = match res {
        Ok(()) => match failed.and_then(|r| r.error.as_ref()) {
            Some(e) if matches!(e.code.as_str(), "OH-NETWORK" | "OH-IO" | "OH-NOT-FOUND") => {
                Fresh::Offline
            }
            Some(_) => Fresh::RefreshFailed,
            None => Fresh::Current,
        },
        Err(Error::Expired(_)) => Fresh::Expired,
        Err(Error::NotFound(_)) => Fresh::Missing,
        Err(_) => Fresh::Invalid,
    };
    Freshness {
        state,
        age_seconds: verified_at.map(|v| (now - v).num_seconds().max(0)),
        verified_at,
        expires: expires.or(match res {
            Err(Error::Expired(t)) => Some(*t),
            _ => None,
        }),
        error: match res {
            Err(e) => Some(e.info()),
            Ok(()) => failed.and_then(|r| r.error.clone()),
        },
        last_refresh: last,
        can_install: res.is_ok(),
    }
}

pub fn overview(hub: &Hub, now: DateTime<Utc>) -> Overview {
    let mut o = Overview {
        format: hub.config.format,
        tuf: hub.state.tuf.clone(),
        source_status: hub
            .config
            .sources
            .iter()
            .map(|s| SourceView {
                source: s.url.clone(),
                name: s.name.clone(),
                enabled: s.enabled,
                status: hub.state.sources.get(&s.url).cloned(),
            })
            .collect(),
        platform: hub.config.platform.clone(),
        channel: hub.config.channel,
        sources: hub.config.urls(),
        key_ids: hub
            .config
            .trusted_keys
            .iter()
            .map(|k| k.key_id.clone())
            .collect(),
        sequence: None,
        issued: None,
        expires: None,
        error: None,
        signed_by: vec![],
        threshold: hub.config.threshold,
        keep_installers: hub.config.keep_installers,
        proxy: hub.config.network.proxy.clone(),
        proxy_in_use: hub.config.network.proxy_label(),
        roots: hub.config.network.roots.clone(),
        ca_file: hub
            .config
            .network
            .ca_file
            .as_ref()
            .map(|p| p.display().to_string()),
        start_menu: hub.config.start_menu,
        start_menu_supported: cfg!(windows),
        apps: vec![],
        orphans: vec![],
        source_configs: hub.config.sources.clone(),
        freshness: freshness(hub, Ok(()), None, now),
        publisher_keys: hub.config.publisher_keys.clone(),
        known_keys: match (&hub.config.format, &hub.state.tuf) {
            (Format::Tuf, Some(t)) => t.targets.keys.clone(),
            _ => hub
                .config
                .trusted_keys
                .iter()
                .map(|k| k.key_id.clone())
                .collect(),
        },
        external: External {
            supported: false,
            reason: None,
            apps: vec![],
        },
    };
    let res = hub.catalog(now);
    let mut names: Vec<(String, String)> = vec![];
    match &res {
        Ok(v) => {
            let cat = &v.catalog;
            o.signed_by = v.key_ids.clone();
            o.sequence = Some(cat.sequence);
            o.issued = Some(cat.issued);
            o.expires = Some(cat.expires);
            o.apps = cat
                .apps
                .iter()
                .map(|a| app_view(hub, a, &v.key_ids, now))
                .collect();
            names = cat
                .apps
                .iter()
                .map(|a| (a.id.clone(), a.name.clone()))
                .collect();
            o.orphans = hub
                .state
                .installed
                .keys()
                .filter(|id| cat.app(id).is_none())
                .cloned()
                .collect();
        }
        Err(e) => {
            o.error = Some(crate::error::redact(&e.to_string()));
            o.orphans = hub.state.installed.keys().cloned().collect();
        }
    }
    for id in o.orphans.clone() {
        if let Some(inst) = hub.state.installed.get(&id) {
            o.apps.push(installed_view(hub, &id, inst, now));
        }
    }
    o.apps.sort_by_key(|a| a.name.to_lowercase());
    o.freshness = freshness(hub, res.as_ref().map(|_| ()), o.expires, now);
    o.external = crate::detect::external(&names);
    o
}
