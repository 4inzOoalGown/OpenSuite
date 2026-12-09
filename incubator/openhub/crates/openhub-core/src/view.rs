use chrono::{DateTime, Utc};
use semver::Version;
use serde::Serialize;

use crate::catalog::{App, ArtifactKind, Channel, Release};
use crate::hub::{Format, Hub, Installed, SourceStatus};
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
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceView {
    pub source: String,
    pub status: Option<SourceStatus>,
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

fn app_view(hub: &Hub, app: &App) -> AppView {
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
        installed,
        releases,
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
                source: s.clone(),
                status: hub.state.sources.get(s).cloned(),
            })
            .collect(),
        platform: hub.config.platform.clone(),
        channel: hub.config.channel,
        sources: hub.config.sources.clone(),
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
    };
    match hub.catalog(now) {
        Ok(v) => {
            let cat = &v.catalog;
            o.signed_by = v.key_ids.clone();
            o.sequence = Some(cat.sequence);
            o.issued = Some(cat.issued);
            o.expires = Some(cat.expires);
            o.apps = cat.apps.iter().map(|a| app_view(hub, a)).collect();
            o.apps.sort_by_key(|a| a.name.to_lowercase());
            o.orphans = hub
                .state
                .installed
                .keys()
                .filter(|id| cat.app(id).is_none())
                .cloned()
                .collect();
        }
        Err(e) => {
            o.error = Some(e.to_string());
            o.orphans = hub.state.installed.keys().cloned().collect();
        }
    }
    o
}
