// SPDX-License-Identifier: AGPL-3.0-only
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use crate::screen::Rect;

pub(super) const CAPACITY: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Dxgi,
    Gdi,
}

impl Source {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Source::Dxgi => "dxgi",
            Source::Gdi => "gdi",
        }
    }
}

pub(super) struct Crop {
    pub(super) rect: Rect,
    pub(super) jpeg: Arc<Vec<u8>>,
}

pub(super) struct Shot {
    pub(super) seq: u64,
    pub(super) at: Instant,
    pub(super) source: Source,
    pub(super) window: usize,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) hash: u64,
    pub(super) dirty: Vec<Rect>,
    pub(super) crops: Vec<Crop>,
    pub(super) full: Arc<Vec<u8>>,
}

pub(super) struct Ring {
    items: VecDeque<Arc<Shot>>,
}

impl Ring {
    pub(super) const fn new() -> Self {
        Self {
            items: VecDeque::new(),
        }
    }

    pub(super) fn push(&mut self, shot: Arc<Shot>) {
        while self.items.len() >= CAPACITY {
            self.items.pop_front();
        }
        self.items.push_back(shot);
    }

    pub(super) fn latest(&self) -> Option<Arc<Shot>> {
        self.items.back().cloned()
    }

    pub(super) fn shots(&self) -> Vec<Arc<Shot>> {
        self.items.iter().cloned().collect()
    }

    pub(super) fn since(&self, at: Instant) -> Vec<Arc<Shot>> {
        self.items
            .iter()
            .filter(|shot| shot.at >= at)
            .cloned()
            .collect()
    }

    pub(super) fn clear(&mut self) {
        for shot in self.items.drain(..) {
            let mut shot = shot;
            if let Some(inner) = Arc::get_mut(&mut shot) {
                if let Some(full) = Arc::get_mut(&mut inner.full) {
                    full.shrink_to_fit();
                }
                for crop in &mut inner.crops {
                    if let Some(jpeg) = Arc::get_mut(&mut crop.jpeg) {
                        jpeg.shrink_to_fit();
                    }
                }
            }
        }
        self.items.clear();
        self.items.shrink_to_fit();
    }

    pub(super) fn bytes(&self) -> usize {
        self.items
            .iter()
            .map(|shot| {
                shot.full.len() + shot.crops.iter().map(|crop| crop.jpeg.len()).sum::<usize>()
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(seq: u64, at: Instant) -> Arc<Shot> {
        Arc::new(Shot {
            seq,
            at,
            source: Source::Dxgi,
            window: 1,
            width: 8,
            height: 8,
            hash: 0,
            dirty: Vec::new(),
            crops: vec![Crop {
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 8,
                    height: 8,
                },
                jpeg: Arc::new(vec![1, 2, 3]),
            }],
            full: Arc::new(vec![4, 5]),
        })
    }

    #[test]
    fn the_ring_keeps_only_the_newest_frames() {
        let start = Instant::now();
        let mut ring = Ring::new();
        for seq in 1..=(CAPACITY as u64 + 2) {
            ring.push(shot(
                seq,
                start + std::time::Duration::from_millis(seq * 10),
            ));
        }
        let latest = ring.latest().expect("a latest frame");
        assert_eq!(latest.seq, CAPACITY as u64 + 2);
        let all: Vec<u64> = ring.since(start).iter().map(|entry| entry.seq).collect();
        assert_eq!(all, (3..=(CAPACITY as u64 + 2)).collect::<Vec<_>>());
        assert_eq!(ring.bytes(), CAPACITY * 5);
    }

    #[test]
    fn since_returns_only_recent_frames_and_clear_empties() {
        let start = Instant::now();
        let mut ring = Ring::new();
        ring.push(shot(1, start));
        ring.push(shot(2, start + std::time::Duration::from_secs(5)));
        let recent = ring.since(start + std::time::Duration::from_secs(2));
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].seq, 2);
        ring.clear();
        assert!(ring.latest().is_none());
        assert_eq!(ring.bytes(), 0);
    }

    #[test]
    fn clear_releases_reserved_buffer_capacity() {
        let start = Instant::now();
        let mut ring = Ring::new();
        for seq in 1..=(CAPACITY as u64) {
            ring.push(shot(seq, start));
        }
        assert!(ring.items.capacity() >= CAPACITY);
        ring.clear();
        assert!(ring.items.capacity() < CAPACITY);
        assert_eq!(ring.bytes(), 0);
    }
}
