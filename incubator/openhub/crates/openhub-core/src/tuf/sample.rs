use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{Duration, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};

use super::dev::{DevRepo, Options, Opts};
use super::{CatalogDocument, CATALOG_SCHEMA, CATALOG_TARGET};
use crate::catalog::{App, Artifact, ArtifactKind, Channel, Release};
use crate::error::Result;

pub const PLATFORMS: [&str; 6] = [
    "linux-x86_64",
    "linux-aarch64",
    "windows-x86_64",
    "windows-aarch64",
    "macos-x86_64",
    "macos-aarch64",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleInfo {
    pub warning: String,
    pub repository: String,
    pub root_file: String,
    pub expired_repository: String,
    pub expired_root_file: String,
    pub apps: Vec<SampleApp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleApp {
    pub id: String,
    pub versions: Vec<String>,
    pub note: String,
}

struct Pkg {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    summary: &'static str,
    releases: Vec<(&'static str, Channel, i64, &'static str)>,
    kind: ArtifactKind,
    tampered: bool,
}

fn packages() -> Vec<Pkg> {
    vec![
        Pkg {
            id: "sample-notes",
            name: "Sample Notes",
            category: "professional",
            summary: "Controlled test package: text file and placeholder script",
            releases: vec![
                (
                    "1.0.0",
                    Channel::Stable,
                    40,
                    "First controlled test release.",
                ),
                (
                    "1.1.0",
                    Channel::Stable,
                    12,
                    "Second controlled test release: changed README text.",
                ),
                (
                    "2.0.0-beta.1",
                    Channel::Experimental,
                    3,
                    "Experimental controlled test release.",
                ),
            ],
            kind: ArtifactKind::Zip,
            tampered: false,
        },
        Pkg {
            id: "sample-tools",
            name: "Sample Tools",
            category: "engineering",
            summary: "Controlled test package with two versions",
            releases: vec![
                (
                    "0.1.0",
                    Channel::Stable,
                    30,
                    "Controlled test release 0.1.0.",
                ),
                (
                    "0.2.0",
                    Channel::Stable,
                    5,
                    "Controlled test release 0.2.0.",
                ),
            ],
            kind: ArtifactKind::Zip,
            tampered: false,
        },
        Pkg {
            id: "sample-viewer",
            name: "Sample Viewer",
            category: "system",
            summary: "Controlled test package with one version",
            releases: vec![(
                "0.5.0",
                Channel::Stable,
                8,
                "Controlled test release 0.5.0.",
            )],
            kind: ArtifactKind::Zip,
            tampered: false,
        },
        Pkg {
            id: "sample-installer",
            name: "Sample Installer",
            category: "system",
            summary: "Controlled test placeholder for an installer package (never executed)",
            releases: vec![(
                "1.0.0",
                Channel::Stable,
                6,
                "Placeholder bytes, not a real installer.",
            )],
            kind: ArtifactKind::Msi,
            tampered: false,
        },
        Pkg {
            id: "sample-tampered",
            name: "Sample Tampered",
            category: "security",
            summary: "Controlled test package whose served file differs from the signed hash",
            releases: vec![(
                "1.0.0",
                Channel::Stable,
                2,
                "The download is altered on purpose and must be refused.",
            )],
            kind: ArtifactKind::Zip,
            tampered: true,
        },
    ]
}

pub fn package_zip(id: &str, version: &str) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        let files: [(&str, String, u32); 3] = [
            (
                "README.txt",
                format!("OpenHub controlled test package {id} {version}.\nIt contains no program code from any vendor.\n"),
                0o644,
            ),
            (
                "bin/run.sh",
                format!("#!/bin/sh\necho \"OpenHub test placeholder {id} {version}\"\n"),
                0o755,
            ),
            (
                "data/placeholder.txt",
                format!("placeholder data for {id} {version}\n"),
                0o644,
            ),
        ];
        for (name, data, mode) in files {
            let opts = zip::write::SimpleFileOptions::default().unix_permissions(mode);
            if w.start_file(name, opts).is_err() || w.write_all(data.as_bytes()).is_err() {
                break;
            }
        }
        let _ = w.finish();
    }
    buf.into_inner()
}

fn installer_bytes(id: &str, version: &str) -> Vec<u8> {
    format!("OpenHub controlled test placeholder for {id} {version}. Not an installer; OpenHub never runs it.\n").into_bytes()
}

fn platforms() -> Vec<String> {
    let mut p: Vec<String> = PLATFORMS.iter().map(|s| s.to_string()).collect();
    let cur = crate::hub::current_platform();
    if !p.contains(&cur) {
        p.push(cur);
    }
    p
}

