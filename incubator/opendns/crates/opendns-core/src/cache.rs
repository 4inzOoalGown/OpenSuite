use crate::config::CacheCfg;
use hickory_proto::op::{Message, ResponseCode};
use hickory_proto::rr::{RData, RecordType};
use lru::LruCache;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
    pub dnssec_ok: bool,
    pub checking_disabled: bool,
}

struct Entry {
    msg: Message,
    stored: Instant,
    ttl: u32,
}

pub struct Cache {
    map: Mutex<LruCache<Key, Entry>>,
    cfg: CacheCfg,
    pub hits: AtomicU64,
    pub misses: AtomicU64,
    pub inserts: AtomicU64,
}

impl Cache {
    pub fn new(cfg: &CacheCfg) -> Cache {
        let cap = NonZeroUsize::new(cfg.max_entries.max(1)).unwrap_or(NonZeroUsize::MIN);
        Cache {
            map: Mutex::new(LruCache::new(cap)),
            cfg: cfg.clone(),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            inserts: AtomicU64::new(0),
        }
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LruCache<Key, Entry>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, key: &Key) -> Option<Message> {
        self.get_at(key, Instant::now())
    }

    pub fn get_at(&self, key: &Key, now: Instant) -> Option<Message> {
        if !self.cfg.enabled {
            return None;
        }
        let mut m = self.lock();
        let hit = match m.get(key) {
            Some(e) => {
                let age = now.saturating_duration_since(e.stored).as_secs();
                if age >= u64::from(e.ttl) {
                    None
                } else {
                    let left = e.ttl - age as u32;
                    let mut msg = e.msg.clone();
                    let age = age as u32;
                    for r in msg
                        .answers
                        .iter_mut()
                        .chain(msg.authorities.iter_mut())
                        .chain(msg.additionals.iter_mut())
                    {
                        r.ttl = r.ttl.saturating_sub(age).min(left).max(1);
                    }
                    Some(msg)
                }
            }
            None => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };
        if hit.is_none() {
            m.pop(key);
            self.misses.fetch_add(1, Ordering::Relaxed);
        } else {
            self.hits.fetch_add(1, Ordering::Relaxed);
        }
        hit
    }

    pub fn peek(&self, key: &Key) -> Option<Message> {
        self.lock()
            .peek(key)
            .filter(|e| self.cfg.enabled && e.stored.elapsed().as_secs() < u64::from(e.ttl))
            .map(|e| e.msg.clone())
    }

    pub fn ttl_for(&self, msg: &Message) -> Option<u32> {
        if msg.metadata.truncation {
            return None;
        }
        let rc = msg.metadata.response_code;
        let negative =
            rc == ResponseCode::NXDomain || (rc == ResponseCode::NoError && msg.answers.is_empty());
        if negative {
            let soa = msg.authorities.iter().find_map(|r| match &r.data {
                RData::SOA(s) if r.record_type() == RecordType::SOA => Some(r.ttl.min(s.minimum)),
                _ => None,
            })?;
            return Some(soa.min(self.cfg.negative_max_ttl)).filter(|t| *t > 0);
        }
        if rc != ResponseCode::NoError {
            return None;
        }
        let min = msg
            .answers
            .iter()
            .chain(msg.authorities.iter())
            .filter(|r| r.record_type() != RecordType::OPT)
            .map(|r| r.ttl)
            .min()?;
        Some(min.clamp(self.cfg.min_ttl, self.cfg.max_ttl)).filter(|t| *t > 0)
    }

    pub fn put(&self, key: Key, msg: &Message) -> bool {
        self.put_at(key, msg, Instant::now())
    }

