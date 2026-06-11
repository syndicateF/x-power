//! Smart Persistence - capability-aware state management
//!
//! Rules:
//! 1. Only save settings that are CURRENTLY APPLICABLE
//! 2. Validate on restore against CURRENT capabilities
//! 3. Version the format for future compatibility
//! 4. Hash capabilities to detect kernel/driver changes

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use tracing::{error, info, warn};

use crate::capabilities::Capabilities;

const STATE_FILE: &str = "/var/lib/x-power/state.json";
const STATE_DIR: &str = "/var/lib/x-power";
const STATE_VERSION: u32 = 3; // v3: auto-switch + Lenovo features

/// Power preset — snapshot of power settings for AC or battery mode
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PowerPreset {
    pub platform_profile: Option<String>,
    pub governor: Option<String>,
    pub epp: Option<String>,
    pub cpu_boost: Option<bool>,
    pub amd_gpu_profile: Option<u32>,
}

/// Persistent state with versioning and capability awareness
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PersistentState {
    /// Format version for migration
    #[serde(default = "default_version")]
    pub version: u32,

    /// Capability hash when state was saved
    /// If current caps differ, some settings may not apply
    #[serde(default)]
    pub capability_hash: String,

    /// User-configured settings (only what applies)
    pub platform_profile: Option<String>,
    pub governor: Option<String>,
    /// None = not saved (EPP not available when saved)
    pub epp: Option<String>,
    pub cpu_boost: Option<bool>,
    pub amd_gpu_profile: Option<u32>,
    pub charge_type: Option<String>,

    // v3: Auto AC/Battery switching
    #[serde(default)]
    pub auto_switch_enabled: Option<bool>,
    #[serde(default)]
    pub ac_profile: Option<PowerPreset>,
    #[serde(default)]
    pub battery_profile: Option<PowerPreset>,

    // v3: Lenovo features
    #[serde(default)]
    pub fan_mode: Option<u32>,
    #[serde(default)]
    pub camera_power: Option<bool>,
    #[serde(default)]
    pub usb_charging: Option<bool>,
    #[serde(default)]
    pub fn_lock: Option<bool>,
}

fn default_version() -> u32 {
    1 // Old format without version field
}

impl Default for PersistentState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            capability_hash: String::new(),
            platform_profile: None,
            governor: None,
            epp: None,
            cpu_boost: None,
            amd_gpu_profile: None,
            charge_type: None,
            auto_switch_enabled: None,
            ac_profile: None,
            battery_profile: None,
            fan_mode: None,
            camera_power: None,
            usb_charging: None,
            fn_lock: None,
        }
    }
}

impl PersistentState {
    /// Create new state from current capabilities
    pub fn new_from_caps(caps: &Capabilities) -> Self {
        Self {
            version: STATE_VERSION,
            capability_hash: caps.compute_hash(),
            platform_profile: None,
            governor: None,
            epp: None,
            cpu_boost: None,
            amd_gpu_profile: None,
            charge_type: None,
            auto_switch_enabled: None,
            ac_profile: None,
            battery_profile: None,
            fan_mode: None,
            camera_power: None,
            usb_charging: None,
            fn_lock: None,
        }
    }