fn build_repo(dir: &Path, extra: &[(&str, &str)], expired: bool) -> Result<DevRepo> {
    std::fs::create_dir_all(dir)?;
    let mut repo = DevRepo::create(dir, Options::default())?;
    let now = Utc::now();
    let mut apps = vec![];
    for p in packages() {
        let mut releases = vec![];
        let mut versions: Vec<(&str, Channel, i64, &str)> = p.releases.clone();
        for (id, v) in extra {
            if *id == p.id {
                versions.push((
                    v,
                    Channel::Stable,
                    0,
                    "Controlled test release published by the update step.",
                ));
            }
        }
        for (v, channel, days, notes) in versions {
            let (name, data) = match p.kind {
                ArtifactKind::Zip => (format!("{}-{v}.zip", p.id), package_zip(p.id, v)),
                _ => (format!("{}-{v}.msi", p.id), installer_bytes(p.id, v)),
            };
            repo.add_target(&name, &data)?;
            if p.tampered {
                let t = &repo.targets[&name];
                let file = repo.targets_dir().join(format!("{}.{name}", t.sha256));
                let mut bad = data.clone();
                if let Some(b) = bad.iter_mut().rev().nth(30) {
                    *b ^= 0x20;
                }
                std::fs::write(file, bad)?;
            }
            let sha = crate::digest::sha256_hex(&data);
            let artifacts = platforms()
                .into_iter()
                .map(|plat| Artifact {
                    entry: (p.kind == ArtifactKind::Zip && !plat.starts_with("windows"))
                        .then(|| "bin/run.sh".to_string()),
                    platform: plat,
                    kind: p.kind.clone(),
                    url: name.clone(),
                    size: data.len() as u64,
                    sha256: sha.clone(),
                    publisher: None,
                })
                .collect();
            releases.push(Release {
                version: Version::parse(v).map_err(|e| crate::Error::Invalid(e.to_string()))?,
                channel,
                published: now - Duration::days(days),
                notes: notes.to_string(),
                artifacts,
            });
        }
        apps.push(App {
            id: p.id.into(),
            name: p.name.into(),
            category: p.category.into(),
            summary: p.summary.into(),
            homepage: String::new(),
            license: "Apache-2.0".into(),
            releases,
        });
    }
    let doc = CatalogDocument {
        schema: CATALOG_SCHEMA,
        issued: now - Duration::hours(1),
        apps,
    };
    repo.add_target(CATALOG_TARGET, &serde_json::to_vec_pretty(&doc)?)?;
    repo.write_targets(Opts::default())?;
    repo.write_snapshot(Opts::default())?;
    if expired {
        repo.write_timestamp(Opts::expires(now - Duration::hours(1)))?;
    } else {
        repo.write_timestamp(Opts::default())?;
    }
    Ok(repo)
}

pub fn build(dir: &Path) -> Result<SampleInfo> {
    let valid = build_repo(&dir.join("valid"), &[], false)?;
    let expired = build_repo(&dir.join("expired"), &[], true)?;
    let info = SampleInfo {
        warning: valid.warning.clone(),
        repository: valid.source(),
        root_file: valid.root_file(1).display().to_string(),
        expired_repository: expired.source(),
        expired_root_file: expired.root_file(1).display().to_string(),
        apps: packages()
            .iter()
            .map(|p| SampleApp {
                id: p.id.into(),
                versions: p.releases.iter().map(|r| r.0.to_string()).collect(),
                note: if p.tampered {
                    "served file differs from the signed hash".into()
                } else if p.kind != ArtifactKind::Zip {
                    "placeholder installer, download and verify only".into()
                } else {
                    "zip with README.txt, bin/run.sh placeholder and data/placeholder.txt".into()
                },
            })
            .collect(),
    };
    std::fs::write(dir.join("sample.json"), serde_json::to_vec_pretty(&info)?)?;
    Ok(info)
}

pub fn publish_update(dir: &Path, id: &str, version: &str) -> Result<()> {
    let valid = dir.join("valid");
    let mut repo = DevRepo::open(&valid)?;
    let data = package_zip(id, version);
    let name = format!("{id}-{version}.zip");
    repo.add_target(&name, &data)?;
    let bytes = repo.current_target(CATALOG_TARGET)?;
    let mut doc: CatalogDocument = serde_json::from_slice(&bytes)?;
    let sha = crate::digest::sha256_hex(&data);
    let app = doc
        .apps
        .iter_mut()
        .find(|a| a.id == id)
        .ok_or_else(|| crate::Error::NotFound(format!("sample app {id}")))?;
    app.releases.push(Release {
        version: Version::parse(version).map_err(|e| crate::Error::Invalid(e.to_string()))?,
        channel: Channel::Stable,
        published: Utc::now(),
        notes: format!("Controlled test release {version} published by the update step."),
        artifacts: platforms()
            .into_iter()
            .map(|plat| Artifact {
                entry: (!plat.starts_with("windows")).then(|| "bin/run.sh".to_string()),
                platform: plat,
                kind: ArtifactKind::Zip,
                url: name.clone(),
                size: data.len() as u64,
                sha256: sha.clone(),
                publisher: None,
            })
            .collect(),
    });
    doc.issued = Utc::now() - Duration::minutes(1);
    repo.add_target(CATALOG_TARGET, &serde_json::to_vec_pretty(&doc)?)?;
    repo.publish()
}

pub fn expire_timestamp(dir: &Path, seconds: i64) -> Result<chrono::DateTime<Utc>> {
    let mut repo = DevRepo::open(&dir.join("valid"))?;
    let at = Utc::now() + Duration::seconds(seconds);
    repo.write_timestamp(Opts::expires(at))?;
    Ok(at)
}

pub fn repository(dir: &Path) -> PathBuf {
    dir.join("valid").join("repo")
}
