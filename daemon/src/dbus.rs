//! D-Bus interface for x-power daemon
//!
//! Exposes power management state and methods via org.xshell.Power
//! Uses cached capabilities and smart per-feature safe mode.

use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{error, info, warn};
use zbus::{interface, object_server::SignalEmitter};

use crate::capabilities::Capabilities;
use crate::helpers;
use crate::persistence::{PersistentState, PowerPreset};
use crate::power_monitor::PowerMonitorState;
use crate::safemode::SafeModeManager;
use crate::sysfs;

/// Power daemon runtime state
pub struct PowerState {
    /// Last error message
    pub last_error: String,
}

impl Default for PowerState {
    fn default() -> Self {
        Self {
            last_error: String::new(),
        }
    }
}

/// D-Bus interface implementation
pub struct PowerInterface {
    state: Arc<RwLock<PowerState>>,
    config: Arc<RwLock<PersistentState>>,
    caps: Arc<Capabilities>,
    safemode: Arc<RwLock<SafeModeManager>>,
    monitor_state: Arc<RwLock<PowerMonitorState>>,
}

impl PowerInterface {
    pub fn new(
        state: Arc<RwLock<PowerState>>,
        config: Arc<RwLock<PersistentState>>,
        caps: Arc<Capabilities>,
        safemode: Arc<RwLock<SafeModeManager>>,
        monitor_state: Arc<RwLock<PowerMonitorState>>,
    ) -> Self {
        // Spawn initial restore (best effort, don't block)
        let config_clone = config.clone();
        let caps_clone = caps.clone();
        let safemode_clone = safemode.clone();

        tokio::spawn(async move {
            info!("Restoring persistent state...");
            let cfg = config_clone.read().await;
            let caps = caps_clone.as_ref();

            // When auto-switch is enabled, skip restoring individual power settings
            // (profile, governor, EPP, boost) — the power_monitor will apply the
            // correct preset based on current power source instead.
            let auto_switch_active = cfg.auto_switch_enabled.unwrap_or(false);

            if auto_switch_active {
                info!("Auto-switch enabled — skipping individual power setting restore (power_monitor will apply preset)");
            } else {
                // Restore Platform Profile - validate first
                if let Some(ref profile) = cfg.platform_profile {
                    if caps
                        .platform_profile
                        .as_ref()
                        .map(|pp| pp.available.contains(profile))
                        .unwrap_or(false)
                    {
                        if let Err(e) = helpers::set_platform_profile(profile).await {
                            warn!("Failed to restore profile: {}", e);
                            safemode_clone
                                .write()
                                .await
                                .record_failure("platform_profile", &e.to_string());
                        } else {
                            safemode_clone
                                .write()
                                .await
                                .record_success("platform_profile");
                        }
                    } else {
                        info!("Skipping profile restore: '{}' not available", profile);
                    }
                }

                // Restore Governor - validate against capabilities
                if let Some(ref gov) = cfg.governor {
                    if caps.is_valid_governor(gov) {
                        if let Err(e) = helpers::set_governor(&caps.policies, gov).await {
                            warn!("Failed to restore governor: {}", e);
                            safemode_clone
                                .write()
                                .await
                                .record_failure("governor", &e.to_string());
                        } else {
                            safemode_clone.write().await.record_success("governor");
                        }
                    } else {
                        info!("Skipping governor restore: '{}' not available", gov);
                    }
                }

                // Restore EPP - ONLY if available AND valid
                if caps.epp_available {
                    if let Some(ref epp) = cfg.epp {
                        if caps.is_valid_epp(epp) {
                            if let Err(e) = helpers::set_epp(&caps.policies, epp).await {
                                warn!("Failed to restore EPP: {}", e);
                                safemode_clone
                                    .write()
                                    .await
                                    .record_failure("epp", &e.to_string());
                            } else {
                                safemode_clone.write().await.record_success("epp");
                            }
                        } else {
                            info!("Skipping EPP restore: '{}' not valid", epp);
                        }
                    }
                } else if cfg.epp.is_some() {
                    info!("EPP was saved but not available now, skipping");
                }

                // Restore Boost - if available
                if caps.boost.is_some() {
                    if let Some(boost) = cfg.cpu_boost {
                        if let Err(e) = helpers::set_boost(boost).await {
                            warn!("Failed to restore boost: {}", e);
                            safemode_clone
                                .write()
                                .await
                                .record_failure("boost", &e.to_string());
                        } else {
                            safemode_clone.write().await.record_success("boost");
                        }
                    }
                }
            }

            // GPU restore — always (not part of auto-switch presets in practice)
            if caps.amd_gpu_available {
                if let Some(gpu) = cfg.amd_gpu_profile {
                    if let Err(e) = helpers::set_gpu_profile(gpu).await {
                        warn!("Failed to restore GPU profile: {}", e);
                        safemode_clone
                            .write()
                            .await
                            .record_failure("gpu", &e.to_string());
                    } else {
                        safemode_clone.write().await.record_success("gpu");
                    }
                }
            }

            // Restore Charge Type - if saved and battery available
            if let Some(ref ct) = cfg.charge_type {
                if let Ok(info) = crate::sysfs::battery::charge_type_info() {
                    if info.writable && info.available.contains(ct) {
                        if let Err(e) = helpers::set_charge_type(ct).await {
                            warn!("Failed to restore charge type: {}", e);
                            safemode_clone
                                .write()
                                .await
                                .record_failure("battery", &e.to_string());
                        } else {
                            safemode_clone.write().await.record_success("battery");
                        }
                    } else {
                        info!("Skipping charge type restore: '{}' not available/writable", ct);
                    }
                }
            }

            info!("State restoration complete");
        });

        Self {
            state,
            config,
            caps,
            safemode,
            monitor_state,
        }
    }
}

