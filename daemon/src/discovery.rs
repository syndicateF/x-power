//! Dynamic sysfs discovery
//!
//! RULE: Never assume a path exists. Enumerate everything.
//! This module discovers all system capabilities at runtime
//! without any hardcoded paths or assumptions.

use std::fs;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

/// Discovered CPU frequency policy information
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PolicyInfo {
    /// Policy ID (e.g., 0 for policy0)
    pub id: u32,
    /// Full path to policy directory
    pub path: PathBuf,
    /// CPUs affected by this policy
    pub affected_cpus: Vec<u32>,
    /// Scaling driver name
    pub driver: String,
    /// Available governors for this policy
    pub available_governors: Vec<String>,
    /// Whether EPP is available for this policy
    pub epp_available: bool,
    /// Available EPP values (empty if not available)
    pub available_epp: Vec<String>,
    /// Hardware minimum frequency (kHz)
    pub freq_min_hw: u64,
    /// Hardware maximum frequency (kHz)
    pub freq_max_hw: u64,
    /// Whether frequency limits are writable
    pub freq_controllable: bool,
}

/// Discover all CPU frequency policies dynamically
///
/// Returns empty vec if cpufreq subsystem not available
pub fn enumerate_policies() -> Vec<PolicyInfo> {
    let base = Path::new("/sys/devices/system/cpu/cpufreq");

    if !base.exists() {
        warn!("cpufreq subsystem not found");
        return Vec::new();
    }

    let mut policies = Vec::new();

    // Enumerate all policyN directories
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();

            // Match policyN (not "boost", "schedutil", etc.)
            if name_str.starts_with("policy") {
                if let Some(id_str) = name_str.strip_prefix("policy") {
                    if let Ok(id) = id_str.parse::<u32>() {
                        if let Some(policy) = discover_policy(id, entry.path()) {
                            policies.push(policy);
                        }
                    }
                }
            }
        }
    }

    // Sort by policy ID for consistent ordering
    policies.sort_by_key(|p| p.id);

    info!("Discovered {} CPU policies", policies.len());
    policies
}

fn discover_policy(id: u32, path: PathBuf) -> Option<PolicyInfo> {
    // All reads are optional - missing = use default
    let read_file = |name: &str| -> Option<String> {
        fs::read_to_string(path.join(name))
            .ok()
            .map(|s| s.trim().to_string())
    };

    let read_list = |name: &str| -> Vec<String> {
        read_file(name)
            .map(|s| s.split_whitespace().map(String::from).collect())
            .unwrap_or_default()
    };

    let read_u64 = |name: &str| -> u64 {
        read_file(name)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    };

    let read_cpus = |name: &str| -> Vec<u32> {
        read_file(name)
            .map(|s| {
                s.split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    };

    // Check EPP: must exist AND be readable with valid content
    let epp_path = path.join("energy_performance_preference");
    let epp_available = epp_path.exists()
        && fs::read_to_string(&epp_path)
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

    Some(PolicyInfo {
        id,
        path: path.clone(),
        affected_cpus: read_cpus("affected_cpus"),
        driver: read_file("scaling_driver").unwrap_or_else(|| "unknown".into()),
        available_governors: read_list("scaling_available_governors"),
        epp_available,
        available_epp: if epp_available {
            read_list("energy_performance_available_preferences")
        } else {
            Vec::new()
        },
        freq_min_hw: read_u64("cpuinfo_min_freq"),
        freq_max_hw: read_u64("cpuinfo_max_freq"),
        freq_controllable: is_writable(&path.join("scaling_min_freq"))
            && is_writable(&path.join("scaling_max_freq")),
    })
}

fn is_writable(path: &Path) -> bool {
    use std::fs::OpenOptions;
    path.exists() && OpenOptions::new().write(true).open(path).is_ok()
}

/// AMD P-State mode (normalized enum, not raw string)
///
/// We normalize kernel strings to protect against ABI changes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PstateMode {
    /// Active mode - EPP available, firmware-controlled
    Active,
    /// Passive mode - No EPP, kernel governor-controlled
    Passive,
    /// Guided mode - Hybrid (kernel hints, firmware executes)
    Guided,
    /// Driver disabled
    Disabled,
    /// Not AMD or no amd_pstate driver
    NotApplicable,
    /// Couldn't read status
    Unknown,
}

impl PstateMode {
    /// Parse raw sysfs string to enum
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "active" => Self::Active,
            "passive" => Self::Passive,
            "guided" => Self::Guided,
            "disabled" | "disable" => Self::Disabled,
            _ => Self::Unknown,
        }
    }

    /// Check if this mode supports EPP
    #[allow(dead_code)]
    pub fn supports_epp(&self) -> bool {
        matches!(self, Self::Active | Self::Guided)
    }

    /// Get raw string value
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Passive => "passive",
            Self::Guided => "guided",
            Self::Disabled => "disabled",
            Self::NotApplicable => "n/a",
            Self::Unknown => "unknown",
        }
    }

    /// Human-readable display name
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Active => "Active (EPP)",
            Self::Passive => "Passive (Kernel)",
            Self::Guided => "Guided (Hybrid)",
            Self::Disabled => "Disabled",
            Self::NotApplicable => "Not Applicable",
            Self::Unknown => "Unknown",
        }
    }
}

