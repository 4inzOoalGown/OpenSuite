use crate::catalog::Photo;
use crate::Result;
use std::path::{Path, PathBuf};

pub fn sidecar(original: &Path) -> PathBuf {
    original.with_extension("xmp")
}

fn esc(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn label(l: &str) -> &'static str {
    match l {
        "red" => "Red",
        "yellow" => "Yellow",
        "green" => "Green",
        "blue" => "Blue",
        "purple" => "Purple",
        _ => "",
    }
}

pub fn packet(p: &Photo) -> String {
    let rating = if p.flag == -1 { -1 } else { p.rating };
    let mut attrs = format!(
        "\n    xmp:Rating=\"{rating}\"\n    xmp:CreatorTool=\"OpenPhoto {}\"",
        env!("CARGO_PKG_VERSION")
    );
    let l = label(&p.label);
    if !l.is_empty() {
        attrs += &format!("\n    xmp:Label=\"{l}\"");
    }
    let mut body = String::new();
    let alt = |tag: &str, v: &str| {
        format!(
            "   <dc:{tag}>\n    <rdf:Alt>\n     <rdf:li xml:lang=\"x-default\">{}</rdf:li>\n    </rdf:Alt>\n   </dc:{tag}>\n",
            esc(v)
        )
    };
    if !p.title.is_empty() {
        body += &alt("title", &p.title);
    }
    if !p.caption.is_empty() {
        body += &alt("description", &p.caption);
    }
    if !p.keywords.is_empty() {
        body += "   <dc:subject>\n    <rdf:Bag>\n";
        for k in &p.keywords {
            body += &format!("     <rdf:li>{}</rdf:li>\n", esc(k));
        }
        body += "    </rdf:Bag>\n   </dc:subject>\n";
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    xmlns:dc=\"http://purl.org/dc/elements/1.1/\"{attrs}>\n{body}  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n"
    )
}

pub fn write(p: &Photo, overwrite: bool) -> Result<PathBuf> {
    let path = sidecar(Path::new(&p.path));
    let bytes = packet(p);
    if overwrite {
        crate::write_atomic(&path, bytes.as_bytes())?;
    } else {
        crate::write_new(&path, bytes.as_bytes())?;
    }
    Ok(path)
}
