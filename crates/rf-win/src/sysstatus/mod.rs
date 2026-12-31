//! What WRFE asks of the PC's state: whether it runs on battery (previews are made ahead only when it does not) and the addresses of the
//! network cards. Changes come as events from Windows; nothing is polled.

pub mod network;
pub mod power;

use std::sync::Arc;

use parking_lot::Mutex;

/// The latest value of a source and the callbacks that follow it. Cloning gives another handle to the same hub.
pub struct Hub<T>(Arc<HubShared<T>>);

struct HubShared<T> {
    inner: Mutex<HubInner<T>>,
}

/// A follower of a hub.
type Follower<T> = Arc<dyn Fn(&T) + Send + Sync>;

struct HubInner<T> {
    latest: Option<T>,
    subs: Vec<(u64, Follower<T>)>,
    next: u64,
}

impl<T> Clone for Hub<T> {
    fn clone(&self) -> Self {
        Hub(self.0.clone())
    }
}

impl<T: Clone + PartialEq + Send + 'static> Hub<T> {
    pub fn new() -> Hub<T> {
        Hub(Arc::new(HubShared { inner: Mutex::new(HubInner { latest: None, subs: Vec::new(), next: 1 }) }))
    }

    /// Stores `value` and tells every subscriber, unless it is what they were told last (a burst of events that changes nothing
    /// reaches nobody). The callbacks run on the calling thread, outside the lock.
    pub fn publish(&self, value: T) {
        let subs: Vec<Follower<T>> = {
            let mut g = self.0.inner.lock();
            if g.latest.as_ref() == Some(&value) {
                return;
            }
            g.latest = Some(value.clone());
            g.subs.iter().map(|(_, f)| f.clone()).collect()
        };
        for f in subs {
            f(&value);
        }
    }

    /// Drops the cached reading when no OS listener stays active, so a later subscriber never gets a stale snapshot.
    pub(crate) fn clear(&self) {
        self.0.inner.lock().latest = None;
    }

}

impl<T: Clone + PartialEq + Send + 'static> Default for Hub<T> {
    fn default() -> Self {
        Hub::new()
    }
}

/// Following a source. Dropping it stops the callbacks (and, for a source that runs a thread of its own for its followers, that
/// thread).
#[must_use = "dropping a Subscription ends it"]
pub struct Subscription {
    end: Option<Box<dyn FnOnce() + Send>>,
}

impl Subscription {
    pub(crate) fn new(end: impl FnOnce() + Send + 'static) -> Subscription {
        Subscription { end: Some(Box::new(end)) }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(f) = self.end.take() {
            f();
        }
    }
}
