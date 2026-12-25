use crate::middleware::rate_limit::network_of;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;

/// Caps how much one address can hold open. A `Slot` gives its place back when it is dropped.
#[derive(Clone)]
pub struct Slots {
    taken: Arc<Mutex<HashMap<IpAddr, usize>>>,
    most: usize,
}

pub struct Slot {
    network: IpAddr,
    taken: Arc<Mutex<HashMap<IpAddr, usize>>>,
}

impl Slots {
    pub fn new(most: usize) -> Self {
        Self {
            taken: Arc::default(),
            most,
        }
    }

    pub fn take(&self, address: IpAddr) -> Option<Slot> {
        let network = network_of(address);
        let mut taken = self.taken.lock();
        let count = taken.entry(network).or_default();
        if *count >= self.most {
            return None;
        }
        *count += 1;
        Some(Slot {
            network,
            taken: self.taken.clone(),
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut taken = self.taken.lock();
        if let Some(count) = taken.get_mut(&self.network) {
            *count -= 1;
            if *count == 0 {
                taken.remove(&self.network);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_slot_can_be_taken_again() {
        let slots = Slots::new(2);
        let address = "192.0.2.1".parse().unwrap();
        let first = slots.take(address);
        let second = slots.take(address);
        assert!(first.is_some() && second.is_some());
        assert!(slots.take(address).is_none());
        assert!(slots.take("192.0.2.2".parse().unwrap()).is_some());

        drop(first);
        assert!(slots.take(address).is_some());
        drop(second);
        assert!(slots.taken.lock().is_empty());
    }
}
