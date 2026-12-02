//! A single-slot, revision-ordered mailbox. Used for capture status updates so
//! a stalled native menu cannot accumulate one queued message per timer tick.
//! The caller provides synchronization and must enqueue a wake while holding
//! the same lock used for `publish` / `take`.

pub struct Latest<T> {
    latest_revision: Option<u64>,
    pending: Option<T>,
    wake_queued: bool,
}
impl<T> Latest<T> {
    pub const fn new() -> Self { Self { latest_revision: None, pending: None, wake_queued: false } }

    /// Replace any older pending value. Returns true only when a new wake needs
    /// to be queued. Values older than the newest published revision are ignored.
    pub fn publish(&mut self, revision: u64, value: T) -> bool {
        if self.latest_revision.is_some_and(|old| revision < old) { return false; }
        self.latest_revision = Some(revision);
        self.pending = Some(value);
        if self.wake_queued { false } else { self.wake_queued = true; true }
    }

    /// Consume the latest value; a later publisher may now schedule a new wake.
    pub fn take(&mut self) -> Option<T> {
        self.wake_queued = false;
        self.pending.take()
    }

    /// The receiver has gone away; allow a later publisher to try again.
    pub fn cancel_wake(&mut self) { self.wake_queued = false; }
}

#[cfg(test)]
mod tests {
    use super::Latest;
    #[test]
    fn a_burst_uses_one_wake_and_keeps_only_the_newest_value() {
        let mut m = Latest::new();
        assert!(m.publish(1, "old"));
        for i in 2..=1000 { assert!(!m.publish(i, "new")); }
        assert!(!m.publish(1, "stale"));
        assert_eq!(m.take(), Some("new"));
        assert_eq!(m.take(), None);
        assert!(!m.publish(999, "stale after drain"));
        assert!(m.publish(1001, "next"));
        assert_eq!(m.take(), Some("next"));
    }
    #[test]
    fn a_failed_send_can_be_retried_without_accepting_an_older_state() {
        let mut m = Latest::new();
        assert!(m.publish(5, 5));
        m.cancel_wake();
        assert!(!m.publish(4, 4));
        assert!(m.publish(6, 6));
        assert_eq!(m.take(), Some(6));
    }
    #[test]
    fn concurrent_producers_coalesce_and_preserve_the_greatest_revision() {
        use std::sync::{Arc, Mutex};
        let m = Arc::new(Mutex::new(Latest::new()));
        let mut threads = Vec::new();
        for shard in 0..8 {
            let m = Arc::clone(&m);
            threads.push(std::thread::spawn(move || {
                for i in 0..1000 { let revision = shard * 1000 + i; m.lock().unwrap().publish(revision, revision); }
            }));
        }
        for thread in threads { thread.join().unwrap(); }
        let mut m = m.lock().unwrap();
        assert_eq!(m.take(), Some(7999));
        assert!(!m.publish(7998, 7998));
        assert!(m.publish(8000, 8000));
        assert_eq!(m.take(), Some(8000));
    }
}
