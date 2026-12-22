use crate::index::Entry;
use crate::{Error, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub const PROTOCOL: u32 = 1;
pub const MAX_FRAME: usize = 256 << 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Hello {
    pub protocol: u32,
    pub name: String,
    pub listen_port: Option<u16>,
    pub folders: Vec<Offer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Req {
    Hello(Hello),
    Ready,
    Index {
        folder: String,
    },
    Block {
        folder: String,
        path: String,
        offset: u64,
        size: u32,
        hash: String,
    },
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Resp {
    Ok,
    Index { files: Vec<Entry> },
    Block { size: u32 },
    Err { code: String, message: String },
}

pub async fn write<T: Serialize>(s: &mut quinn::SendStream, v: &T) -> Result<()> {
    let b = serde_json::to_vec(v).map_err(|e| Error::new("protocol", e.to_string()))?;
    if b.len() > MAX_FRAME {
        return Err(Error::new("protocol", "frame too large"));
    }
    s.write_all(&(b.len() as u32).to_be_bytes())
        .await
        .map_err(|e| Error::net(e.to_string()))?;
    s.write_all(&b).await.map_err(|e| Error::net(e.to_string()))
}

pub async fn read<T: DeserializeOwned>(r: &mut quinn::RecvStream) -> Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)
        .await
        .map_err(|e| Error::net(e.to_string()))?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(Error::new("protocol", "frame too large"));
    }
    let mut b = vec![0u8; len];
    r.read_exact(&mut b)
        .await
        .map_err(|e| Error::net(e.to_string()))?;
    serde_json::from_slice(&b).map_err(|e| Error::new("protocol", e.to_string()))
}