#[interface(name = "org.xshell.Power")]
impl PowerInterface {
    // ==================== Capability Properties (from cache) ====================

    /// Kernel version for diagnostics
    #[zbus(property)]
    async fn kernel_version(&self) -> String {
        self.caps.kernel_version.clone()
    }

    /// AMD P-State mode (Active/Passive/Guided/etc.)
    #[zbus(property)]
    async fn amd_pstate_mode(&self) -> String {
        self.caps.pstate_mode.display_name().to_string()
    }

    /// Number of CPU frequency policies
    #[zbus(property)]
    async fn policy_count(&self) -> u32 {
        self.caps.policy_count as u32
    }

    /// Number of CPU cores
    #[zbus(property)]
    async fn cpu_count(&self) -> u32 {
        self.caps.cpu_count as u32
    }

    /// CPU scaling driver
    #[zbus(property)]
    async fn cpu_driver(&self) -> String {
        self.caps.primary_driver.clone()
    }

    /// EPP available on this system
    #[zbus(property)]
    async fn epp_available(&self) -> bool {
        self.caps.epp_available
    }

    /// EPP controllable by user (available AND governor != performance)
    #[zbus(property)]
    async fn epp_controllable(&self) -> bool {
        if !self.caps.epp_available {
            return false;
        }
        let gov = sysfs::governor::current().unwrap_or_default();
        gov != "performance"
    }

    /// AMD GPU available on this system
    #[zbus(property)]
    async fn amd_gpu_available(&self) -> bool {
        self.caps.amd_gpu_available
    }

    // ==================== Current Value Properties ====================

    /// Current platform profile (Fn+Q)
    #[zbus(property)]
    async fn platform_profile(&self) -> String {
        sysfs::platform_profile::current().unwrap_or_else(|_| "unknown".into())
    }

    /// Available platform profiles (from cache)
    #[zbus(property)]
    async fn available_profiles(&self) -> Vec<String> {
        self.caps
            .platform_profile
            .as_ref()
            .map(|pp| pp.available.clone())
            .unwrap_or_default()
    }

    /// Current CPU governor
    #[zbus(property)]
    async fn cpu_governor(&self) -> String {
        sysfs::governor::current().unwrap_or_else(|_| "unknown".into())
    }

    /// Available CPU governors (from cache)
    #[zbus(property)]
    async fn available_governors(&self) -> Vec<String> {
        self.caps.available_governors.clone()
    }

    /// Current Energy Performance Preference
    #[zbus(property)]
    async fn energy_performance_preference(&self) -> String {
        if self.caps.epp_available {
            sysfs::epp::current().unwrap_or_else(|_| "unknown".into())
        } else {
            "unavailable".into()
        }
    }

