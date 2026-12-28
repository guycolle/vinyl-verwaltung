//! One lock per ID, so the same work is not done twice at the same time.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError, Weak},
};

use tokio::sync::OwnedMutexGuard;

type Lock = tokio::sync::Mutex<()>;

#[derive(Debug, Default)]
pub struct KeyedLocks(Mutex<HashMap<i64, Weak<Lock>>>);

impl KeyedLocks {
    /// Waits until nobody else holds the lock for `id`.
    pub async fn lock(&self, id: i64) -> OwnedMutexGuard<()> {
        self.get(id).lock_owned().await
    }

    fn get(&self, id: i64) -> Arc<Lock> {
        let mut locks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(&id).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(Lock::default());
        locks.insert(id, Arc::downgrade(&lock));
        lock
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn blocks_only_the_same_id_and_forgets_unused_locks() {
        let locks = KeyedLocks::default();
        let first = locks.lock(1).await;
        let _other = locks.lock(2).await;
        assert!(locks.get(1).try_lock().is_err());
        drop(first);
        assert!(locks.get(1).try_lock().is_ok());
        drop(locks.get(3));
        // Only the locks 2 and 4 are in use.
        let _new = locks.get(4);
        assert_eq!(locks.0.lock().unwrap().len(), 2);
    }
}
