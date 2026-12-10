use super::{Extracted, Src};
use serde_json::{json, Map, Value};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey};
use symphonia::core::probe::{Hint, ProbeResult};

fn probe(format: &str, src: &Src) -> Result<ProbeResult, String> {
    let source: Box<dyn MediaSource> = match src {
        Src::Mem(_) => Box::new(src.cursor().ok_or("no data")?),
        Src::File(p) => Box::new(std::fs::File::open(p).map_err(|e| e.to_string())?),
    };
    let mss = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    hint.with_extension(format);
    symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("not a readable {format} stream: {e}"))
}

fn tag_name(k: StandardTagKey) -> Option<&'static str> {
    Some(match k {
        StandardTagKey::TrackTitle => "title",
        StandardTagKey::Artist => "artist",
        StandardTagKey::AlbumArtist => "album_artist",
        StandardTagKey::Album => "album",
        StandardTagKey::Genre => "genre",
        StandardTagKey::Date => "date",
        StandardTagKey::Comment => "comment",
        StandardTagKey::Composer => "composer",
        StandardTagKey::Copyright => "copyright",
        StandardTagKey::License => "license",
        StandardTagKey::TrackNumber => "track",
        StandardTagKey::Encoder => "encoder",
        StandardTagKey::Url => "url",
        _ => return None,
    })
}

fn collect(rev: &MetadataRevision, m: &mut Map<String, Value>) {
    for t in rev.tags() {
        let key = t
            .std_key
            .and_then(tag_name)
            .map(str::to_string)
            .unwrap_or_else(|| t.key.clone());
        let v = t.value.to_string();
        let v = v.trim();
        if key.is_empty() || v.is_empty() || v.len() > 2000 {
            continue;
        }
        m.entry(key).or_insert(Value::String(v.to_string()));
    }
}

fn track_id(format: &dyn FormatReader) -> Result<u32, String> {
    format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .map(|t| t.id)
        .ok_or_else(|| "no audio track".to_string())
}

pub fn extract(format: &str, src: &Src) -> Result<Extracted, String> {
    let mut probed = probe(format, src)?;
    let mut tags = Map::new();
    if let Some(m) = probed.metadata.get() {
        if let Some(r) = m.current() {
            collect(r, &mut tags);
        }
    }
    if let Some(r) = probed.format.metadata().current() {
        collect(r, &mut tags);
    }
    let id = track_id(probed.format.as_ref())?;
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.id == id)
        .ok_or("no audio track")?
        .clone();
    let cp = &track.codec_params;
    let sr = cp.sample_rate.ok_or("sample rate unknown")?;
    if sr == 0 {
        return Err("sample rate is zero".into());
    }
    let mut frames = cp.n_frames;
    if frames.is_none() {
        let mut n: u64 = 0;
        let mut packets = 0u64;
        loop {
            match probed.format.next_packet() {
                Ok(p) if p.track_id() == id => {
                    n += p.dur;
                    packets += 1;
                }
                Ok(_) => {}
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(SymError::ResetRequired) => break,
                Err(e) => return Err(format!("stream error after {packets} packets: {e}")),
            }
        }
        if packets == 0 {
            return Err("no audio packets".into());
        }
        frames = Some(n);
    }
    let codec = symphonia::default::get_codecs()
        .get_codec(cp.codec)
        .map(|d| d.short_name)
        .unwrap_or("unknown");
    let mut x = Extracted {
        sample_rate: Some(sr),
        channels: cp.channels.map(|c| c.count() as u32),
        duration_ms: frames.map(|f| (f as u128 * 1000 / sr as u128) as i64),
        ..Default::default()
    };
    x.meta.insert("codec".into(), json!(codec));
    if let Some(b) = cp.bits_per_sample {
        x.meta.insert("bits_per_sample".into(), json!(b));
    }
    if let Some(f) = frames {
        x.meta.insert("frames".into(), json!(f));
    }
    for k in ["title", "artist", "album", "genre", "comment", "composer"] {
        if let Some(Value::String(v)) = tags.get(k) {
            x.fields.push(v.clone());
        }
    }
    if !tags.is_empty() {
        x.meta.insert("tags".into(), Value::Object(tags));
    }
    Ok(x)
}

pub fn peaks(format: &str, src: &Src, cols: usize) -> Result<Vec<(f32, f32)>, String> {
    let mut probed = probe(format, src)?;
    let id = track_id(probed.format.as_ref())?;
    let params = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.id == id)
        .ok_or("no audio track")?
        .codec_params
        .clone();
    let mut dec = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|e| format!("no decoder: {e}"))?;
    let mut block = 1usize;
    let mut acc: Vec<(f32, f32)> = Vec::new();
    let mut cur = (f32::MAX, f32::MIN);
    let mut in_block = 0usize;
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut decoded = 0u64;
    loop {
        let p = match probed.format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(e.to_string()),
        };
        if p.track_id() != id {
            continue;
        }
        let audio = match dec.decode(&p) {
            Ok(a) => a,
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("decode failed: {e}")),
        };
        let spec = *audio.spec();
        let ch = spec.channels.count().max(1);
        if buf
            .as_ref()
            .is_none_or(|b| b.capacity() < audio.capacity() * ch)
        {
            buf = Some(SampleBuffer::new(audio.capacity() as u64, spec));
        }
        let b = buf.as_mut().ok_or("buffer")?;
        b.copy_interleaved_ref(audio);
        for frame in b.samples().chunks(ch) {
            let v = frame.iter().sum::<f32>() / ch as f32;
            cur.0 = cur.0.min(v);
            cur.1 = cur.1.max(v);
            in_block += 1;
            if in_block == block {
                acc.push(cur);
                cur = (f32::MAX, f32::MIN);
                in_block = 0;
                if acc.len() >= cols * 2 {
                    acc = acc
                        .chunks(2)
                        .map(|c| {
                            c.iter()
                                .fold((f32::MAX, f32::MIN), |a, x| (a.0.min(x.0), a.1.max(x.1)))
                        })
                        .collect();
                    block *= 2;
                }
            }
            decoded += 1;
        }
    }
    if in_block > 0 {
        acc.push(cur);
    }
    if decoded == 0 {
        return Err("no audio could be decoded".into());
    }
    let n = acc.len();
    Ok((0..cols.min(n.max(1)))
        .map(|i| {
            let a = i * n / cols.min(n);
            let z = ((i + 1) * n / cols.min(n)).max(a + 1);
            acc[a..z.min(n)]
                .iter()
                .fold((f32::MAX, f32::MIN), |s, x| (s.0.min(x.0), s.1.max(x.1)))
        })
        .collect())
}
