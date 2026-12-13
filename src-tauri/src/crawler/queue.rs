use std::collections::{HashSet, VecDeque};

use url::Url;

use crate::utils::url_utils::normalize_url;

/// Bounded breadth-first crawl queue that deduplicates URLs and enforces max depth.
#[derive(Debug)]
pub struct CrawlQueue {
    queue: VecDeque<(Url, u8)>,
    seen: HashSet<Url>,
    max_pages: usize,
    max_depth: u8,
}

impl CrawlQueue {
    pub fn new(max_pages: usize, max_depth: u8) -> Self {
        Self {
            queue: VecDeque::new(),
            seen: HashSet::new(),
            max_pages,
            max_depth,
        }
    }

    /// Enqueues a URL at `depth` if within `max_depth`, not previously seen,
    /// and while total discovered URLs remain under a generous discovery cap (`max_pages`).
    pub fn push(&mut self, url: Url, depth: u8) -> bool {
        if depth > self.max_depth {
            return false;
        }
        let normalized = normalize_url(&url);
        if self.seen.contains(&normalized) {
            return false;
        }
        if self.seen.len() >= self.max_pages {
            return false;
        }
        self.seen.insert(normalized.clone());
        self.queue.push_back((normalized, depth));
        true
    }

    pub fn pop(&mut self) -> Option<(Url, u8)> {
        self.queue.pop_front()
    }

    pub fn seen_count(&self) -> usize {
        self.seen.len()
    }

    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_fifo_dedup_max_depth_and_max_pages() {
        let mut q = CrawlQueue::new(3, 2);
        let u1 = Url::parse("https://example.com/").unwrap();
        let u1_frag = Url::parse("https://example.com/#hero").unwrap();
        let u2 = Url::parse("https://example.com/a").unwrap();
        let u3 = Url::parse("https://example.com/b").unwrap();
        let u4 = Url::parse("https://example.com/c").unwrap();
        let u_deep = Url::parse("https://example.com/deep").unwrap();

        assert!(q.push(u1.clone(), 0));
        assert!(!q.push(u1_frag, 1)); // duplicate after normalization
        assert!(!q.push(u_deep, 3)); // exceeds max_depth 2
        assert!(q.push(u2.clone(), 1));
        assert!(q.push(u3.clone(), 2));
        assert!(!q.push(u4, 1)); // exceeds max_pages 3

        assert_eq!(q.seen_count(), 3);
        assert_eq!(q.pending_count(), 3);
        assert_eq!(q.pop(), Some((u1, 0)));
        assert_eq!(q.pop(), Some((u2, 1)));
        assert_eq!(q.pop(), Some((u3, 2)));
        assert!(q.is_empty());
    }
}
