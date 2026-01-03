//! Safe Mode v2 - Self-healing power management guard
//!
//! Features:
//! - Per-feature safe mode (not global lockout)
//! - Automatic recovery after success streak
//! - Cooldown period before retry after lock
//! - Global lockout only after multiple features fail

use std::collections::HashMap;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

/// Feature-specific safe mode state
#[derive(Debug, Clone)]
pub struct FeatureSafeMode {
    /// Consecutive failure count
    pub failures: u32,
    /// Consecutive success count (for recovery)
    pub successes: u32,
    /// Whether this feature is currently locked
    pub locked: bool,
    /// Time of last failure (for cooldown)
    pub last_failure: Option<Instant>,
    /// Last error message
    pub last_error: String,
}

impl Default for FeatureSafeMode {
    fn default() -> Self {
        Self {
            failures: 0,
            successes: 0,
            locked: false,
            last_failure: None,
            last_error: String::new(),
        }
    }
}

/// Safe Mode Manager - handles all features
#[derive(Debug, Default)]
pub struct SafeModeManager {
    features: HashMap<String, FeatureSafeMode>,
    global_locked: bool,
}

impl SafeModeManager {
    /// Number of failures before locking a feature
    const FAILURE_THRESHOLD: u32 = 3;
    /// Number of successes needed to auto-unlock
    const SUCCESS_RECOVERY: u32 = 5;
    /// Cooldown period before allowing retry on locked feature
    const COOLDOWN: Duration = Duration::from_secs(60);

    pub fn new() -> Self {
        Self::default()
    }

    /// Record a successful operation
    ///
    /// This resets the failure count and may trigger auto-recovery
    pub fn record_success(&mut self, feature: &str) {
        let state = self.features.entry(feature.to_string()).or_default();
        state.successes += 1;
        state.failures = 0; // Reset failure count on success

        // Auto-unlock after success streak
        if state.locked && state.successes >= Self::SUCCESS_RECOVERY {
            info!(
                "Safe mode auto-recovery for '{}' after {} consecutive successes",
                feature, state.successes
            );
            state.locked = false;
            state.successes = 0;
            state.last_error.clear();
        }
    }

    /// Record a failed operation
    ///
    /// This may trigger feature lock or global lockout
    pub fn record_failure(&mut self, feature: &str, error: &str) {
        let state = self.features.entry(feature.to_string()).or_default();
        state.failures += 1;
        state.successes = 0; // Reset success streak
        state.last_failure = Some(Instant::now());
        state.last_error = error.to_string();

        // Lock feature after threshold
        if state.failures >= Self::FAILURE_THRESHOLD && !state.locked {
            warn!(
                "Safe mode ACTIVATED for '{}' after {} failures: {}",
                feature, state.failures, error
            );
            state.locked = true;
        }

        // Global lockout if multiple features fail
        let locked_count = self.features.values().filter(|s| s.locked).count();
        if locked_count >= 3 && !self.global_locked {
            error!(
                "GLOBAL safe mode activated - {} features locked",
                locked_count
            );
            self.global_locked = true;
        }
    }

    /// Check if a feature is currently locked
    ///
    /// Returns true if:
    /// - Global safe mode is active, OR
    /// - Feature is locked AND cooldown hasn't expired
    pub fn is_locked(&self, feature: &str) -> bool {
        if self.global_locked {
            return true;
        }

        if let Some(state) = self.features.get(feature) {
            if state.locked {
                // Check cooldown - allow retry after cooldown
                if let Some(last) = state.last_failure {
                    if last.elapsed() > Self::COOLDOWN {
                        return false; // Allow retry after cooldown
                    }
                }
                return true;
            }
        }

        false
    }

    /// Get last error for a feature
    #[allow(dead_code)]
    pub fn last_error(&self, feature: &str) -> Option<&str> {
        self.features
            .get(feature)
            .filter(|s| !s.last_error.is_empty())
            .map(|s| s.last_error.as_str())
    }

    /// Get combined last error (most recent from any locked feature)
    #[allow(dead_code)]
    pub fn any_last_error(&self) -> String {
        self.features
            .values()
            .filter(|s| s.locked && !s.last_error.is_empty())
            .map(|s| s.last_error.clone())
            .next()
            .unwrap_or_default()
    }

    /// Manual reset for a specific feature
    #[allow(dead_code)]
    pub fn reset(&mut self, feature: &str) {
        if let Some(state) = self.features.get_mut(feature) {
            info!("Manual safe mode reset for '{}'", feature);
            *state = FeatureSafeMode::default();
        }
    }

    /// Manual global reset - clears all safe mode state
    pub fn reset_all(&mut self) {
        info!("Global safe mode reset");
        self.features.clear();
        self.global_locked = false;
    }

    /// Check if any safe mode is active (feature or global)
    pub fn any_active(&self) -> bool {
        self.global_locked || self.features.values().any(|s| s.locked)
    }

    /// Check if global safe mode is active
    pub fn is_global_locked(&self) -> bool {
        self.global_locked
    }

    /// Get list of currently locked features
    #[allow(dead_code)]
    pub fn locked_features(&self) -> Vec<String> {
        self.features
            .iter()
            .filter(|(_, s)| s.locked)
            .map(|(name, _)| name.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_feature_lock_after_failures() {
        let mut mgr = SafeModeManager::new();

        // Should not be locked initially
        assert!(!mgr.is_locked("governor"));

        // Record failures up to threshold
        for i in 1..=3 {
            mgr.record_failure("governor", &format!("error {}", i));
        }

        // Should be locked after threshold
        assert!(mgr.is_locked("governor"));
    }

    #[test]
    fn test_success_resets_failures() {
        let mut mgr = SafeModeManager::new();

        mgr.record_failure("governor", "error 1");
        mgr.record_failure("governor", "error 2");
        mgr.record_success("governor"); // Should reset

        // Two more failures shouldn't lock (only 2 consecutive)
        mgr.record_failure("governor", "error 3");
        mgr.record_failure("governor", "error 4");

        assert!(!mgr.is_locked("governor"));
    }

    #[test]
    fn test_auto_recovery() {
        let mut mgr = SafeModeManager::new();

        // Lock the feature
        for _ in 0..3 {
            mgr.record_failure("governor", "error");
        }
        assert!(mgr.is_locked("governor"));

        // We need to bypass the cooldown check for testing
        // In real usage, cooldown must expire first
        if let Some(state) = mgr.features.get_mut("governor") {
            state.last_failure = Some(Instant::now() - Duration::from_secs(120));
        }

        // Now record successes
        for _ in 0..5 {
            mgr.record_success("governor");
        }

        assert!(!mgr.any_active());
    }
}
