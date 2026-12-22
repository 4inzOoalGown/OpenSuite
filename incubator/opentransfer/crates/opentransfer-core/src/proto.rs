use crate::{Error, Result};
use serde::{Deserialize, Serialize};

pub const CHUNK: usize = 1 << 20;
pub const MAX_MSG: usize = 16 << 20;
pub const MAX_FILES: usize = 100_000;
pub const MAX_TEXT_MSG: usize = 6 * crate::text::TEXT_MAX + 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OfferFile {
    pub path: String,
    pub size: u64,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Msg {
    PairHello {
        token: String,
        name: String,
        port: u16,
    },
    PairOk {
        name: String,
    },
    PairRefused {
        reason: String,
    },
    PairDecision {
        accept: bool,
    },
    Offer {
        id: String,
        name: String,
        files: Vec<OfferFile>,
        dirs: Vec<String>,
        total: u64,
    },
    TextOffer {
        id: String,
        name: String,
        size: u64,
    },
    Text {
        text: String,
    },
    Accept {
        offsets: Vec<u64>,
    },
    Decline {
        reason: String,
    },
    Cancel {
        reason: String,
    },
    FileDone {
        index: u32,
        hash: String,
        ok: bool,
    },
    Done {
        ok: bool,
    },
}

fn net(e: impl std::fmt::Display) -> Error {
    Error::net(e.to_string())
}

pub async fn write_msg(s: &mut quinn::SendStream, m: &Msg) -> Result<()> {
    let body = serde_json::to_vec(m).map_err(net)?;
    let mut buf = Vec::with_capacity(body.len() + 4);
    buf.extend_from_slice(&(body.len() as u32).to_be_bytes());
    buf.extend_from_slice(&body);
    s.write_all(&buf).await.map_err(net)
}

pub async fn read_msg(r: &mut quinn::RecvStream) -> Result<Option<Msg>> {
    read_msg_max(r, MAX_MSG).await
}

pub async fn read_msg_max(r: &mut quinn::RecvStream, max: usize) -> Result<Option<Msg>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(e) => return Err(net(e)),
    }
    let n = u32::from_be_bytes(len) as usize;
    if n > max {
        return Err(Error::new("protocol", "message too large"));
    }
    let mut body = vec![0u8; n];
    r.read_exact(&mut body).await.map_err(net)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|e| Error::new("protocol", format!("bad message: {e}")))
}

pub async fn write_header(s: &mut quinn::SendStream, index: u32, offset: u64) -> Result<()> {
    let mut b = [0u8; 12];
    b[..4].copy_from_slice(&index.to_be_bytes());
    b[4..].copy_from_slice(&offset.to_be_bytes());
    s.write_all(&b).await.map_err(net)
}

pub async fn read_header(r: &mut quinn::RecvStream) -> Result<(u32, u64)> {
    let mut b = [0u8; 12];
    r.read_exact(&mut b).await.map_err(net)?;
    Ok((
        u32::from_be_bytes(b[..4].try_into().unwrap()),
        u64::from_be_bytes(b[4..].try_into().unwrap()),
    ))
}

pub async fn write_chunk(s: &mut quinn::SendStream, data: &[u8], hash: &[u8; 32]) -> Result<()> {
    let mut head = [0u8; 36];
    head[..4].copy_from_slice(&(data.len() as u32).to_be_bytes());
    head[4..].copy_from_slice(hash);
    s.write_all(&head).await.map_err(net)?;
    if !data.is_empty() {
        s.write_all(data).await.map_err(net)?;
    }
    Ok(())
}

pub async fn read_chunk(r: &mut quinn::RecvStream, buf: &mut Vec<u8>) -> Result<Option<[u8; 32]>> {
    let mut head = [0u8; 36];
    r.read_exact(&mut head).await.map_err(net)?;
    let n = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
    if n == 0 {
        return Ok(None);
    }
    if n > CHUNK {
        return Err(Error::new("protocol", "chunk too large"));
    }
    buf.resize(n, 0);
    r.read_exact(buf).await.map_err(net)?;
    Ok(Some(head[4..].try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_tagged_json() {
        let m = Msg::Accept {
            offsets: vec![0, 1 << 20],
        };
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(s, r#"{"t":"accept","offsets":[0,1048576]}"#);
        assert_eq!(serde_json::from_str::<Msg>(&s).unwrap(), m);
        assert!(serde_json::from_str::<Msg>(r#"{"t":"exec","cmd":"x"}"#).is_err());
    }

    #[test]
    fn largest_text_fits_the_message_limit() {
        let text = "\u{1}".repeat(crate::text::TEXT_MAX);
        let n = serde_json::to_vec(&Msg::Text { text }).unwrap().len();
        assert!(n <= MAX_TEXT_MSG, "{n}");
    }
}
