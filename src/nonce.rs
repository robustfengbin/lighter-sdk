//! Nonce Manager
//!
//! Thread-safe nonce management for Lighter transactions.
//! Each transaction requires a unique, monotonically increasing nonce.

use std::sync::atomic::{AtomicI64, Ordering};

/// Nonce manager for handling transaction nonces
///
/// This manager maintains a thread-safe nonce counter that ensures
/// each transaction has a unique nonce value. Nonces are atomically
/// incremented to prevent race conditions in concurrent environments.
///
/// # Example
///
/// ```
/// use lighter_sdk::NonceManager;
///
/// let manager = NonceManager::new(0, 100);
/// let (api_key_index, nonce) = manager.next_nonce();
/// assert_eq!(nonce, 101);
/// ```
pub struct NonceManager {
    /// Current nonce value
    nonce: AtomicI64,
    /// API key index
    api_key_index: u8,
}

impl NonceManager {
    /// Create a new nonce manager
    ///
    /// # Arguments
    /// * `api_key_index` - The API key index associated with this nonce counter
    /// * `initial_nonce` - Initial nonce value (from API sync, minus 1)
    ///
    /// # Example
    ///
    /// ```
    /// use lighter_sdk::NonceManager;
    ///
    /// // Create with initial nonce from API (API returns next available nonce)
    /// let api_nonce = 100;
    /// let manager = NonceManager::new(0, api_nonce - 1);
    /// ```
    pub fn new(api_key_index: u8, initial_nonce: i64) -> Self {
        Self {
            nonce: AtomicI64::new(initial_nonce),
            api_key_index,
        }
    }

    /// Get the next nonce (atomically increments)
    ///
    /// Returns a tuple of (api_key_index, nonce).
    /// Thread-safe for concurrent access.
    ///
    /// # Example
    ///
    /// ```
    /// use lighter_sdk::NonceManager;
    ///
    /// let manager = NonceManager::new(2, 10);
    /// let (key, nonce) = manager.next_nonce();
    /// assert_eq!(key, 2);
    /// assert_eq!(nonce, 11);
    /// ```
    pub fn next_nonce(&self) -> (u8, i64) {
        let nonce = self.nonce.fetch_add(1, Ordering::SeqCst) + 1;
        (self.api_key_index, nonce)
    }

    /// Get current nonce without incrementing
    ///
    /// Useful for debugging or checking current state.
    pub fn current_nonce(&self) -> i64 {
        self.nonce.load(Ordering::SeqCst)
    }

    /// Set nonce to a specific value
    ///
    /// Use with caution - this can cause nonce conflicts if not used properly.
    pub fn set_nonce(&self, nonce: i64) {
        self.nonce.store(nonce, Ordering::SeqCst);
    }

    /// Sync nonce from API response
    ///
    /// The API returns the next available nonce, so we store `api_nonce - 1`
    /// so that the next `next_nonce()` call returns the correct value.
    ///
    /// # Example
    ///
    /// ```
    /// use lighter_sdk::NonceManager;
    ///
    /// let manager = NonceManager::new(0, 0);
    /// // API returned 50 as next nonce
    /// manager.sync_nonce(50);
    /// let (_, nonce) = manager.next_nonce();
    /// assert_eq!(nonce, 50);
    /// ```
    pub fn sync_nonce(&self, api_nonce: i64) {
        self.set_nonce(api_nonce - 1);
    }

    /// Get API key index
    pub fn api_key_index(&self) -> u8 {
        self.api_key_index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nonce_manager_basic() {
        let manager = NonceManager::new(2, 10);

        // First call: 10 + 1 = 11
        let (key, nonce) = manager.next_nonce();
        assert_eq!(key, 2);
        assert_eq!(nonce, 11);

        // Second call: 11 + 1 = 12
        let (key, nonce) = manager.next_nonce();
        assert_eq!(key, 2);
        assert_eq!(nonce, 12);
    }

    #[test]
    fn test_current_nonce() {
        let manager = NonceManager::new(2, 10);

        assert_eq!(manager.current_nonce(), 10);

        manager.next_nonce();
        assert_eq!(manager.current_nonce(), 11);
    }

    #[test]
    fn test_sync_nonce() {
        let manager = NonceManager::new(2, 10);

        // Sync from API (API returns 50)
        manager.sync_nonce(50);

        // Next call should return 50
        let (_, nonce) = manager.next_nonce();
        assert_eq!(nonce, 50);
    }

    #[test]
    fn test_concurrent_nonce() {
        use std::sync::Arc;
        use std::thread;

        let manager = Arc::new(NonceManager::new(2, 0));
        let mut handles = vec![];

        // 10 threads concurrently get nonces
        for _ in 0..10 {
            let manager_clone = Arc::clone(&manager);
            let handle = thread::spawn(move || manager_clone.next_nonce());
            handles.push(handle);
        }

        let mut results = vec![];
        for handle in handles {
            results.push(handle.join().unwrap());
        }

        // All nonces should be unique
        let mut nonces: Vec<i64> = results.iter().map(|(_, n)| *n).collect();
        nonces.sort();
        for i in 0..10 {
            assert!(nonces.contains(&((i + 1) as i64)));
        }
    }
}
