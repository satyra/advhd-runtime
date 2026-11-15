use crate::{TimerClock, TimerScale};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct NamedTimer {
    name: Vec<u16>,
    hash: u32,
    clock: TimerClock,
}

/// Candidate 1.9.9.10 timer iteration order matters when several timers expire
/// in one frame. Preserve its observed hash-group list order, not Rust map order.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct TimerBank {
    timers: Vec<NamedTimer>,
    buckets: usize,
}

impl Default for TimerBank {
    fn default() -> Self {
        // Engine constructor 46CCD7..46CCE5: mask 7, buckets 8, load factor 1.
        Self {
            timers: vec![],
            buckets: 8,
        }
    }
}

impl TimerBank {
    pub fn bucket_count(&self) -> usize {
        self.buckets
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u16], &TimerClock)> {
        self.timers
            .iter()
            .map(|timer| (timer.name.as_slice(), &timer.clock))
    }

    pub fn get(&self, name: &[u16]) -> Option<&TimerClock> {
        self.timers
            .iter()
            .find(|timer| timer.name == name)
            .map(|timer| &timer.clock)
    }

    pub fn remove(&mut self, name: &[u16]) -> bool {
        if let Some(index) = self.timers.iter().position(|timer| timer.name == name) {
            self.timers.remove(index);
            true
        } else {
            false
        }
    }

    /// Native 4F6930 removes the old named timer before inserting a new payload.
    /// It does not cancel same-name registrations in the separate event list.
    pub fn create(&mut self, name: Vec<u16>, duration_ticks: u32) {
        self.remove(&name);
        if self.timers.len() + 1 > self.buckets {
            self.buckets = if self.buckets < 512 {
                self.buckets * 8
            } else {
                (self.timers.len() + 1).next_power_of_two()
            };
            // 405B40, unique-key subset: visit old list forwards, moving each
            // later collision before the first member of the new bucket.
            let old = std::mem::take(&mut self.timers);
            for timer in old {
                self.insert(timer);
            }
        }
        let hash = name
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .fold(0x811c9dc5u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(0x1000193)
            });
        self.insert(NamedTimer {
            name,
            hash,
            clock: TimerClock::new(duration_ticks),
        });
    }

    fn insert(&mut self, timer: NamedTimer) {
        let mask = self.buckets - 1;
        let bucket = timer.hash as usize & mask;
        let index = self
            .timers
            .iter()
            .position(|old| old.hash as usize & mask == bucket)
            .unwrap_or(self.timers.len());
        self.timers.insert(index, timer);
    }

    pub fn scale(&mut self, name: &[u16], scale: TimerScale) -> bool {
        let Some(timer) = self.timers.iter_mut().find(|timer| timer.name == name) else {
            return false;
        };
        timer.clock.scale_duration(scale);
        true
    }

    /// Each returned name is one type-2 event. Remove expired payloads now;
    /// registration consumption and script resumption happen separately.
    pub fn advance(&mut self, delta: u32) -> Vec<Vec<u16>> {
        let mut completed = Vec::new();
        self.timers.retain_mut(|timer| {
            if timer.clock.advance(delta) {
                completed.push(timer.name.clone());
                false
            } else {
                true
            }
        });
        completed
    }
}
