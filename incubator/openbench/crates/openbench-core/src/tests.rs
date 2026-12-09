use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Cpu,
    Memory,
    Storage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TestId {
    #[serde(rename = "cpu.integer.single")]
    IntegerSingle,
    #[serde(rename = "cpu.integer.multi")]
    IntegerMulti,
    #[serde(rename = "cpu.float.single")]
    FloatSingle,
    #[serde(rename = "cpu.float.multi")]
    FloatMulti,
    #[serde(rename = "cpu.compress.single")]
    CompressSingle,
    #[serde(rename = "cpu.compress.multi")]
    CompressMulti,
    #[serde(rename = "cpu.decompress.single")]
    DecompressSingle,
    #[serde(rename = "cpu.decompress.multi")]
    DecompressMulti,
    #[serde(rename = "cpu.sha256.single")]
    Sha256Single,
    #[serde(rename = "cpu.sha256.multi")]
    Sha256Multi,
    #[serde(rename = "cpu.blake3.single")]
    Blake3Single,
    #[serde(rename = "cpu.blake3.multi")]
    Blake3Multi,
    #[serde(rename = "memory.read")]
    MemRead,
    #[serde(rename = "memory.write")]
    MemWrite,
    #[serde(rename = "memory.copy")]
    MemCopy,
    #[serde(rename = "memory.latency")]
    MemLatency,
    #[serde(rename = "storage.seq_write")]
    SeqWrite,
    #[serde(rename = "storage.seq_read")]
    SeqRead,
    #[serde(rename = "storage.rand_read")]
    RandRead,
    #[serde(rename = "storage.rand_write")]
    RandWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CpuKind {
    Integer,
    Float,
    Compress,
    Decompress,
    Sha256,
    Blake3,
}

impl TestId {
    pub const ALL: [TestId; 20] = [
        TestId::IntegerSingle,
        TestId::IntegerMulti,
        TestId::FloatSingle,
        TestId::FloatMulti,
        TestId::CompressSingle,
        TestId::CompressMulti,
        TestId::DecompressSingle,
        TestId::DecompressMulti,
        TestId::Sha256Single,
        TestId::Sha256Multi,
        TestId::Blake3Single,
        TestId::Blake3Multi,
        TestId::MemRead,
        TestId::MemWrite,
        TestId::MemCopy,
        TestId::MemLatency,
        TestId::SeqWrite,
        TestId::SeqRead,
        TestId::RandRead,
        TestId::RandWrite,
    ];

    pub fn id(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default()
    }

    pub fn parse(s: &str) -> Option<TestId> {
        serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
    }

    pub fn category(self) -> Category {
        use TestId::*;
        match self {
            MemRead | MemWrite | MemCopy | MemLatency => Category::Memory,
            SeqWrite | SeqRead | RandRead | RandWrite => Category::Storage,
            _ => Category::Cpu,
        }
    }

    pub fn cpu(self) -> Option<(CpuKind, bool)> {
        use TestId::*;
        Some(match self {
            IntegerSingle => (CpuKind::Integer, false),
            IntegerMulti => (CpuKind::Integer, true),
            FloatSingle => (CpuKind::Float, false),
            FloatMulti => (CpuKind::Float, true),
            CompressSingle => (CpuKind::Compress, false),
            CompressMulti => (CpuKind::Compress, true),
            DecompressSingle => (CpuKind::Decompress, false),
            DecompressMulti => (CpuKind::Decompress, true),
            Sha256Single => (CpuKind::Sha256, false),
            Sha256Multi => (CpuKind::Sha256, true),
            Blake3Single => (CpuKind::Blake3, false),
            Blake3Multi => (CpuKind::Blake3, true),
            _ => return None,
        })
    }

    pub fn unit(self) -> &'static str {
        use TestId::*;
        match self {
            IntegerSingle | IntegerMulti => "Mkeys/s",
            FloatSingle | FloatMulti => "GFLOP/s",
            MemLatency => "ns",
            RandRead | RandWrite => "IOPS",
            _ => "MB/s",
        }
    }

    pub fn higher_is_better(self) -> bool {
        self != TestId::MemLatency
    }
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for t in TestId::ALL {
            assert_eq!(TestId::parse(&t.id()), Some(t));
        }
        assert_eq!(TestId::IntegerMulti.id(), "cpu.integer.multi");
        assert_eq!(TestId::parse("nope"), None);
        assert_eq!(
            TestId::ALL
                .iter()
                .filter(|t| t.category() == Category::Storage)
                .count(),
            4
        );
    }
}
