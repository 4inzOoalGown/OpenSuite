use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Camera {
    pub position: [f64; 3],
    pub direction: [f64; 3],
    pub up: [f64; 3],
    pub fov: f64,
    #[serde(default)]
    pub aspect: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Plane {
    pub location: [f64; 3],
    pub direction: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Viewpoint {
    pub guid: String,
    pub camera: Option<Camera>,
    #[serde(default)]
    pub selection: Vec<String>,
    #[serde(default = "yes")]
    pub default_visibility: bool,
    #[serde(default)]
    pub exceptions: Vec<String>,
    #[serde(default)]
    pub coloring: Vec<(String, Vec<String>)>,
    #[serde(default)]
    pub clipping: Vec<Plane>,
    #[serde(default)]
    pub snapshot: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Comment {
    pub guid: String,
    pub date: String,
    pub author: String,
    pub text: String,
    #[serde(default)]
    pub viewpoint: Option<String>,
    #[serde(default)]
    pub modified_date: Option<String>,
    #[serde(default)]
    pub modified_author: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Issue {
    pub guid: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub topic_type: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assigned_to: String,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub stage: String,
    pub creation_date: String,
    pub creation_author: String,
    #[serde(default)]
    pub modified_date: Option<String>,
    #[serde(default)]
    pub modified_author: Option<String>,
    #[serde(default)]
    pub reference_links: Vec<String>,
    #[serde(default)]
    pub comments: Vec<Comment>,
    #[serde(default)]
    pub viewpoints: Vec<Viewpoint>,
    #[serde(default)]
    pub ifc_files: Vec<String>,
    #[serde(default)]
    pub clash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportReport {
    pub version: String,
    pub topics: usize,
    pub viewpoints: usize,
    pub comments: usize,
    pub snapshots: usize,
    pub warnings: Vec<String>,
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' && c != '\r' => {}
            c => o.push(c),
        }
    }
    o
}

fn el(out: &mut String, ind: usize, tag: &str, v: &str) {
    if !v.is_empty() {
        out.push_str(&format!("{}<{tag}>{}</{tag}>\n", "  ".repeat(ind), esc(v)));
    }
}

fn xyz(out: &mut String, ind: usize, tag: &str, p: [f64; 3]) {
    let pad = "  ".repeat(ind);
    out.push_str(&format!(
        "{pad}<{tag}>\n{pad}  <X>{}</X>\n{pad}  <Y>{}</Y>\n{pad}  <Z>{}</Z>\n{pad}</{tag}>\n",
        p[0], p[1], p[2]
    ));
}

fn vp_files(i: usize, vp: &Viewpoint) -> (String, String) {
    if i == 0 {
        ("viewpoint.bcfv".into(), "snapshot.png".into())
    } else {
        (format!("{}.bcfv", vp.guid), format!("{}.png", vp.guid))
    }
}

pub fn markup(issue: &Issue, v3: bool, snaps: &[bool]) -> String {
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Markup xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n");
    if !issue.ifc_files.is_empty() {
        o.push_str("  <Header>\n");
        if v3 {
            o.push_str("    <Files>\n");
        }
        for f in &issue.ifc_files {
            let pad = if v3 { "      " } else { "    " };
            o.push_str(&format!(
                "{pad}<File IsExternal=\"true\">\n{pad}  <Filename>{}</Filename>\n{pad}</File>\n",
                esc(f)
            ));
        }
        if v3 {
            o.push_str("    </Files>\n");
        }
        o.push_str("  </Header>\n");
    }
    let mut attrs = format!("Guid=\"{}\"", esc(&issue.guid));
    if !issue.topic_type.is_empty() || v3 {
        attrs.push_str(&format!(
            " TopicType=\"{}\"",
            esc(if issue.topic_type.is_empty() {
                "Issue"
            } else {
                &issue.topic_type
            })
        ));
    }
    if !issue.status.is_empty() || v3 {
        attrs.push_str(&format!(
            " TopicStatus=\"{}\"",
            esc(if issue.status.is_empty() {
                "Open"
            } else {
                &issue.status
            })
        ));
    }
    o.push_str(&format!("  <Topic {attrs}>\n"));
    if v3 {
        if !issue.reference_links.is_empty() {
            o.push_str("    <ReferenceLinks>\n");
            for r in &issue.reference_links {
                el(&mut o, 3, "ReferenceLink", r);
            }
            o.push_str("    </ReferenceLinks>\n");
        }
    } else {
        for r in &issue.reference_links {
            el(&mut o, 2, "ReferenceLink", r);
        }
    }
    el(&mut o, 2, "Title", &issue.title);
    el(&mut o, 2, "Priority", &issue.priority);
    if v3 {
        if !issue.labels.is_empty() {
            o.push_str("    <Labels>\n");
            for l in &issue.labels {
                el(&mut o, 3, "Label", l);
            }
            o.push_str("    </Labels>\n");
        }
    } else {
        for l in &issue.labels {
            el(&mut o, 2, "Labels", l);
        }
    }
    el(&mut o, 2, "CreationDate", &issue.creation_date);
    el(&mut o, 2, "CreationAuthor", &issue.creation_author);
    el(
        &mut o,
        2,
        "ModifiedDate",
        issue.modified_date.as_deref().unwrap_or(""),
    );
    el(
        &mut o,
        2,
        "ModifiedAuthor",
        issue.modified_author.as_deref().unwrap_or(""),
    );
    el(
        &mut o,
        2,
        "DueDate",
        issue.due_date.as_deref().unwrap_or(""),
    );
    el(&mut o, 2, "AssignedTo", &issue.assigned_to);
    el(&mut o, 2, "Stage", &issue.stage);
    el(&mut o, 2, "Description", &issue.description);
    let comment = |o: &mut String, c: &Comment, ind: usize| {
        let pad = "  ".repeat(ind);
        o.push_str(&format!("{pad}<Comment Guid=\"{}\">\n", esc(&c.guid)));
        el(o, ind + 1, "Date", &c.date);
        el(o, ind + 1, "Author", &c.author);
        el(o, ind + 1, "Comment", &c.text);
        if let Some(v) = &c.viewpoint {
            o.push_str(&format!("{pad}  <Viewpoint Guid=\"{}\" />\n", esc(v)));
        }
        el(
            o,
            ind + 1,
            "ModifiedDate",
            c.modified_date.as_deref().unwrap_or(""),
        );
        el(
            o,
            ind + 1,
            "ModifiedAuthor",
            c.modified_author.as_deref().unwrap_or(""),
        );
        o.push_str(&format!("{pad}</Comment>\n"));
    };
    let vps = |o: &mut String, ind: usize| {
        let pad = "  ".repeat(ind);
        for (i, vp) in issue.viewpoints.iter().enumerate() {
            let (vf, sf) = vp_files(i, vp);
            let tag = if v3 { "ViewPoint" } else { "Viewpoints" };
            o.push_str(&format!(
                "{pad}<{tag} Guid=\"{}\">\n{pad}  <Viewpoint>{}</Viewpoint>\n",
                esc(&vp.guid),
                vf
            ));
            if snaps.get(i).copied().unwrap_or(false) {
                o.push_str(&format!("{pad}  <Snapshot>{sf}</Snapshot>\n"));
            }
            o.push_str(&format!("{pad}</{tag}>\n"));
        }
    };
    if v3 {
        if !issue.comments.is_empty() {
            o.push_str("    <Comments>\n");
            for c in &issue.comments {
                comment(&mut o, c, 3);
            }
            o.push_str("    </Comments>\n");
        }
        if !issue.viewpoints.is_empty() {
            o.push_str("    <Viewpoints>\n");
            vps(&mut o, 3);
            o.push_str("    </Viewpoints>\n");
        }
        o.push_str("  </Topic>\n");
    } else {
        o.push_str("  </Topic>\n");
        for c in &issue.comments {
            comment(&mut o, c, 1);
        }
        vps(&mut o, 1);
    }
    o.push_str("</Markup>\n");
    o
}

pub fn visinfo(vp: &Viewpoint, v3: bool) -> String {
    let mut o = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<VisualizationInfo Guid=\"{}\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n  <Components>\n", esc(&vp.guid));
    if !vp.selection.is_empty() {
        o.push_str("    <Selection>\n");
        for g in &vp.selection {
            o.push_str(&format!("      <Component IfcGuid=\"{}\" />\n", esc(g)));
        }
        o.push_str("    </Selection>\n");
    }
    o.push_str(&format!(
        "    <Visibility DefaultVisibility=\"{}\">\n",
        vp.default_visibility
    ));
    if !vp.exceptions.is_empty() {
        o.push_str("      <Exceptions>\n");
        for g in &vp.exceptions {
            o.push_str(&format!("        <Component IfcGuid=\"{}\" />\n", esc(g)));
        }
        o.push_str("      </Exceptions>\n");
    }
    o.push_str("    </Visibility>\n");
    if !vp.coloring.is_empty() {
        o.push_str("    <Coloring>\n");
        for (c, gs) in &vp.coloring {
            o.push_str(&format!("      <Color Color=\"{}\">\n", esc(c)));
            for g in gs {
                o.push_str(&format!("        <Component IfcGuid=\"{}\" />\n", esc(g)));
            }
            o.push_str("      </Color>\n");
        }
        o.push_str("    </Coloring>\n");
    }
    o.push_str("  </Components>\n");
    if let Some(c) = &vp.camera {
        o.push_str("  <PerspectiveCamera>\n");
        xyz(&mut o, 2, "CameraViewPoint", c.position);
        xyz(&mut o, 2, "CameraDirection", c.direction);
        xyz(&mut o, 2, "CameraUpVector", c.up);
        o.push_str(&format!("    <FieldOfView>{}</FieldOfView>\n", c.fov));
        if v3 {
            o.push_str(&format!(
                "    <AspectRatio>{}</AspectRatio>\n",
                c.aspect.unwrap_or(1.0)
            ));
        }
        o.push_str("  </PerspectiveCamera>\n");
    }
    if !vp.clipping.is_empty() {
        o.push_str("  <ClippingPlanes>\n");
        for p in &vp.clipping {
            o.push_str("    <ClippingPlane>\n");
            xyz(&mut o, 3, "Location", p.location);
            xyz(&mut o, 3, "Direction", p.direction);
            o.push_str("    </ClippingPlane>\n");
        }
        o.push_str("  </ClippingPlanes>\n");
    }
    o.push_str("</VisualizationInfo>\n");
    o
}

pub fn export(
    issues: &[Issue],
    version: &str,
    project_name: &str,
    snapshot: &dyn Fn(&str) -> Option<Vec<u8>>,
    out: &std::path::Path,
) -> Result<usize, String> {
    let v3 = match version {
        "3.0" => true,
        "2.1" => false,
        v => return Err(format!("unsupported BCF version {v}")),
    };
    let tmp = out.with_extension("bcf.part");
    let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(file);
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let w =
        |z: &mut zip::ZipWriter<std::fs::File>, name: &str, data: &[u8]| -> Result<(), String> {
            z.start_file(name, opt).map_err(|e| e.to_string())?;
            z.write_all(data).map_err(|e| e.to_string())
        };
    let ver = if v3 {
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Version VersionId=\"3.0\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" />\n".to_string()
    } else {
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Version VersionId=\"2.1\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n  <DetailedVersion>2.1</DetailedVersion>\n</Version>\n".to_string()
    };
    w(&mut z, "bcf.version", ver.as_bytes())?;
    let pguid = crate::service::new_guid();
    let proj = if v3 {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ProjectInfo xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n  <Project ProjectId=\"{pguid}\">\n    <Name>{}</Name>\n  </Project>\n</ProjectInfo>\n", esc(project_name))
    } else {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ProjectExtension xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n  <Project ProjectId=\"{pguid}\">\n    <Name>{}</Name>\n  </Project>\n  <ExtensionSchema></ExtensionSchema>\n</ProjectExtension>\n", esc(project_name))
    };
    w(&mut z, "project.bcfp", proj.as_bytes())?;
    if v3 {
        let mut ext = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Extensions xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n");
        let mut list = |tag: &str, item: &str, vals: Vec<&str>| {
            let mut v: Vec<&str> = vals.into_iter().filter(|x| !x.is_empty()).collect();
            v.sort();
            v.dedup();
            if !v.is_empty() {
                ext.push_str(&format!("  <{tag}>\n"));
                for x in v {
                    ext.push_str(&format!("    <{item}>{}</{item}>\n", esc(x)));
                }
                ext.push_str(&format!("  </{tag}>\n"));
            }
        };
        let mut types: Vec<&str> = issues.iter().map(|i| i.topic_type.as_str()).collect();
        types.extend(["Issue", "Clash"]);
        list("TopicTypes", "TopicType", types);
        let mut st: Vec<&str> = issues.iter().map(|i| i.status.as_str()).collect();
        st.extend(["Open", "In Progress", "Resolved", "Closed"]);
        list("TopicStatuses", "TopicStatus", st);
        list(
            "Priorities",
            "Priority",
            issues.iter().map(|i| i.priority.as_str()).collect(),
        );
        list(
            "TopicLabels",
            "TopicLabel",
            issues
                .iter()
                .flat_map(|i| i.labels.iter().map(|x| x.as_str()))
                .collect(),
        );
        list(
            "Users",
            "User",
            issues
                .iter()
                .flat_map(|i| [i.creation_author.as_str(), i.assigned_to.as_str()])
                .collect(),
        );
        ext.push_str("</Extensions>\n");
        w(&mut z, "extensions.xml", ext.as_bytes())?;
    }
    for issue in issues {
        let snaps: Vec<Option<Vec<u8>>> = issue
            .viewpoints
            .iter()
            .map(|v| v.snapshot.as_deref().and_then(snapshot))
            .collect();
        let has: Vec<bool> = snaps.iter().map(Option::is_some).collect();
        w(
            &mut z,
            &format!("{}/markup.bcf", issue.guid),
            markup(issue, v3, &has).as_bytes(),
        )?;
        for (i, vp) in issue.viewpoints.iter().enumerate() {
            let (vf, sf) = vp_files(i, vp);
            w(
                &mut z,
                &format!("{}/{vf}", issue.guid),
                visinfo(vp, v3).as_bytes(),
            )?;
            if let Some(png) = &snaps[i] {
                w(&mut z, &format!("{}/{sf}", issue.guid), png)?;
            }
        }
    }
    z.finish().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())?;
    Ok(issues.len())
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(a, _)| a == k)
            .map(|(_, v)| v.as_str())
    }
    pub fn child(&self, k: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == k)
    }
    pub fn all<'a>(&'a self, k: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == k)
    }
    pub fn text_of(&self, k: &str) -> String {
        self.child(k)
            .map(|c| c.text.trim().to_string())
            .unwrap_or_default()
    }
}