    pub fn put_at(&self, key: Key, msg: &Message, now: Instant) -> bool {
        if !self.cfg.enabled {
            return false;
        }
        let Some(ttl) = self.ttl_for(msg) else {
            return false;
        };
        let mut stored = msg.clone();
        stored.edns = None;
        stored.signature = None;
        self.lock().put(
            key,
            Entry {
                msg: stored,
                stored: now,
                ttl,
            },
        );
        self.inserts.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn remaining(&self, key: &Key) -> Option<Duration> {
        let m = self.lock();
        m.peek(key)
            .map(|e| Duration::from_secs(u64::from(e.ttl)).saturating_sub(e.stored.elapsed()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::op::{MessageType, OpCode, Query};
    use hickory_proto::rr::rdata::{A, SOA};
    use hickory_proto::rr::{Name, Record};
    use std::str::FromStr;

    fn key(n: &str) -> Key {
        Key {
            name: n.into(),
            qtype: 1,
            qclass: 1,
            dnssec_ok: false,
            checking_disabled: false,
        }
    }

    fn answer(n: &str, ttl: u32) -> Message {
        let mut m = Message::new(7, MessageType::Response, OpCode::Query);
        let name = Name::from_str(n).unwrap();
        m.add_query(Query::query(name.clone(), RecordType::A));
        m.add_answer(Record::from_rdata(
            name,
            ttl,
            RData::A(A::new(192, 0, 2, 1)),
        ));
        m
    }

    fn nx(n: &str, soa_ttl: u32, minimum: u32) -> Message {
        let mut m = Message::new(7, MessageType::Response, OpCode::Query);
        m.metadata.response_code = ResponseCode::NXDomain;
        let name = Name::from_str(n).unwrap();
        m.add_query(Query::query(name, RecordType::A));
        let zone = Name::from_str("test.").unwrap();
        let soa = SOA::new(zone.clone(), zone.clone(), 1, 3600, 600, 86400, minimum);
        m.add_authority(Record::from_rdata(zone, soa_ttl, RData::SOA(soa)));
        m
    }

    #[test]
    fn respects_ttl_and_counts_down() {
        let c = Cache::new(&CacheCfg::default());
        let t0 = Instant::now();
        assert!(c.put_at(key("a.test"), &answer("a.test.", 30), t0));
        let m = c
            .get_at(&key("a.test"), t0 + Duration::from_secs(10))
            .unwrap();
        assert_eq!(m.answers[0].ttl, 20);
        assert!(c
            .get_at(&key("a.test"), t0 + Duration::from_secs(30))
            .is_none());
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn negative_caching_uses_soa_minimum_and_cap() {
        let cfg = CacheCfg {
            negative_max_ttl: 100,
            ..CacheCfg::default()
        };
        let c = Cache::new(&cfg);
        assert_eq!(c.ttl_for(&nx("x.test.", 900, 300)), Some(100));
        assert_eq!(c.ttl_for(&nx("x.test.", 50, 300)), Some(50));
        let mut no_soa = nx("x.test.", 50, 300);
        no_soa.authorities.clear();
        assert_eq!(c.ttl_for(&no_soa), None);
        let mut servfail = answer("x.test.", 60);
        servfail.metadata.response_code = ResponseCode::ServFail;
        assert_eq!(c.ttl_for(&servfail), None);
    }

    #[test]
    fn size_limit_evicts_least_recent() {
        let cfg = CacheCfg {
            max_entries: 2,
            ..CacheCfg::default()
        };
        let c = Cache::new(&cfg);
        c.put(key("a.test"), &answer("a.test.", 60));
        c.put(key("b.test"), &answer("b.test.", 60));
        assert!(c.get(&key("a.test")).is_some());
        c.put(key("c.test"), &answer("c.test.", 60));
        assert_eq!(c.len(), 2);
        assert!(c.get(&key("b.test")).is_none());
        assert!(c.get(&key("a.test")).is_some());
    }

    #[test]
    fn clamps_ttl() {
        let cfg = CacheCfg {
            min_ttl: 60,
            max_ttl: 120,
            ..CacheCfg::default()
        };
        let c = Cache::new(&cfg);
        assert_eq!(c.ttl_for(&answer("a.test.", 5)), Some(60));
        assert_eq!(c.ttl_for(&answer("a.test.", 5000)), Some(120));
    }
}
