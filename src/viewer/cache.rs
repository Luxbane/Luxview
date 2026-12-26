//! A memory-budgeted cache that evicts the least recently used entries, but
//! never entries that were used during the current frame.

use std::collections::HashMap;
use std::hash::Hash;

struct Entry<V> {
    value: V,
    cost: usize,
    last_used: u64,
}

pub struct LruCache<K, V> {
    map: HashMap<K, Entry<V>>,
    frame: u64,
    bytes: usize,
}

impl<K: Eq + Hash + Clone, V> Default for LruCache<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
            frame: 0,
            bytes: 0,
        }
    }

    /// Starts a new frame. Entries used from now on are protected from `trim`.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn contains(&self, key: &K) -> bool {
        self.map.contains_key(key)
    }

    /// Looks an entry up and marks it as used this frame.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let frame = self.frame;
        self.map.get_mut(key).map(|e| {
            e.last_used = frame;
            &e.value
        })
    }

    /// The matching entry with the highest `rank`, marked as used this frame.
    pub fn best_by(
        &mut self,
        matches: impl Fn(&K) -> bool,
        rank: impl Fn(&K) -> u64,
    ) -> Option<&V> {
        let key = self
            .map
            .keys()
            .filter(|k| matches(k))
            .max_by_key(|k| rank(k))
            .cloned()?;
        self.get(&key)
    }

    pub fn insert(&mut self, key: K, value: V, cost: usize) {
        if let Some(old) = self.map.remove(&key) {
            self.bytes -= old.cost;
        }
        self.bytes += cost;
        self.map.insert(
            key,
            Entry {
                value,
                cost,
                last_used: self.frame,
            },
        );
    }

    /// Evicts least recently used entries until the total cost fits `budget`.
    /// Entries used this frame stay, even if that leaves the cache over budget.
    pub fn trim(&mut self, budget: usize) {
        while self.bytes > budget {
            let victim = self
                .map
                .iter()
                .filter(|(_, e)| e.last_used < self.frame)
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone());
            let Some(key) = victim else { break };
            if let Some(entry) = self.map.remove(&key) {
                self.bytes -= entry.cost;
            }
        }
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_total_cost() {
        let mut c = LruCache::new();
        c.insert("a", 1, 100);
        c.insert("b", 2, 50);
        assert_eq!((c.len(), c.bytes()), (2, 150));
        c.insert("a", 3, 10); // replace
        assert_eq!((c.len(), c.bytes()), (2, 60));
    }

    #[test]
    fn evicts_the_least_recently_used_first() {
        let mut c = LruCache::new();
        c.begin_frame();
        c.insert("a", (), 100);
        c.begin_frame();
        c.insert("b", (), 100);
        c.begin_frame();
        c.insert("c", (), 100);
        c.begin_frame(); // nothing used in this frame yet
        c.trim(200);
        assert!(!c.contains(&"a"));
        assert!(c.contains(&"b") && c.contains(&"c"));
        assert_eq!(c.bytes(), 200);
    }

    #[test]
    fn reading_an_entry_protects_it() {
        let mut c = LruCache::new();
        c.begin_frame();
        c.insert("a", (), 100);
        c.insert("b", (), 100);
        c.begin_frame();
        assert!(c.get(&"a").is_some()); // a is now newer than b
        c.trim(100);
        assert!(c.contains(&"a"));
        assert!(!c.contains(&"b"));
    }

    #[test]
    fn entries_used_this_frame_are_never_evicted() {
        let mut c = LruCache::new();
        c.begin_frame();
        c.insert("a", (), 100);
        c.insert("b", (), 100);
        c.trim(10); // both belong to the current frame
        assert_eq!(c.len(), 2);
        c.begin_frame();
        c.trim(10);
        assert!(c.is_empty());
    }

    #[test]
    fn best_by_picks_the_highest_ranked_match() {
        let mut c = LruCache::new();
        c.insert((1, 100), "small", 1);
        c.insert((1, 400), "large", 1);
        c.insert((2, 900), "other page", 1);
        assert_eq!(c.best_by(|k| k.0 == 1, |k| k.1 as u64), Some(&"large"));
        assert_eq!(c.best_by(|k| k.0 == 3, |k| k.1 as u64), None);
    }

    #[test]
    fn clear_empties_everything() {
        let mut c = LruCache::new();
        c.insert(1, (), 10);
        c.clear();
        assert!(c.is_empty());
        assert_eq!(c.bytes(), 0);
    }
}