pub fn parse_xml(data: &[u8]) -> Result<Node, String> {
    let mut r = Reader::from_reader(data);
    r.config_mut().trim_text(false);
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut buf = Vec::new();
    let local = |n: &str| -> String { n.rsplit(':').next().unwrap_or(n).to_string() };
    let attrs = |e: &quick_xml::events::BytesStart| -> Result<Vec<(String, String)>, String> {
        let mut v = Vec::new();
        for a in e.attributes() {
            let a = a.map_err(|e| e.to_string())?;
            let k = local(a.key.as_ref());
            let val = a
                .normalized_value(quick_xml::XmlVersion::default())
                .map_err(|e| e.to_string())?
                .to_string();
            v.push((k, val));
        }
        Ok(v)
    };
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => stack.push(Node {
                name: local(e.name().as_ref()),
                attrs: attrs(&e)?,
                ..Default::default()
            }),
            Ok(Event::Empty(e)) => {
                let n = Node {
                    name: local(e.name().as_ref()),
                    attrs: attrs(&e)?,
                    ..Default::default()
                };
                stack.last_mut().ok_or("bad xml")?.children.push(n);
            }
            Ok(Event::End(_)) => {
                let n = stack.pop().ok_or("bad xml")?;
                stack.last_mut().ok_or("unbalanced xml")?.children.push(n);
            }
            Ok(Event::Text(t)) => {
                let s = t.xml10_content();
                let s = quick_xml::escape::unescape(&s).map_err(|e| e.to_string())?;
                if let Some(n) = stack.last_mut() {
                    n.text.push_str(&s);
                }
            }
            Ok(Event::CData(t)) => {
                if let Some(n) = stack.last_mut() {
                    n.text.push_str(&t.xml10_content());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                let name = e.to_string();
                let s = match name.as_str() {
                    "amp" => "&".to_string(),
                    "lt" => "<".to_string(),
                    "gt" => ">".to_string(),
                    "quot" => "\"".to_string(),
                    "apos" => "'".to_string(),
                    n if n.starts_with("#x") => u32::from_str_radix(&n[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(String::from)
                        .unwrap_or_default(),
                    n if n.starts_with('#') => n[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(String::from)
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                if let Some(n) = stack.last_mut() {
                    n.text.push_str(&s);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("XML error at {}: {e}", r.buffer_position())),
        }
        buf.clear();
    }
    if stack.len() != 1 {
        return Err("unclosed XML elements".into());
    }
    let mut root = stack.pop().unwrap_or_default();
    root.children
        .pop()
        .ok_or_else(|| "empty XML document".to_string())
}

fn xyz_of(n: Option<&Node>) -> Option<[f64; 3]> {
    let n = n?;
    Some([
        n.text_of("X").parse().ok()?,
        n.text_of("Y").parse().ok()?,
        n.text_of("Z").parse().ok()?,
    ])
}

fn comps(n: Option<&Node>) -> Vec<String> {
    n.map(|n| {
        n.all("Component")
            .filter_map(|c| c.attr("IfcGuid").map(str::to_string))
            .collect()
    })
    .unwrap_or_default()
}

pub fn parse_visinfo(data: &[u8], guid: &str, warn: &mut Vec<String>) -> Result<Viewpoint, String> {
    let root = parse_xml(data)?;
    if root.name != "VisualizationInfo" {
        return Err(format!("expected VisualizationInfo, found {}", root.name));
    }
    let mut vp = Viewpoint {
        guid: root.attr("Guid").unwrap_or(guid).to_string(),
        default_visibility: true,
        ..Default::default()
    };
    if let Some(c) = root.child("Components") {
        vp.selection = comps(c.child("Selection"));
        if let Some(v) = c.child("Visibility") {
            vp.default_visibility = v
                .attr("DefaultVisibility")
                .map(|x| x != "false")
                .unwrap_or(true);
            vp.exceptions = comps(v.child("Exceptions"));
        }
        if let Some(col) = c.child("Coloring") {
            for k in col.all("Color") {
                vp.coloring.push((
                    k.attr("Color").unwrap_or("").to_string(),
                    k.all("Component")
                        .filter_map(|x| x.attr("IfcGuid").map(str::to_string))
                        .collect(),
                ));
            }
        }
    }
    if let Some(p) = root.child("PerspectiveCamera") {
        let cam = (|| {
            Some(Camera {
                position: xyz_of(p.child("CameraViewPoint"))?,
                direction: xyz_of(p.child("CameraDirection"))?,
                up: xyz_of(p.child("CameraUpVector"))?,
                fov: p.text_of("FieldOfView").parse().ok()?,
                aspect: p.text_of("AspectRatio").parse().ok(),
            })
        })();
        if cam.is_none() {
            warn.push(format!(
                "viewpoint {}: incomplete PerspectiveCamera ignored",
                vp.guid
            ));
        }
        vp.camera = cam;
    } else if root.child("OrthogonalCamera").is_some() {
        warn.push(format!(
            "viewpoint {}: OrthogonalCamera not supported, camera ignored",
            vp.guid
        ));
    }
    if let Some(cp) = root.child("ClippingPlanes") {
        for p in cp.all("ClippingPlane") {
            if let (Some(l), Some(d)) = (xyz_of(p.child("Location")), xyz_of(p.child("Direction")))
            {
                vp.clipping.push(Plane {
                    location: l,
                    direction: d,
                });
            }
        }
    }
    for k in ["Lines", "Bitmaps", "Bitmap"] {
        if root.child(k).is_some() {
            warn.push(format!("viewpoint {}: {k} not supported, ignored", vp.guid));
        }
    }
    Ok(vp)
}

pub fn import(
    path: &std::path::Path,
    store_snapshot: &mut dyn FnMut(&str, &[u8]) -> Option<String>,
) -> Result<(Vec<Issue>, ImportReport), String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("not a BCF zip: {e}"))?;
    let mut rep = ImportReport::default();
    let read = |z: &mut zip::ZipArchive<std::fs::File>, name: &str| -> Option<Vec<u8>> {
        let mut e = z.by_name(name).ok()?;
        if e.size() > 64 * 1024 * 1024 {
            return None;
        }
        let mut v = Vec::new();
        e.read_to_end(&mut v).ok()?;
        Some(v)
    };
    let names: Vec<String> = z
        .file_names()
        .filter_map(|r| r.ok().map(|s| s.to_string()))
        .collect();
    let version = match read(&mut z, "bcf.version") {
        Some(v) => parse_xml(&v)?.attr("VersionId").unwrap_or("").to_string(),
        None => {
            rep.warnings.push("bcf.version missing: read as 2.1".into());
            "2.1".into()
        }
    };
    if version != "2.1" && version != "3.0" {
        rep.warnings.push(format!(
            "BCF version {version} not supported: read with 2.1/3.0 rules"
        ));
    }
    rep.version = version.clone();
    let mut topics: Vec<String> = names
        .iter()
        .filter(|n| n.ends_with("/markup.bcf"))
        .cloned()
        .collect();
    topics.sort();
    let mut issues = Vec::new();
    for mpath in topics {
        let folder = mpath.trim_end_matches("markup.bcf").to_string();
        let data = read(&mut z, &mpath).ok_or_else(|| format!("{mpath}: cannot read"))?;
        let root = parse_xml(&data).map_err(|e| format!("{mpath}: {e}"))?;
        if root.name != "Markup" {
            return Err(format!("{mpath}: expected Markup, found {}", root.name));
        }
        let Some(t) = root.child("Topic") else {
            rep.warnings.push(format!("{mpath}: no Topic, skipped"));
            continue;
        };
        let guid = t
            .attr("Guid")
            .map(str::to_string)
            .unwrap_or_else(|| folder.trim_end_matches('/').to_string());
        let title = t.text_of("Title");
        if title.is_empty() {
            rep.warnings.push(format!("{mpath}: Title missing"));
        }
        let mut labels: Vec<String> = t
            .all("Labels")
            .map(|l| l.text.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect();
        if let Some(ls) = t.child("Labels") {
            labels.extend(ls.all("Label").map(|l| l.text.trim().to_string()));
        }
        let comment_parent = t.child("Comments").unwrap_or(&root);
        let comments: Vec<Comment> = comment_parent
            .all("Comment")
            .map(|c| Comment {
                guid: c.attr("Guid").unwrap_or("").to_string(),
                date: c.text_of("Date"),
                author: c.text_of("Author"),
                text: c.text_of("Comment"),
                viewpoint: c
                    .child("Viewpoint")
                    .and_then(|v| v.attr("Guid"))
                    .map(str::to_string),
                modified_date: Some(c.text_of("ModifiedDate")).filter(|x| !x.is_empty()),
                modified_author: Some(c.text_of("ModifiedAuthor")).filter(|x| !x.is_empty()),
            })
            .collect();
        let vp_parent = t.child("Viewpoints").unwrap_or(&root);
        let mut viewpoints = Vec::new();
        let vp_nodes: Vec<&Node> = vp_parent
            .all("ViewPoint")
            .chain(
                vp_parent
                    .all("Viewpoints")
                    .filter(|n| n.attr("Guid").is_some()),
            )
            .collect();
        for v in vp_nodes {
            let vg = v.attr("Guid").unwrap_or("").to_string();
            let file = v.text_of("Viewpoint");
            let file = if file.is_empty() {
                "viewpoint.bcfv".to_string()
            } else {
                file
            };
            let Some(xml) = read(&mut z, &format!("{folder}{file}")) else {
                rep.warnings
                    .push(format!("{folder}{file}: missing viewpoint file"));
                continue;
            };
            let mut vp = parse_visinfo(&xml, &vg, &mut rep.warnings)
                .map_err(|e| format!("{folder}{file}: {e}"))?;
            if !vg.is_empty() {
                vp.guid = vg;
            }
            let snap = v.text_of("Snapshot");
            if !snap.is_empty() {
                if let Some(png) = read(&mut z, &format!("{folder}{snap}")) {
                    if png.starts_with(b"\x89PNG") || png.starts_with(&[0xFF, 0xD8]) {
                        vp.snapshot = store_snapshot(&vp.guid, &png);
                        rep.snapshots += 1;
                    } else {
                        rep.warnings
                            .push(format!("{folder}{snap}: not a PNG/JPEG, ignored"));
                    }
                }
            }
            viewpoints.push(vp);
        }
        let ifc_files: Vec<String> = root
            .child("Header")
            .map(|h| {
                let fp = h.child("Files").unwrap_or(h);
                fp.all("File")
                    .map(|f| f.text_of("Filename"))
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        rep.topics += 1;
        rep.viewpoints += viewpoints.len();
        rep.comments += comments.len();
        issues.push(Issue {
            guid,
            title,
            description: t.text_of("Description"),
            topic_type: t.attr("TopicType").unwrap_or("").to_string(),
            status: t.attr("TopicStatus").unwrap_or("").to_string(),
            priority: t.text_of("Priority"),
            labels,
            assigned_to: t.text_of("AssignedTo"),
            due_date: Some(t.text_of("DueDate")).filter(|x| !x.is_empty()),
            stage: t.text_of("Stage"),
            creation_date: t.text_of("CreationDate"),
            creation_author: t.text_of("CreationAuthor"),
            modified_date: Some(t.text_of("ModifiedDate")).filter(|x| !x.is_empty()),
            modified_author: Some(t.text_of("ModifiedAuthor")).filter(|x| !x.is_empty()),
            reference_links: t
                .all("ReferenceLink")
                .chain(
                    t.child("ReferenceLinks")
                        .into_iter()
                        .flat_map(|r| r.all("ReferenceLink")),
                )
                .map(|r| r.text.trim().to_string())
                .collect(),
            comments,
            viewpoints,
            ifc_files,
            clash: None,
        });
    }
    Ok((issues, rep))
}
