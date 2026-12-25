//! Keeps recent answers to item reads in memory.

use axum::{body::Bytes, http::HeaderMap};
use lru::LruCache;
use parking_lot::Mutex;
use serde::Serialize;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const TIME_TO_LIVE: Duration = Duration::from_secs(300);
const MAX_ENTRIES: usize = 1000;
const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct CachedResponse {
    pub headers: HeaderMap,
    pub body: Bytes,
}

struct Entry {
    response: CachedResponse,
    expires: Instant,
}

struct Store {
    entries: LruCache<String, Entry>,
    bytes: usize,
    generation: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl Store {
    fn dropped(&mut self, entry: &Entry) {
        self.bytes -= entry.response.body.len();
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub current_size: usize,
    pub max_size: usize,
    pub current_bytes: usize,
    pub max_bytes: usize,
    pub hit_rate: f64,
    pub total_requests: u64,
}

#[derive(Clone)]
pub struct CacheManager {
    store: Arc<Mutex<Store>>,
}

impl Default for CacheManager {
    fn default() -> Self {
        Self {
            store: Arc::new(Mutex::new(Store {
                entries: LruCache::new(NonZeroUsize::new(MAX_ENTRIES).unwrap()),
                bytes: 0,
                generation: 0,
                hits: 0,
                misses: 0,
                evictions: 0,
            })),
        }
    }
}

impl CacheManager {
    pub fn get(&self, key: &str) -> Option<CachedResponse> {
        let mut store = self.store.lock();
        if store
            .entries
            .peek(key)
            .is_some_and(|entry| entry.expires <= Instant::now())
        {
            if let Some(expired) = store.entries.pop(key) {
                store.dropped(&expired);
            }
        }
        let found = store.entries.get(key).map(|entry| entry.response.clone());
        if found.is_some() {
            store.hits += 1;
        } else {
            store.misses += 1;
        }
        found
    }

    /// Goes up with every `clear`. Read it before asking the database and hand it to `put`.
    pub fn generation(&self) -> u64 {
        self.store.lock().generation
    }

    /// Does nothing when an item changed after `generation` was read, because the response may be old by now.
    pub fn put(&self, key: String, response: CachedResponse, generation: u64) {
        let mut store = self.store.lock();
        if store.generation != generation {
            return;
        }
        store.bytes += response.body.len();
        let entry = Entry {
            response,
            expires: Instant::now() + TIME_TO_LIVE,
        };
        if let Some((_, old)) = store.entries.push(key, entry) {
            store.dropped(&old);
            store.evictions += 1;
        }
        while store.bytes > MAX_BYTES {
            let Some((_, oldest)) = store.entries.pop_lru() else {
                break;
            };
            store.dropped(&oldest);
            store.evictions += 1;
        }
    }

    pub fn clear(&self) -> usize {
        let mut store = self.store.lock();
        let removed = store.entries.len();
        store.entries.clear();
        store.bytes = 0;
        store.generation += 1;
        removed
    }

    pub fn remove_matching(&self, pattern: &str) -> usize {
        let mut store = self.store.lock();
        let keys: Vec<String> = store
            .entries
            .iter()
            .filter(|(key, _)| key.contains(pattern))
            .map(|(key, _)| key.clone())
            .collect();
        for key in &keys {
            if let Some(entry) = store.entries.pop(key) {
                store.dropped(&entry);
            }
        }
        store.generation += 1;
        keys.len()
    }

    pub fn stats(&self) -> CacheStats {
        let store = self.store.lock();
        let total = store.hits + store.misses;
        CacheStats {
            hits: store.hits,
            misses: store.misses,
            evictions: store.evictions,
            current_size: store.entries.len(),
            max_size: MAX_ENTRIES,
            current_bytes: store.bytes,
            max_bytes: MAX_BYTES,
            hit_rate: if total == 0 {
                0.0
            } else {
                store.hits as f64 / total as f64
            },
            total_requests: total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(bytes: usize) -> CachedResponse {
        CachedResponse {
            headers: HeaderMap::new(),
            body: vec![b'x'; bytes].into(),
        }
    }

    #[test]
    fn a_read_that_started_before_a_write_is_not_kept() {
        let cache = CacheManager::default();
        let before = cache.generation();
        cache.clear();
        cache.put("/api/items/1".into(), response(10), before);
        assert!(cache.get("/api/items/1").is_none());

        cache.put("/api/items/1".into(), response(10), cache.generation());
        assert!(cache.get("/api/items/1").is_some());
    }

    #[test]
    fn different_queries_cannot_grow_it_past_its_limit() {
        let cache = CacheManager::default();
        for i in 0..100 {
            cache.put(
                format!("/api/items?x={i}"),
                response(1024 * 1024),
                cache.generation(),
            );
        }
        let stats = cache.stats();
        assert!(stats.current_bytes <= stats.max_bytes, "{stats:?}");
        assert!(cache.get("/api/items?x=99").is_some());
        assert!(cache.get("/api/items?x=0").is_none());
    }
}