    /// Available EPP values (from cache)
    #[zbus(property)]
    async fn available_epp(&self) -> Vec<String> {
        self.caps.available_epp.clone()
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

    /// Available AMD GPU profiles (id, name)
    #[zbus(property)]
    async fn available_amd_gpu_profiles(&self) -> Vec<(u32, String)> {
        self.caps.amd_gpu_profiles.clone()
    }

    // ==================== State Properties ====================

    /// Last error message
    #[zbus(property)]
    async fn last_error(&self) -> String {
        self.state.read().await.last_error.clone()
    }

    /// Safe mode active (any feature locked)
    #[zbus(property)]
    async fn safe_mode_active(&self) -> bool {
        self.safemode.read().await.any_active()
    }

    // ==================== Battery Properties ====================

    /// Battery available on this system
    #[zbus(property)]
    async fn battery_available(&self) -> bool {
        sysfs::battery::is_available()
    }

    /// Battery hardware info tuple
    #[zbus(property)]
    async fn battery_info(
        &self,
    ) -> (
        String, // manufacturer
        String, // model
        String, // technology
        String, // serial
        i32,    // cycle_count (-1 if unknown)
        i64,    // energy_full_uwh (-1 if unknown)
        i64,    // energy_full_design_uwh (-1 if unknown)
        f64,    // health_percent (-1.0 if unknown)
    ) {
        match sysfs::battery::info() {
            Ok(info) => (
                info.manufacturer.unwrap_or_else(|| "unknown".into()),
                info.model.unwrap_or_else(|| "unknown".into()),
                info.technology.unwrap_or_else(|| "unknown".into()),
                info.serial.unwrap_or_else(|| "unknown".into()),
                info.cycle_count.map(|c| c as i32).unwrap_or(-1),
                info.energy_full_uwh.map(|e| e as i64).unwrap_or(-1),
                info.energy_full_design_uwh.map(|e| e as i64).unwrap_or(-1),
                info.health_percent.map(|h| h as f64).unwrap_or(-1.0),
            ),
            Err(_) => (
                "unknown".into(),
                "unknown".into(),
                "unknown".into(),
                "unknown".into(),
                -1,
                -1,
                -1,
                -1.0,
            ),
        }
    }

    /// Available charge types
    #[zbus(property)]
    async fn available_charge_types(&self) -> Vec<String> {
        sysfs::battery::charge_type_info()
            .map(|i| i.available)
            .unwrap_or_default()
    }

    /// Current charge type
    #[zbus(property)]
    async fn charge_type(&self) -> String {
        sysfs::battery::charge_type_info()
            .ok()
            .and_then(|i| i.current)
            .unwrap_or_else(|| "unknown".to_string())
    }

    /// Whether charge type can be changed
    #[zbus(property)]
    async fn charge_type_writable(&self) -> bool {
        sysfs::battery::charge_type_info()
            .map(|i| i.writable)
            .unwrap_or(false)
    }

    /// Which backend is being used for charge control (informational)
    /// Returns: "charge_types", "conservation_mode", or "none"
    #[zbus(property)]
    async fn charge_backend(&self) -> String {
        sysfs::battery::charge_type_info()
            .ok()
            .and_then(|i| i.backend)
            .map(|b| b.as_str().to_string())
            .unwrap_or_else(|| "none".to_string())
    }

    // ==================== Methods ====================

    /// Restore saved state (called by systemd-sleep hook)
    async fn restore_state(&self) {
        info!("RestoreState called via D-Bus");
        let cfg = self.config.read().await;
        let caps = self.caps.as_ref();

        // Best effort restore with validation
        if let Some(ref profile) = cfg.platform_profile {
            if caps
                .platform_profile
                .as_ref()
                .map(|pp| pp.available.contains(profile))
                .unwrap_or(false)
            {
                helpers::set_platform_profile(profile).await.ok();
            }
        }

        if let Some(ref gov) = cfg.governor {
            if caps.is_valid_governor(gov) {
                helpers::set_governor(&caps.policies, gov).await.ok();
            }
        }

        if caps.epp_available {
            if let Some(ref epp) = cfg.epp {
                if caps.is_valid_epp(epp) {
                    helpers::set_epp(&caps.policies, epp).await.ok();
                }
            }
        }

        if caps.boost.is_some() {
            if let Some(boost) = cfg.cpu_boost {
                helpers::set_boost(boost).await.ok();
            }
        }

        if caps.amd_gpu_available {
            if let Some(gpu) = cfg.amd_gpu_profile {
                helpers::set_gpu_profile(gpu).await.ok();
            }
        }
    }

    /// Set platform profile
    async fn set_platform_profile(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        profile: &str,
    ) -> bool {
        // Check safe mode
        if self.safemode.read().await.is_locked("platform_profile") {
            self.set_error(&ctx, "set_platform_profile", "Feature locked by safe mode")
                .await;
            return false;
        }

        // Validate against cached capabilities
        let valid = self
            .caps
            .platform_profile
            .as_ref()
            .map(|pp| pp.available.contains(&profile.to_string()))
            .unwrap_or(false);

        if !valid {
            self.set_error(
                &ctx,
                "set_platform_profile",
                &format!("Invalid profile: {}", profile),
            )
            .await;
            return false;
        }

        // Execute
        match helpers::set_platform_profile(profile).await {
            Ok(_) => {
                info!("Platform profile set to: {}", profile);
                self.clear_error().await;
                self.safemode
                    .write()
                    .await
                    .record_success("platform_profile");

                // Save state
                {
                    let mut cfg = self.config.write().await;
                    cfg.platform_profile = Some(profile.to_string());
                    cfg.save();
                }

                Self::profile_changed(&ctx, profile).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "platform_profile", &e.to_string())
                    .await;
                false
            }
        }
    }