/// Discover AMD P-State mode (if available)
pub fn discover_pstate_mode() -> PstateMode {
    let status_path = Path::new("/sys/devices/system/cpu/amd_pstate/status");

    if !status_path.exists() {
        // No amd_pstate sysfs = either not AMD or using acpi-cpufreq
        return PstateMode::NotApplicable;
    }

    match fs::read_to_string(status_path) {
        Ok(status) => PstateMode::parse(&status),
        Err(_) => PstateMode::Unknown,
    }
}

/// Platform profile information
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PlatformProfileInfo {
    /// Current profile
    pub current: String,
    /// Available profiles
    pub available: Vec<String>,
    /// Whether profile is writable
    pub writable: bool,
}

/// Discover platform profile capability
pub fn discover_platform_profile() -> Option<PlatformProfileInfo> {
    let path = Path::new("/sys/firmware/acpi/platform_profile");
    let choices_path = Path::new("/sys/firmware/acpi/platform_profile_choices");

    if !path.exists() {
        return None;
    }

    let current = fs::read_to_string(path).ok()?.trim().to_string();
    let available = fs::read_to_string(choices_path)
        .ok()?
        .split_whitespace()
        .map(String::from)
        .collect();

    Some(PlatformProfileInfo {
        current,
        available,
        writable: is_writable(path),
    })
}

/// Boost capability information
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct BoostInfo {
    /// Current boost state
    pub enabled: bool,
    /// Whether boost is writable
    pub writable: bool,
}

/// Discover boost capability
pub fn discover_boost() -> Option<BoostInfo> {
    let path = Path::new("/sys/devices/system/cpu/cpufreq/boost");

    if !path.exists() {
        return None;
    }

    let enabled = fs::read_to_string(path).ok()?.trim() == "1";

    Some(BoostInfo {
        enabled,
        writable: is_writable(path),
    })
}

/// Get kernel version for diagnostics
pub fn kernel_version() -> String {
    fs::read_to_string("/proc/version")
        .ok()
        .and_then(|v| v.split_whitespace().nth(2).map(String::from))
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pstate_mode_parse() {
        assert_eq!(PstateMode::parse("active"), PstateMode::Active);
        assert_eq!(PstateMode::parse("passive"), PstateMode::Passive);
        assert_eq!(PstateMode::parse("PASSIVE"), PstateMode::Passive);
        assert_eq!(PstateMode::parse("guided"), PstateMode::Guided);
        assert_eq!(PstateMode::parse("disabled"), PstateMode::Disabled);
        assert_eq!(PstateMode::parse("unknown_value"), PstateMode::Unknown);
    }

    #[test]
    fn test_pstate_mode_epp_support() {
        assert!(PstateMode::Active.supports_epp());
        assert!(PstateMode::Guided.supports_epp());
        assert!(!PstateMode::Passive.supports_epp());
        assert!(!PstateMode::Disabled.supports_epp());
    }
}
