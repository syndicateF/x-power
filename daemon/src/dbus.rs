//! D-Bus interface for x-power daemon
//! 
//! Exposes power management state and methods via org.xshell.Power

use zbus::{interface, SignalContext};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn, error};

use crate::sysfs;
use crate::helpers;

/// Power daemon state
pub struct PowerState {
    /// Last error message
    pub last_error: String,
    /// Consecutive write failures (for safe mode)
    pub failure_count: u32,
    /// Safe mode active
    pub safe_mode: bool,
}

impl Default for PowerState {
    fn default() -> Self {
        Self {
            last_error: String::new(),
            failure_count: 0,
            safe_mode: false,
        }
    }
}

/// D-Bus interface implementation
pub struct PowerInterface {
    state: Arc<RwLock<PowerState>>,
}

impl PowerInterface {
    pub fn new(state: Arc<RwLock<PowerState>>) -> Self {
        Self { state }
    }
}

#[interface(name = "org.xshell.Power")]
impl PowerInterface {
    // ==================== Properties ====================

    /// Current platform profile (Fn+Q)
    #[zbus(property)]
    async fn platform_profile(&self) -> String {
        sysfs::platform_profile::current().unwrap_or_else(|_| "unknown".into())
    }

    /// Available platform profiles
    #[zbus(property)]
    async fn available_profiles(&self) -> Vec<String> {
        sysfs::platform_profile::available().unwrap_or_default()
    }

    /// Current CPU governor
    #[zbus(property)]
    async fn cpu_governor(&self) -> String {
        sysfs::governor::current().unwrap_or_else(|_| "unknown".into())
    }

    /// Available CPU governors
    #[zbus(property)]
    async fn available_governors(&self) -> Vec<String> {
        sysfs::governor::available().unwrap_or_default()
    }

    /// Current Energy Performance Preference
    #[zbus(property)]
    async fn energy_performance_preference(&self) -> String {
        sysfs::epp::current().unwrap_or_else(|_| "unknown".into())
    }

    /// Available EPP values
    #[zbus(property)]
    async fn available_epp(&self) -> Vec<String> {
        sysfs::epp::available().unwrap_or_default()
    }

    /// CPU boost enabled
    #[zbus(property)]
    async fn cpu_boost_enabled(&self) -> bool {
        sysfs::boost::enabled().unwrap_or(false)
    }

    /// AMD GPU power profile ID
    #[zbus(property)]
    async fn amd_gpu_profile(&self) -> u32 {
        sysfs::amd_gpu::current().unwrap_or(0)
    }

    /// Last error message
    #[zbus(property)]
    async fn last_error(&self) -> String {
        self.state.read().await.last_error.clone()
    }

    /// Safe mode active
    #[zbus(property)]
    async fn safe_mode_active(&self) -> bool {
        self.state.read().await.safe_mode
    }

    /// CPU scaling driver
    #[zbus(property)]
    async fn cpu_driver(&self) -> String {
        sysfs::cpu_driver().unwrap_or_else(|_| "unknown".into())
    }

    /// Number of CPU cores
    #[zbus(property)]
    async fn cpu_count(&self) -> u32 {
        sysfs::cpu_count() as u32
    }

    /// EPP available on this system
    #[zbus(property)]
    async fn epp_available(&self) -> bool {
        sysfs::epp::is_available()
    }

    /// AMD GPU available on this system
    #[zbus(property)]
    async fn amd_gpu_available(&self) -> bool {
        sysfs::amd_gpu::is_available()
    }

    // ==================== Methods ====================