    /// Load state from disk, validating against current capabilities
    pub fn load(caps: &Capabilities) -> Self {
        let path = Path::new(STATE_FILE);

        if !path.exists() {
            info!("No persistent state found, using capability-based defaults");
            return Self::defaults_for_caps(caps);
        }

        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to read state file: {}", e);
                return Self::defaults_for_caps(caps);
            }
        };

        let mut state: Self = match serde_json::from_str(&content) {
            Ok(s) => s,
            Err(e) => {
                warn!("Failed to parse state file: {}, using defaults", e);
                return Self::defaults_for_caps(caps);
            }
        };

        // Version migration
        if state.version < STATE_VERSION {
            info!(
                "Migrating state from v{} to v{}",
                state.version, STATE_VERSION
            );
            state = Self::migrate(state, caps);
        }

        // Capability mismatch detection
        let current_hash = caps.compute_hash();
        if state.capability_hash != current_hash && !state.capability_hash.is_empty() {
            warn!("Capability mismatch detected (kernel/driver change?)");
            warn!("  Saved: {}", state.capability_hash);
            warn!("  Current: {}", current_hash);
            state = state.validate_against_caps(caps);
        }

        info!("Loaded persistent state (v{})", state.version);
        state
    }

    /// Validate and filter state against current capabilities
    fn validate_against_caps(self, caps: &Capabilities) -> Self {
        let mut validated = self.clone();

        // Governor: must be in available list
        if let Some(ref gov) = validated.governor {
            if !caps.is_valid_governor(gov) {
                warn!("Saved governor '{}' not available, will use default", gov);
                validated.governor = None;
            }
        }

        // EPP: must be available AND value must be valid
        if validated.epp.is_some() && !caps.epp_available {
            info!("EPP was saved but not available now (pstate mode change?), clearing");
            validated.epp = None;
        } else if let Some(ref epp) = validated.epp {
            if !caps.is_valid_epp(epp) {
                warn!("Saved EPP '{}' not valid, clearing", epp);
                validated.epp = None;
            }
        }

        // Platform profile: must be in available list
        if let Some(ref profile) = validated.platform_profile {
            if let Some(ref pp) = caps.platform_profile {
                if !pp.available.contains(profile) {
                    warn!("Saved profile '{}' not available, clearing", profile);
                    validated.platform_profile = None;
                }
            } else {
                validated.platform_profile = None;
            }
        }

        // GPU profile: must be available
        if validated.amd_gpu_profile.is_some() && !caps.amd_gpu_available {
            validated.amd_gpu_profile = None;
        }

        // Boost: must be available
        if validated.cpu_boost.is_some() && caps.boost.is_none() {
            validated.cpu_boost = None;
        }

        // Update hash to current
        validated.capability_hash = caps.compute_hash();
        validated.version = STATE_VERSION;

        validated
    }

    /// Generate sensible defaults based on current capabilities
    /// Uses CURRENT SYSTEM STATE as defaults (zero hardcoding)
    pub fn defaults_for_caps(caps: &Capabilities) -> Self {
        use crate::sysfs;
        
        let mut state = Self::new_from_caps(caps);

        // Default governor: Use CURRENT governor from system (first policy)
        // This respects whatever the kernel/firmware set at boot
        state.governor = sysfs::governor::current().ok();

        // Default platform profile: Use CURRENT profile from system
        if caps.platform_profile.is_some() {
            state.platform_profile = sysfs::platform_profile::current().ok();
        }

        // EPP: Use CURRENT EPP from system (if available)
        if caps.epp_available {
            state.epp = sysfs::epp::current().ok();
        }
        // else state.epp remains None - intentional!

        // Boost: Use CURRENT boost state from system
        if caps.boost.is_some() {
            state.cpu_boost = sysfs::boost::enabled().ok();
        }

        state
    }

    /// Migrate old version to new
    fn migrate(old: Self, caps: &Capabilities) -> Self {
        // For now, just validate against caps and update version
        let mut new = old.validate_against_caps(caps);
        new.version = STATE_VERSION;
        new
    }

    /// Save current state to disk (atomic write)
    pub fn save(&self) {
        if let Err(e) = fs::create_dir_all(STATE_DIR) {
            error!("Failed to create state directory: {}", e);
            return;
        }

        let json = match serde_json::to_string_pretty(self) {
            Ok(j) => j,
            Err(e) => {
                error!("Failed to serialize state: {}", e);
                return;
            }
        };

        // Atomic write: tmp + rename
        let tmp_path = format!("{}.tmp", STATE_FILE);
        if let Err(e) = fs::write(&tmp_path, &json) {
            error!("Failed to write tmp state: {}", e);
            return;
        }

        // Sync to disk before rename
        if let Ok(file) = fs::File::open(&tmp_path) {
            let _ = file.sync_all();
        }

        if let Err(e) = fs::rename(&tmp_path, STATE_FILE) {
            error!("Failed to rename state file: {}", e);
        } else {
            info!("Saved persistent state");
        }
    }

    /// Update a specific setting and save (capability-aware)
    #[allow(dead_code)]
    pub fn update_and_save(&mut self, caps: &Capabilities, setting: &str, value: Option<&str>) {
        match setting {
            "governor" => {
                if let Some(v) = value {
                    if caps.is_valid_governor(v) {
                        self.governor = Some(v.to_string());
                    }
                }
            }
            "epp" => {
                if let Some(v) = value {
                    if caps.is_valid_epp(v) {
                        self.epp = Some(v.to_string());
                    }
                } else if !caps.epp_available {
                    self.epp = None; // Clear EPP if not available
                }
            }
            "platform_profile" => {
                if let Some(v) = value {
                    if let Some(ref pp) = caps.platform_profile {
                        if pp.available.contains(&v.to_string()) {
                            self.platform_profile = Some(v.to_string());
                        }
                    }
                }
            }
            _ => {
                warn!("Unknown setting for persistence: {}", setting);
                return;
            }
        }

        // Update hash and save
        self.capability_hash = caps.compute_hash();
        self.save();
    }

    /// Update boost setting and save
    #[allow(dead_code)]
    pub fn update_boost(&mut self, caps: &Capabilities, enabled: bool) {
        if caps.boost.is_some() {
            self.cpu_boost = Some(enabled);
            self.capability_hash = caps.compute_hash();
            self.save();
        }
    }

    /// Update GPU profile and save
    #[allow(dead_code)]
    pub fn update_gpu(&mut self, caps: &Capabilities, profile_id: u32) {
        if caps.amd_gpu_available {
            self.amd_gpu_profile = Some(profile_id);
            self.capability_hash = caps.compute_hash();
            self.save();
        }
    }
}