    /// Set CPU governor
    async fn set_governor(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        governor: &str,
    ) -> bool {
        if self.safemode.read().await.is_locked("governor") {
            self.set_error(&ctx, "set_governor", "Feature locked by safe mode")
                .await;
            return false;
        }

        // Validate against cached capabilities
        if !self.caps.is_valid_governor(governor) {
            self.set_error(
                &ctx,
                "set_governor",
                &format!(
                    "Invalid governor: {}. Available: {:?}",
                    governor, self.caps.available_governors
                ),
            )
            .await;
            return false;
        }

        match helpers::set_governor(&self.caps.policies, governor).await {
            Ok(_) => {
                info!("Governor set to: {}", governor);
                self.clear_error().await;
                self.safemode.write().await.record_success("governor");

                // Save state
                {
                    let mut cfg = self.config.write().await;
                    cfg.governor = Some(governor.to_string());
                    cfg.save();
                }

                Self::governor_changed(&ctx, governor).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "governor", &e.to_string()).await;
                false
            }
        }
    }

    /// Set Energy Performance Preference
    async fn set_epp(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        epp: &str,
    ) -> bool {
        if self.safemode.read().await.is_locked("epp") {
            self.set_error(&ctx, "set_epp", "Feature locked by safe mode")
                .await;
            return false;
        }

        // Check availability from cached capabilities
        if !self.caps.epp_available {
            self.set_error(
                &ctx,
                "set_epp",
                "EPP not available (passive pstate mode)",
            )
            .await;
            return false;
        }

        // Validate against cached capabilities
        if !self.caps.is_valid_epp(epp) {
            self.set_error(
                &ctx,
                "set_epp",
                &format!(
                    "Invalid EPP: {}. Available: {:?}",
                    epp, self.caps.available_epp
                ),
            )
            .await;
            return false;
        }

        match helpers::set_epp(&self.caps.policies, epp).await {
            Ok(_) => {
                info!("EPP set to: {}", epp);
                self.clear_error().await;
                self.safemode.write().await.record_success("epp");

                // Save state
                {
                    let mut cfg = self.config.write().await;
                    cfg.epp = Some(epp.to_string());
                    cfg.save();
                }

                Self::epp_changed(&ctx, epp).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "epp", &e.to_string()).await;
                false
            }
        }
    }

    /// Set CPU boost
    async fn set_cpu_boost(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        enabled: bool,
    ) -> bool {
        if self.safemode.read().await.is_locked("boost") {
            self.set_error(&ctx, "set_cpu_boost", "Feature locked by safe mode")
                .await;
            return false;
        }

        if self.caps.boost.is_none() {
            self.set_error(&ctx, "set_cpu_boost", "CPU boost not available")
                .await;
            return false;
        }

        match helpers::set_boost(enabled).await {
            Ok(_) => {
                info!("CPU boost set to: {}", enabled);
                self.clear_error().await;
                self.safemode.write().await.record_success("boost");

                // Save state
                {
                    let mut cfg = self.config.write().await;
                    cfg.cpu_boost = Some(enabled);
                    cfg.save();
                }

                Self::boost_changed(&ctx, enabled).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "boost", &e.to_string()).await;
                false
            }
        }
    }

    /// Set AMD GPU power profile
    async fn set_amd_gpu_profile(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        profile_id: u32,
    ) -> bool {
        if self.safemode.read().await.is_locked("gpu") {
            self.set_error(&ctx, "set_amd_gpu_profile", "Feature locked by safe mode")
                .await;
            return false;
        }

        if !self.caps.amd_gpu_available {
            self.set_error(&ctx, "set_amd_gpu_profile", "AMD GPU not available")
                .await;
            return false;
        }

        // Validate profile ID
        if profile_id > 6 {
            self.set_error(
                &ctx,
                "set_amd_gpu_profile",
                &format!("Invalid profile ID: {}. Must be 0-6", profile_id),
            )
            .await;
            return false;
        }

        match helpers::set_gpu_profile(profile_id).await {
            Ok(_) => {
                info!("AMD GPU profile set to: {}", profile_id);
                self.clear_error().await;
                self.safemode.write().await.record_success("gpu");

                // Save state
                {
                    let mut cfg = self.config.write().await;
                    cfg.amd_gpu_profile = Some(profile_id);
                    cfg.save();
                }

                Self::gpu_profile_changed(&ctx, profile_id).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "gpu", &e.to_string()).await;
                false
            }
        }
    }

    /// Set battery charge type
    async fn set_charge_type(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        charge_type: &str,
    ) -> bool {
        if self.safemode.read().await.is_locked("battery") {
            self.set_error(&ctx, "set_charge_type", "Feature locked by safe mode")
                .await;
            return false;
        }

        if !sysfs::battery::is_available() {
            self.set_error(&ctx, "set_charge_type", "Battery not available")
                .await;
            return false;
        }

        let info = match sysfs::battery::charge_type_info() {
            Ok(i) => i,
            Err(e) => {
                self.set_error(&ctx, "set_charge_type", &e.to_string())
                    .await;
                return false;
            }
        };

        if !info.available.contains(&charge_type.to_string()) {
            self.set_error(
                &ctx,
                "set_charge_type",
                &format!(
                    "Invalid type: {}. Available: {:?}",
                    charge_type, info.available
                ),
            )
            .await;
            return false;
        }

        if !info.writable {
            self.set_error(
                &ctx,
                "set_charge_type",
                "Charge types not writable on this system",
            )
            .await;
            return false;
        }

        match helpers::set_charge_type(charge_type).await {
            Ok(_) => {
                info!("Charge type set to: {}", charge_type);
                self.clear_error().await;
                self.safemode.write().await.record_success("battery");

                // Persist charge type
                {
                    let mut cfg = self.config.write().await;
                    cfg.charge_type = Some(charge_type.to_string());
                    cfg.save();
                }

                Self::charge_mode_changed(&ctx, charge_type).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "battery", &e.to_string()).await;
                false
            }
        }
    }

    /// Reset safe mode for all features
    async fn reset_safe_mode(&self) {
        self.safemode.write().await.reset_all();
        info!("Safe mode reset via D-Bus");
    }

    // ==================== Power Source Properties ====================

    /// Current power source: "ac", "battery", or "unknown"
    #[zbus(property)]
    async fn power_source(&self) -> String {
        self.monitor_state.read().await.current_source.as_str().to_string()
    }

    /// Battery capacity (0-100%)
    #[zbus(property)]
    async fn battery_capacity(&self) -> u32 {
        sysfs::power_source::battery_capacity().unwrap_or(0)
    }

    /// Battery status: Charging, Discharging, Not charging, Full
    #[zbus(property)]
    async fn battery_status(&self) -> String {
        sysfs::power_source::battery_status().unwrap_or_else(|_| "Unknown".to_string())
    }

    /// AC adapter available
    #[zbus(property)]
    async fn ac_adapter_available(&self) -> bool {
        self.caps.ac_adapter_available
    }

    // ==================== Temperature Properties ====================

    /// CPU temperature in °C
    #[zbus(property)]
    async fn cpu_temp(&self) -> f64 {
        sysfs::temperature::cpu_temp().unwrap_or(-1.0)
    }

    /// GPU temperature in °C
    #[zbus(property)]
    async fn gpu_temp(&self) -> f64 {
        sysfs::temperature::gpu_temp().unwrap_or(-1.0)
    }

    /// CPU temp sensor available
    #[zbus(property)]
    async fn cpu_temp_available(&self) -> bool {
        self.caps.cpu_temp_available
    }

    /// GPU temp sensor available
    #[zbus(property)]
    async fn gpu_temp_available(&self) -> bool {
        self.caps.gpu_temp_available
    }

    // ==================== Auto-Switch Properties ====================

    /// Whether auto AC/battery switching is enabled
    #[zbus(property)]
    async fn auto_switch_enabled(&self) -> bool {
        self.config.read().await.auto_switch_enabled.unwrap_or(false)
    }

    // ==================== Lenovo Feature Properties ====================

    /// Fan mode available
    #[zbus(property)]
    async fn fan_mode_available(&self) -> bool {
        self.caps.fan_mode_available
    }

    /// Current fan mode (read from sysfs)
    #[zbus(property)]
    async fn fan_mode(&self) -> u32 {
        if self.caps.fan_mode_available {
            sysfs::lenovo::fan_mode_current().unwrap_or(0)
        } else {
            0
        }
    }

    /// Camera power available
    #[zbus(property)]
    async fn camera_power_available(&self) -> bool {
        self.caps.camera_power_available
    }

    /// Camera power state
    #[zbus(property)]
    async fn camera_power(&self) -> bool {
        if self.caps.camera_power_available {
            sysfs::lenovo::camera_power_enabled().unwrap_or(false)
        } else {
            false
        }
    }

    /// USB charging available
    #[zbus(property)]
    async fn usb_charging_available(&self) -> bool {
        self.caps.usb_charging_available
    }

    /// USB charging (always-on) state
    #[zbus(property)]
    async fn usb_charging(&self) -> bool {
        if self.caps.usb_charging_available {
            sysfs::lenovo::usb_charging_enabled().unwrap_or(false)
        } else {
            false
        }
    }

    /// Fn lock available
    #[zbus(property)]
    async fn fn_lock_available(&self) -> bool {
        self.caps.fn_lock_available
    }

    /// Fn lock state
    #[zbus(property)]
    async fn fn_lock(&self) -> bool {
        if self.caps.fn_lock_available {
            sysfs::lenovo::fn_lock_enabled().unwrap_or(false)
        } else {
            false
        }
    }
    // ==================== Stored AC/Battery Preset Properties ====================

    /// Stored AC preset: platform profile
    #[zbus(property)]
    async fn ac_preset_profile(&self) -> String {
        let cfg = self.config.read().await;
        cfg.ac_profile.as_ref()
            .and_then(|p| p.platform_profile.clone())
            .unwrap_or_default()
    }

    /// Stored AC preset: governor
    #[zbus(property)]
    async fn ac_preset_governor(&self) -> String {
        let cfg = self.config.read().await;
        cfg.ac_profile.as_ref()
            .and_then(|p| p.governor.clone())
            .unwrap_or_default()
    }

    /// Stored AC preset: EPP
    #[zbus(property)]
    async fn ac_preset_epp(&self) -> String {
        let cfg = self.config.read().await;
        cfg.ac_profile.as_ref()
            .and_then(|p| p.epp.clone())
            .unwrap_or_default()
    }

    /// Stored AC preset: CPU boost
    #[zbus(property)]
    async fn ac_preset_boost(&self) -> bool {
        let cfg = self.config.read().await;
        cfg.ac_profile.as_ref()
            .and_then(|p| p.cpu_boost)
            .unwrap_or(true)
    }

    /// Stored AC preset: AMD GPU profile
    #[zbus(property)]
    async fn ac_preset_gpu(&self) -> u32 {
        let cfg = self.config.read().await;
        cfg.ac_profile.as_ref()
            .and_then(|p| p.amd_gpu_profile)
            .unwrap_or(0)
    }

    /// Stored battery preset: platform profile
    #[zbus(property)]
    async fn battery_preset_profile(&self) -> String {
        let cfg = self.config.read().await;
        cfg.battery_profile.as_ref()
            .and_then(|p| p.platform_profile.clone())
            .unwrap_or_default()
    }

    /// Stored battery preset: governor
    #[zbus(property)]
    async fn battery_preset_governor(&self) -> String {
        let cfg = self.config.read().await;
        cfg.battery_profile.as_ref()
            .and_then(|p| p.governor.clone())
            .unwrap_or_default()
    }

    /// Stored battery preset: EPP
    #[zbus(property)]
    async fn battery_preset_epp(&self) -> String {
        let cfg = self.config.read().await;
        cfg.battery_profile.as_ref()
            .and_then(|p| p.epp.clone())
            .unwrap_or_default()
    }

    /// Stored battery preset: CPU boost
    #[zbus(property)]
    async fn battery_preset_boost(&self) -> bool {
        let cfg = self.config.read().await;
        cfg.battery_profile.as_ref()
            .and_then(|p| p.cpu_boost)
            .unwrap_or(false)
    }

    /// Stored battery preset: AMD GPU profile
    #[zbus(property)]
    async fn battery_preset_gpu(&self) -> u32 {
        let cfg = self.config.read().await;
        cfg.battery_profile.as_ref()
            .and_then(|p| p.amd_gpu_profile)
            .unwrap_or(0)
    }

    // ==================== Auto-Switch Methods ====================

    /// Enable/disable automatic AC/battery profile switching
    async fn set_auto_switch(&self, enabled: bool) {
        let mut cfg = self.config.write().await;
        cfg.auto_switch_enabled = Some(enabled);
        cfg.save();
        info!("Auto-switch {}", if enabled { "enabled" } else { "disabled" });
    }

    /// Set AC power preset (applied when charger is plugged in)
    async fn set_ac_profile(
        &self,
        profile: &str,
        governor: &str,
        epp: &str,
        boost: bool,
        gpu: u32,
    ) {
        let preset = PowerPreset {
            platform_profile: if profile.is_empty() { None } else { Some(profile.to_string()) },
            governor: if governor.is_empty() { None } else { Some(governor.to_string()) },
            epp: if epp.is_empty() { None } else { Some(epp.to_string()) },
            cpu_boost: Some(boost),
            amd_gpu_profile: if gpu == u32::MAX { None } else { Some(gpu) },
        };
        let mut cfg = self.config.write().await;
        cfg.ac_profile = Some(preset);
        cfg.save();
        info!("AC profile preset saved");
    }

    /// Set battery power preset (applied when charger is unplugged)
    async fn set_battery_profile(
        &self,
        profile: &str,
        governor: &str,
        epp: &str,
        boost: bool,
        gpu: u32,
    ) {
        let preset = PowerPreset {
            platform_profile: if profile.is_empty() { None } else { Some(profile.to_string()) },
            governor: if governor.is_empty() { None } else { Some(governor.to_string()) },
            epp: if epp.is_empty() { None } else { Some(epp.to_string()) },
            cpu_boost: Some(boost),
            amd_gpu_profile: if gpu == u32::MAX { None } else { Some(gpu) },
        };
        let mut cfg = self.config.write().await;
        cfg.battery_profile = Some(preset);
        cfg.save();
        info!("Battery profile preset saved");
    }

    // ==================== Lenovo Feature Methods ====================

    /// Set fan mode
    async fn set_fan_mode(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        mode: u32,
    ) -> bool {
        if !self.caps.fan_mode_available {
            warn!("Fan mode not available on this system");
            return false;
        }

        if self.safemode.read().await.is_locked("fan_mode") {
            self.set_error(&ctx, "fan_mode", "Feature locked by safe mode").await;
            return false;
        }

        match helpers::set_fan_mode(mode).await {
            Ok(_) => {
                info!("Fan mode set to: {}", mode);
                self.clear_error().await;
                self.safemode.write().await.record_success("fan_mode");

                // Persist
                {
                    let mut cfg = self.config.write().await;
                    cfg.fan_mode = Some(mode);
                    cfg.save();
                }

                Self::fan_mode_set(&ctx, mode).await.ok();
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "fan_mode", &e.to_string()).await;
                false
            }
        }
    }

    /// Set camera power
    async fn set_camera_power(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        enabled: bool,
    ) -> bool {
        if !self.caps.camera_power_available {
            warn!("Camera power not available on this system");
            return false;
        }

        match helpers::set_camera_power(enabled).await {
            Ok(_) => {
                info!("Camera power set to: {}", enabled);
                self.clear_error().await;
                {
                    let mut cfg = self.config.write().await;
                    cfg.camera_power = Some(enabled);
                    cfg.save();
                }
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "camera_power", &e.to_string()).await;
                false
            }
        }
    }

    /// Set USB charging (always-on)
    async fn set_usb_charging(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        enabled: bool,
    ) -> bool {
        if !self.caps.usb_charging_available {
            warn!("USB charging not available on this system");
            return false;
        }

        match helpers::set_usb_charging(enabled).await {
            Ok(_) => {
                info!("USB charging set to: {}", enabled);
                self.clear_error().await;
                {
                    let mut cfg = self.config.write().await;
                    cfg.usb_charging = Some(enabled);
                    cfg.save();
                }
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "usb_charging", &e.to_string()).await;
                false
            }
        }
    }

    /// Set Fn lock
    async fn set_fn_lock(
        &self,
        #[zbus(signal_context)] ctx: SignalEmitter<'_>,
        enabled: bool,
    ) -> bool {
        if !self.caps.fn_lock_available {
            warn!("Fn lock not available on this system");
            return false;
        }

        match helpers::set_fn_lock(enabled).await {
            Ok(_) => {
                info!("Fn lock set to: {}", enabled);
                self.clear_error().await;
                {
                    let mut cfg = self.config.write().await;
                    cfg.fn_lock = Some(enabled);
                    cfg.save();
                }
                true
            }
            Err(e) => {
                self.handle_failure(&ctx, "fn_lock", &e.to_string()).await;
                false
            }
        }
    }

    // ==================== Signals ====================

    #[zbus(signal)]
    async fn profile_changed(ctx: &SignalEmitter<'_>, profile: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn governor_changed(ctx: &SignalEmitter<'_>, governor: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn epp_changed(ctx: &SignalEmitter<'_>, epp: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn boost_changed(ctx: &SignalEmitter<'_>, enabled: bool) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn gpu_profile_changed(ctx: &SignalEmitter<'_>, profile_id: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn charge_mode_changed(ctx: &SignalEmitter<'_>, charge_type: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn fan_mode_set(ctx: &SignalEmitter<'_>, mode: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn power_source_switched(ctx: &SignalEmitter<'_>, source: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn error_occurred(
        ctx: &SignalEmitter<'_>,
        operation: &str,
        message: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn safe_mode_activated(ctx: &SignalEmitter<'_>) -> zbus::Result<()>;
}

impl PowerInterface {
    async fn set_error(&self, ctx: &SignalEmitter<'_>, operation: &str, message: &str) {
        warn!("Error in {}: {}", operation, message);
        self.state.write().await.last_error = message.to_string();
        Self::error_occurred(ctx, operation, message).await.ok();
    }

    async fn clear_error(&self) {
        self.state.write().await.last_error.clear();
    }

    async fn handle_failure(&self, ctx: &SignalEmitter<'_>, feature: &str, message: &str) {
        error!("Write failure in {}: {}", feature, message);

        self.state.write().await.last_error = message.to_string();
        self.safemode.write().await.record_failure(feature, message);

        // Check if global safe mode activated
        if self.safemode.read().await.is_global_locked() {
            error!("Global safe mode activated");
            Self::safe_mode_activated(ctx).await.ok();
        }

        Self::error_occurred(ctx, feature, message).await.ok();
    }
}