    /// Set platform profile
    async fn set_platform_profile(
        &self,
        #[zbus(signal_context)] ctx: SignalContext<'_>,
        profile: &str,
    ) -> bool {
        // Check safe mode
        if self.state.read().await.safe_mode {
            self.set_error(&ctx, "set_platform_profile", "Safe mode active").await;
            return false;
        }

        // Validate
        let available = sysfs::platform_profile::available().unwrap_or_default();
        if !available.contains(&profile.to_string()) {
            self.set_error(&ctx, "set_platform_profile", 
                &format!("Invalid profile: {}. Available: {:?}", profile, available)).await;
            return false;
        }

        // Execute
        match helpers::set_platform_profile(profile).await {
            Ok(_) => {
                info!("Platform profile set to: {}", profile);
                self.clear_error().await;
                Self::profile_changed(&ctx, profile).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "set_platform_profile", &e.to_string()).await;
                false
            }
        }
    }

    /// Set CPU governor
    async fn set_governor(
        &self,
        #[zbus(signal_context)] ctx: SignalContext<'_>,
        governor: &str,
    ) -> bool {
        if self.state.read().await.safe_mode {
            self.set_error(&ctx, "set_governor", "Safe mode active").await;
            return false;
        }

        let available = sysfs::governor::available().unwrap_or_default();
        if !available.contains(&governor.to_string()) {
            self.set_error(&ctx, "set_governor",
                &format!("Invalid governor: {}. Available: {:?}", governor, available)).await;
            return false;
        }

        match helpers::set_governor(governor).await {
            Ok(_) => {
                info!("Governor set to: {}", governor);
                self.clear_error().await;
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "set_governor", &e.to_string()).await;
                false
            }
        }
    }

    /// Set Energy Performance Preference
    async fn set_epp(
        &self,
        #[zbus(signal_context)] ctx: SignalContext<'_>,
        epp: &str,
    ) -> bool {
        if self.state.read().await.safe_mode {
            self.set_error(&ctx, "set_epp", "Safe mode active").await;
            return false;
        }

        if !sysfs::epp::is_available() {
            self.set_error(&ctx, "set_epp", "EPP not available on this system").await;
            return false;
        }

        let available = sysfs::epp::available().unwrap_or_default();
        if !available.contains(&epp.to_string()) {
            self.set_error(&ctx, "set_epp",
                &format!("Invalid EPP: {}. Available: {:?}", epp, available)).await;
            return false;
        }

        match helpers::set_epp(epp).await {
            Ok(_) => {
                info!("EPP set to: {}", epp);
                self.clear_error().await;
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "set_epp", &e.to_string()).await;
                false
            }
        }
    }

    /// Set CPU boost
    async fn set_cpu_boost(
        &self,
        #[zbus(signal_context)] ctx: SignalContext<'_>,
        enabled: bool,
    ) -> bool {
        if self.state.read().await.safe_mode {
            self.set_error(&ctx, "set_cpu_boost", "Safe mode active").await;
            return false;
        }

        if !sysfs::boost::is_available() {
            self.set_error(&ctx, "set_cpu_boost", "CPU boost not available").await;
            return false;
        }

        match helpers::set_boost(enabled).await {
            Ok(_) => {
                info!("CPU boost set to: {}", enabled);
                self.clear_error().await;
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "set_cpu_boost", &e.to_string()).await;
                false
            }
        }
    }

    /// Set AMD GPU power profile
    async fn set_amd_gpu_profile(
        &self,
        #[zbus(signal_context)] ctx: SignalContext<'_>,
        profile_id: u32,
    ) -> bool {
        if self.state.read().await.safe_mode {
            self.set_error(&ctx, "set_amd_gpu_profile", "Safe mode active").await;
            return false;
        }

        if !sysfs::amd_gpu::is_available() {
            self.set_error(&ctx, "set_amd_gpu_profile", "AMD GPU not available").await;
            return false;
        }

        // Validate profile ID (0-6 typically)
        if profile_id > 6 {
            self.set_error(&ctx, "set_amd_gpu_profile",
                &format!("Invalid profile ID: {}. Must be 0-6", profile_id)).await;
            return false;
        }

        match helpers::set_gpu_profile(profile_id).await {
            Ok(_) => {
                info!("AMD GPU profile set to: {}", profile_id);
                self.clear_error().await;
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "set_amd_gpu_profile", &e.to_string()).await;
                false
            }
        }
    }

    /// Reset safe mode
    async fn reset_safe_mode(&self) {
        let mut state = self.state.write().await;
        state.safe_mode = false;
        state.failure_count = 0;
        state.last_error.clear();
        info!("Safe mode reset");
    }

    // ==================== Signals ====================

    /// Emitted when platform profile changes
    #[zbus(signal)]
    async fn profile_changed(ctx: &SignalContext<'_>, profile: &str) -> zbus::Result<()>;

    /// Emitted when an error occurs
    #[zbus(signal)]
    async fn error_occurred(
        ctx: &SignalContext<'_>,
        operation: &str,
        message: &str,
    ) -> zbus::Result<()>;

    /// Emitted when safe mode is activated
    #[zbus(signal)]
    async fn safe_mode_activated(ctx: &SignalContext<'_>) -> zbus::Result<()>;
}

impl PowerInterface {
    /// Set error and emit signal
    async fn set_error(&self, ctx: &SignalContext<'_>, operation: &str, message: &str) {
        warn!("Error in {}: {}", operation, message);
        self.state.write().await.last_error = message.to_string();
        Self::error_occurred(ctx, operation, message).await.ok();
    }

    /// Clear error state
    async fn clear_error(&self) {
        let mut state = self.state.write().await;
        state.last_error.clear();
        state.failure_count = 0;
    }

    /// Handle write failure with safe mode logic
    async fn handle_failure(&self, ctx: &SignalContext<'_>, operation: &str, message: &str) {
        error!("Write failure in {}: {}", operation, message);
        
        let mut state = self.state.write().await;
        state.last_error = message.to_string();
        state.failure_count += 1;

        // Enter safe mode after 3 consecutive failures
        if state.failure_count >= 3 && !state.safe_mode {
            state.safe_mode = true;
            error!("Safe mode activated after {} failures", state.failure_count);
            drop(state); // Release lock before signal
            Self::safe_mode_activated(ctx).await.ok();
        }

        Self::error_occurred(ctx, operation, message).await.ok();
    }
}
