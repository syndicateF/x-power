//! sysfs reading module - all reads are unprivileged
//! 
//! This module handles dynamic path discovery and safe reading from sysfs.
//! NO WRITES happen here - writes go through helpers.

use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SysfsError {
    #[error("Path not found: {0}")]
    PathNotFound(String),
    #[error("Read failed: {0}")]
    ReadFailed(#[from] std::io::Error),
    #[error("Parse failed: {0}")]
    ParseFailed(String),
}

/// Read and trim a sysfs file
fn read_trimmed(path: &Path) -> Result<String, SysfsError> {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .map_err(SysfsError::ReadFailed)
}

/// Platform Profile (Fn+Q)
pub mod platform_profile {
    use super::*;

    const PATH: &str = "/sys/firmware/acpi/platform_profile";
    #[allow(dead_code)]
    const CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";

    pub fn current() -> Result<String, SysfsError> {
        read_trimmed(Path::new(PATH))
    }

    #[allow(dead_code)]
    pub fn available() -> Result<Vec<String>, SysfsError> {
        let content = read_trimmed(Path::new(CHOICES_PATH))?;
        Ok(content.split_whitespace().map(String::from).collect())
    }

    #[allow(dead_code)]
    pub fn is_available() -> bool {
        Path::new(PATH).exists()
    }
}

/// CPU Governor
pub mod governor {
    use super::*;

    pub fn current() -> Result<String, SysfsError> {
        // Use policy-based path - cpufreq is policy-based, not cpu-based
        read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpufreq/policy0/scaling_governor",
        ))
    }

    #[allow(dead_code)]
    pub fn available() -> Result<Vec<String>, SysfsError> {
        let content = read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpufreq/policy0/scaling_available_governors",
        ))?;
        Ok(content.split_whitespace().map(String::from).collect())
    }

    /// Get all CPU governor paths dynamically
    #[allow(dead_code)]
    pub fn all_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let cpu_base = Path::new("/sys/devices/system/cpu");
        
        if let Ok(entries) = fs::read_dir(cpu_base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                
                // Match cpu0, cpu1, cpu2, etc. (not cpufreq, cpuidle)
                if name_str.starts_with("cpu") && name_str[3..].chars().all(|c| c.is_ascii_digit()) {
                    let gov_path = entry.path().join("cpufreq/scaling_governor");
                    if gov_path.exists() {
                        paths.push(gov_path);
                    }
                }
            }
        }
        
        // Sort by CPU number
        paths.sort_by(|a, b| {
            let num_a = extract_cpu_num(a);
            let num_b = extract_cpu_num(b);
            num_a.cmp(&num_b)
        });
        
        paths
    }
}

/// Energy Performance Preference (EPP)
pub mod epp {
    use super::*;

    pub fn current() -> Result<String, SysfsError> {
        // Use policy-based path
        read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference",
        ))
    }

    #[allow(dead_code)]
    pub fn available() -> Result<Vec<String>, SysfsError> {
        let content = read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpufreq/policy0/energy_performance_available_preferences",
        ))?;
        Ok(content.split_whitespace().map(String::from).collect())
    }

    /// Check if EPP is available - must be readable AND return valid content
    #[allow(dead_code)]
    pub fn is_available() -> bool {
        let path = "/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference";
        std::fs::read_to_string(path)
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    }

    /// Get all CPU EPP paths dynamically
    #[allow(dead_code)]
    pub fn all_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let cpu_base = Path::new("/sys/devices/system/cpu");
        
        if let Ok(entries) = fs::read_dir(cpu_base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                
                if name_str.starts_with("cpu") && name_str[3..].chars().all(|c| c.is_ascii_digit()) {
                    let epp_path = entry.path().join("cpufreq/energy_performance_preference");
                    if epp_path.exists() {
                        paths.push(epp_path);
                    }
                }
            }
        }
        
        paths.sort_by(|a, b| {
            let num_a = extract_cpu_num(a);
            let num_b = extract_cpu_num(b);
            num_a.cmp(&num_b)
        });
        
        paths
    }
}

/// CPU Boost
pub mod boost {
    use super::*;

    const PATH: &str = "/sys/devices/system/cpu/cpufreq/boost";

    pub fn enabled() -> Result<bool, SysfsError> {
        let val = read_trimmed(Path::new(PATH))?;
        Ok(val == "1")
    }

    #[allow(dead_code)]
    pub fn is_available() -> bool {
        Path::new(PATH).exists()
    }

    #[allow(dead_code)]
    pub fn path() -> &'static str {
        PATH
    }
}

/// AMD GPU Power Profile
pub mod amd_gpu {
    use super::*;

    /// Find AMD GPU pp_power_profile_mode path dynamically
    pub fn find_path() -> Option<PathBuf> {
        let drm_base = Path::new("/sys/class/drm");
        
        if let Ok(entries) = fs::read_dir(drm_base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                
                // Look for cardX (not cardX-HDMI, etc.)
                if name_str.starts_with("card") && !name_str.contains('-') {
                    let profile_path = entry.path().join("device/pp_power_profile_mode");
                    if profile_path.exists() {
                        return Some(profile_path);
                    }
                }
            }
        }
        
        None
    }

    /// Current profile ID (first column of active row marked with *)
    pub fn current() -> Result<u32, SysfsError> {
        let path = find_path().ok_or_else(|| SysfsError::PathNotFound("AMD GPU".into()))?;
        let content = read_trimmed(&path)?;
        
        // Parse the table to find the active profile (marked with *)
        for line in content.lines() {
            if line.contains('*') {
                // First column is the profile ID
                if let Some(id_str) = line.split_whitespace().next() {
                    if let Ok(id) = id_str.parse::<u32>() {
                        return Ok(id);
                    }
                }
            }
        }
        
        Err(SysfsError::ParseFailed("Could not find active GPU profile".into()))
    }

    /// Available profile IDs and names (normalized for UI)
    /// 
    /// NOTE: ID 0 is NOT returned here. ID 0 is a special "auto" mode
    /// that resets the driver to automatic profile selection.
    /// Write 0 to reset to auto, but 0 is not a profile itself.
    pub fn available() -> Result<Vec<(u32, String)>, SysfsError> {
        let path = find_path().ok_or_else(|| SysfsError::PathNotFound("AMD GPU".into()))?;
        let content = read_trimmed(&path)?;
        
        let mut profiles = Vec::new();
        
        // NOTE: File has NO header. Each line is: ID NAME [*if active]
        for line in content.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(id) = parts[0].parse::<u32>() {
                    // Get raw name, strip trailing colon and asterisk
                    let raw_name = parts[1]
                        .trim_end_matches(':')
                        .trim_end_matches('*')
                        .to_string();
                    
                    // Normalize: 3D_FULL_SCREEN → 3D Fullscreen
                    let normalized = normalize_gpu_profile_name(&raw_name);
                    profiles.push((id, normalized));
                }
            }
        }
        
        Ok(profiles)
    }

    pub fn is_available() -> bool {
        find_path().is_some()
    }
}

/// Battery hardware info and charge types
/// 
/// NOTE: `conservation_mode` is intentionally NOT exposed here.
/// Testing revealed that Lenovo firmware links `charge_types` and `conservation_mode`:
/// - Long_Life ↔ conservation_mode=1
/// - Standard ↔ conservation_mode=0
/// They are two interfaces to the same setting. We expose only `charge_types`
/// as it's more descriptive and future-proof.
pub mod battery {
    use super::*;
    use std::fs::OpenOptions;
    use std::sync::OnceLock;

    /// Base path for power supply devices
    const POWER_SUPPLY_BASE: &str = "/sys/class/power_supply";

    /// Cached battery path (discovered once, cached forever)
    static BATTERY_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

    /// Dynamically discover the first battery device
    /// Looks for devices with type=Battery (e.g., BAT0, BAT1, BATT, etc.)
    fn discover_battery() -> Option<PathBuf> {
        let base = Path::new(POWER_SUPPLY_BASE);
        if !base.exists() {
            return None;
        }

        if let Ok(entries) = fs::read_dir(base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                let type_path = path.join("type");

                // Check if this is a Battery type device
                if let Ok(content) = fs::read_to_string(&type_path) {
                    if content.trim().eq_ignore_ascii_case("battery") {
                        return Some(path);
                    }
                }
            }
        }
        None
    }

    /// Get cached battery path (discovers on first call)
    pub(crate) fn get_battery_path() -> Option<&'static PathBuf> {
        BATTERY_PATH.get_or_init(discover_battery).as_ref()
    }

    /// Battery hardware info - all fields optional for robustness
    /// across different vendors/firmware implementations.
    #[derive(Debug, Clone, Default)]
    pub struct BatteryInfo {
        pub manufacturer: Option<String>,
        pub model: Option<String>,
        pub technology: Option<String>,
        pub serial: Option<String>,
        pub cycle_count: Option<u32>,
        pub energy_full_uwh: Option<u64>,
        pub energy_full_design_uwh: Option<u64>,
        /// Computed: (energy_full / energy_full_design) * 100, clamped to 0-100
        /// This is informational, not authoritative.
        pub health_percent: Option<f32>,
    }

    /// Backend types for charge control - which kernel interface is in use
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ChargeBackend {
        /// Standard charge_types file (mainline kernel, more descriptive)
        ChargeTypes,
        /// Lenovo ideapad_acpi conservation_mode (LTS/older kernels)
        ConservationMode,
    }

    impl ChargeBackend {
        /// Get string representation for D-Bus exposure
        pub fn as_str(&self) -> &'static str {
            match self {
                ChargeBackend::ChargeTypes => "charge_types",
                ChargeBackend::ConservationMode => "conservation_mode",
            }
        }
    }

    /// Charge type info with writable flag and backend detection
    #[derive(Debug, Clone, Default)]
    pub struct ChargeTypeInfo {
        /// Available charge types (normalized names: "Standard", "Long_Life", etc.)
        pub available: Vec<String>,
        /// Currently active charge type
        pub current: Option<String>,
        /// Whether the daemon can write to the control file
        pub writable: bool,
        /// Which backend is in use (None if no backend available)
        pub backend: Option<ChargeBackend>,
    }

    /// Check if battery is present (dynamically discovered)
    pub fn is_available() -> bool {
        get_battery_path().is_some()
    }

    /// Get the discovered battery device name (e.g., "BAT0", "BAT1")
    #[allow(dead_code)]
    pub fn device_name() -> Option<String> {
        get_battery_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
    }

    /// Read battery hardware info
    ///
    /// All fields are optional - missing files or parse errors
    /// result in None, not errors.
    pub fn info() -> Result<BatteryInfo, SysfsError> {
        let base = match get_battery_path() {
            Some(p) => p,
            None => return Err(SysfsError::PathNotFound("Battery".into())),
        };

        let manufacturer = read_trimmed(&base.join("manufacturer")).ok();
        let model = read_trimmed(&base.join("model_name")).ok();
        let technology = read_trimmed(&base.join("technology")).ok();
        let serial = read_trimmed(&base.join("serial_number")).ok();
        let cycle_count = read_trimmed(&base.join("cycle_count"))
            .ok()
            .and_then(|s| s.parse().ok());
        let energy_full_uwh = read_trimmed(&base.join("energy_full"))
            .ok()
            .and_then(|s| s.parse().ok());
        let energy_full_design_uwh = read_trimmed(&base.join("energy_full_design"))
            .ok()
            .and_then(|s| s.parse().ok());

        // Compute health, handle division by zero
        let health_percent = match (energy_full_uwh, energy_full_design_uwh) {
            (Some(full), Some(design)) if design > 0 => {
                Some(((full as f64 / design as f64) * 100.0).clamp(0.0, 100.0) as f32)
            }
            _ => None,
        };

        Ok(BatteryInfo {
            manufacturer,
            model,
            technology,
            serial,
            cycle_count,
            energy_full_uwh,
            energy_full_design_uwh,
            health_percent,
        })
    }

    /// Lenovo ideapad_acpi conservation_mode constant path
    /// This is dynamically discovered via /sys/bus/platform/drivers/ideapad_acpi/
    const IDEAPAD_DRIVER_BASE: &str = "/sys/bus/platform/drivers/ideapad_acpi";

    /// Find ideapad_acpi conservation_mode path dynamically
    fn find_conservation_mode_path() -> Option<PathBuf> {
        let base = Path::new(IDEAPAD_DRIVER_BASE);
        if !base.exists() {
            return None;
        }

        if let Ok(entries) = fs::read_dir(base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                // Match VPC2004:00 or similar device identifiers
                if name_str.starts_with("VPC") {
                    let path = entry.path().join("conservation_mode");
                    if path.exists() {
                        return Some(path);
                    }
                }
            }
        }
        None
    }

    /// Probe charge_types capability (exists + readable + has valid content + writable)
    fn probe_charge_types() -> Option<(Vec<String>, Option<String>, bool)> {
        let base = get_battery_path()?;
        let path = base.join("charge_types");

        if !path.exists() {
            return None;
        }

        // Read content - must have valid content
        let content = read_trimmed(&path).ok()?;
        if content.is_empty() {
            return None;
        }

        let mut available = Vec::new();
        let mut current = None;

        for part in content.split_whitespace() {
            if part.starts_with('[') && part.ends_with(']') {
                let clean = part.trim_start_matches('[').trim_end_matches(']');
                available.push(clean.to_string());
                current = Some(clean.to_string());
            } else {
                available.push(part.to_string());
            }
        }

        // Must have at least one option
        if available.is_empty() {
            return None;
        }

        // Check writable
        let writable = OpenOptions::new()
            .write(true)
            .open(&path)
            .is_ok();

        Some((available, current, writable))
    }

    /// Probe conservation_mode capability (exists + readable + has valid content + writable)
    fn probe_conservation_mode() -> Option<(Vec<String>, Option<String>, bool)> {
        let path = find_conservation_mode_path()?;

        // Read content - must be 0 or 1
        let content = read_trimmed(&path).ok()?;
        let value: u8 = content.parse().ok()?;

        // Map 0/1 to Standard/Long_Life (normalized names)
        let current = match value {
            0 => Some("Standard".to_string()),
            1 => Some("Long_Life".to_string()),
            _ => None, // Invalid value
        };

        // Conservation mode always offers two options
        let available = vec!["Standard".to_string(), "Long_Life".to_string()];

        // Check writable
        let writable = OpenOptions::new()
            .write(true)
            .open(&path)
            .is_ok();

        Some((available, current, writable))
    }

    /// Get charge type info with automatic backend detection
    ///
    /// Priority:
    /// 1. charge_types (mainline kernel) - if exists + valid + writable
    /// 2. conservation_mode (LTS/older) - if charge_types not available
    ///
    /// Returns ChargeTypeInfo with backend=None if no interface is available
    pub fn charge_type_info() -> Result<ChargeTypeInfo, SysfsError> {
        // First: try charge_types (preferred, more descriptive)
        if let Some((available, current, writable)) = probe_charge_types() {
            return Ok(ChargeTypeInfo {
                available,
                current,
                writable,
                backend: Some(ChargeBackend::ChargeTypes),
            });
        }

        // Fallback: try conservation_mode (Lenovo LTS kernel)
        if let Some((available, current, writable)) = probe_conservation_mode() {
            return Ok(ChargeTypeInfo {
                available,
                current,
                writable,
                backend: Some(ChargeBackend::ConservationMode),
            });
        }

        // No backend available - return empty info (not an error, just unavailable)
        Ok(ChargeTypeInfo {
            available: vec![],
            current: None,
            writable: false,
            backend: None,
        })
    }
}

/// Helper to extract CPU number from path
#[allow(dead_code)]
fn extract_cpu_num(path: &Path) -> u32 {
    path.to_string_lossy()
        .split("cpu")
        .last()
        .and_then(|s| s.split('/').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// CPU driver info
#[allow(dead_code)]
pub fn cpu_driver() -> Result<String, SysfsError> {
    // Use policy-based path
    read_trimmed(Path::new(
        "/sys/devices/system/cpu/cpufreq/policy0/scaling_driver",
    ))
}

/// Number of CPUs
#[allow(dead_code)]
pub fn cpu_count() -> usize {
    num_cpus::get()
}

/// Normalize AMD GPU profile name for UI display
/// 3D_FULL_SCREEN → 3D Fullscreen
/// VIDEO → Video
fn normalize_gpu_profile_name(raw: &str) -> String {
    // Split by underscore, title-case each word
    raw.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let rest: String = chars.collect::<String>().to_lowercase();
                    format!("{}{}", first.to_uppercase().collect::<String>(), rest)
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lenovo ideapad_acpi features
///
/// Dynamically discovers VPC device path (e.g. VPC2004:00) and reads
/// Lenovo-specific sysfs attributes: fan_mode, camera_power, usb_charging, fn_lock.
pub mod lenovo {
    use super::*;
    use std::sync::OnceLock;

    const IDEAPAD_DRIVER_BASE: &str = "/sys/bus/platform/drivers/ideapad_acpi";

    /// Cached VPC device path (discovered once)
    static VPC_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

    /// Discover VPC device path (VPC2004:00 or similar)
    fn discover_vpc() -> Option<PathBuf> {
        let base = Path::new(IDEAPAD_DRIVER_BASE);
        if !base.exists() {
            return None;
        }

        if let Ok(entries) = fs::read_dir(base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("VPC") {
                    return Some(entry.path());
                }
            }
        }
        None
    }

    /// Get cached VPC path
    fn get_vpc_path() -> Option<&'static PathBuf> {
        VPC_PATH.get_or_init(discover_vpc).as_ref()
    }

    /// Read a boolean attribute (0/1) from VPC
    fn read_bool_attr(name: &str) -> Result<bool, SysfsError> {
        let vpc = get_vpc_path().ok_or_else(|| SysfsError::PathNotFound("ideapad VPC".into()))?;
        let val = read_trimmed(&vpc.join(name))?;
        Ok(val != "0")
    }

    /// Check if a VPC attribute exists
    fn attr_available(name: &str) -> bool {
        get_vpc_path()
            .map(|vpc| vpc.join(name).exists())
            .unwrap_or(false)
    }

    // -- Fan Mode --

    pub fn fan_mode_available() -> bool {
        attr_available("fan_mode")
    }

    pub fn fan_mode_current() -> Result<u32, SysfsError> {
        let vpc = get_vpc_path().ok_or_else(|| SysfsError::PathNotFound("ideapad VPC".into()))?;
        let val = read_trimmed(&vpc.join("fan_mode"))?;
        val.parse::<u32>()
            .map_err(|_| SysfsError::ParseFailed(format!("fan_mode: '{}'", val)))
    }

    // -- Camera Power --

    pub fn camera_power_available() -> bool {
        attr_available("camera_power")
    }

    pub fn camera_power_enabled() -> Result<bool, SysfsError> {
        read_bool_attr("camera_power")
    }

    // -- USB Charging --

    pub fn usb_charging_available() -> bool {
        attr_available("usb_charging")
    }

    pub fn usb_charging_enabled() -> Result<bool, SysfsError> {
        read_bool_attr("usb_charging")
    }

    // -- Fn Lock --

    pub fn fn_lock_available() -> bool {
        attr_available("fn_lock")
    }

    pub fn fn_lock_enabled() -> Result<bool, SysfsError> {
        read_bool_attr("fn_lock")
    }
}

/// Power source monitoring (AC adapter and battery status)
///
/// Discovers power supply devices dynamically from /sys/class/power_supply/
pub mod power_source {
    use super::*;
    use std::sync::OnceLock;

    const POWER_SUPPLY_BASE: &str = "/sys/class/power_supply";

    /// Cached AC adapter path
    static AC_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

    /// Discover AC adapter (type = "Mains")
    fn discover_ac() -> Option<PathBuf> {
        let base = Path::new(POWER_SUPPLY_BASE);
        if !base.exists() {
            return None;
        }

        if let Ok(entries) = fs::read_dir(base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                let type_path = path.join("type");
                if let Ok(content) = fs::read_to_string(&type_path) {
                    if content.trim().eq_ignore_ascii_case("mains") {
                        return Some(path);
                    }
                }
            }
        }
        None
    }

    /// Get cached AC adapter path
    fn get_ac_path() -> Option<&'static PathBuf> {
        AC_PATH.get_or_init(discover_ac).as_ref()
    }

    /// Check if AC adapter is available
    pub fn ac_available() -> bool {
        get_ac_path().is_some()
    }

    /// Check if AC is online (plugged in)
    pub fn is_ac_online() -> Result<bool, SysfsError> {
        let ac = get_ac_path().ok_or_else(|| SysfsError::PathNotFound("AC adapter".into()))?;
        let val = read_trimmed(&ac.join("online"))?;
        Ok(val == "1")
    }

    /// Battery capacity (0-100%)
    pub fn battery_capacity() -> Result<u32, SysfsError> {
        let bat = super::battery::get_battery_path()
            .ok_or_else(|| SysfsError::PathNotFound("Battery".into()))?;
        let val = read_trimmed(&bat.join("capacity"))?;
        val.parse::<u32>()
            .map_err(|_| SysfsError::ParseFailed(format!("capacity: '{}'", val)))
    }

    /// Battery status: Charging, Discharging, Not charging, Full, Unknown
    pub fn battery_status() -> Result<String, SysfsError> {
        let bat = super::battery::get_battery_path()
            .ok_or_else(|| SysfsError::PathNotFound("Battery".into()))?;
        read_trimmed(&bat.join("status"))
    }
}

/// Temperature readings from hwmon
///
/// Dynamically discovers hwmon devices by name and reads temp inputs.
pub mod temperature {
    use super::*;

    const HWMON_BASE: &str = "/sys/class/hwmon";

    /// Find hwmon device by name (e.g. "k10temp", "amdgpu")
    fn find_hwmon(name: &str) -> Option<PathBuf> {
        let base = Path::new(HWMON_BASE);
        if !base.exists() {
            return None;
        }

        if let Ok(entries) = fs::read_dir(base) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name_path = entry.path().join("name");
                if let Ok(content) = fs::read_to_string(&name_path) {
                    if content.trim() == name {
                        return Some(entry.path());
                    }
                }
            }
        }
        None
    }

    /// Read temperature in millidegrees and convert to °C
    fn read_temp(hwmon_name: &str, input: &str) -> Result<f64, SysfsError> {
        let hwmon = find_hwmon(hwmon_name)
            .ok_or_else(|| SysfsError::PathNotFound(format!("hwmon:{}", hwmon_name)))?;
        let val = read_trimmed(&hwmon.join(input))?;
        let millideg: i64 = val
            .parse()
            .map_err(|_| SysfsError::ParseFailed(format!("temp: '{}'", val)))?;
        Ok(millideg as f64 / 1000.0)
    }

    /// CPU temperature (k10temp for AMD, coretemp for Intel)
    pub fn cpu_temp() -> Result<f64, SysfsError> {
        // Try AMD first, then Intel
        read_temp("k10temp", "temp1_input")
            .or_else(|_| read_temp("coretemp", "temp1_input"))
    }

    /// GPU temperature (amdgpu hwmon)
    pub fn gpu_temp() -> Result<f64, SysfsError> {
        read_temp("amdgpu", "temp1_input")
    }

    /// Check if CPU temp is readable
    pub fn cpu_temp_available() -> bool {
        cpu_temp().is_ok()
    }

    /// Check if GPU temp is readable
    pub fn gpu_temp_available() -> bool {
        gpu_temp().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_platform_profile_available() {
        // This will pass on systems with platform_profile support
        if platform_profile::is_available() {
            assert!(platform_profile::current().is_ok());
            assert!(!platform_profile::available().unwrap().is_empty());
        }
    }

    #[test]
    fn test_governor_paths() {
        let paths = governor::all_paths();
        // Should have at least one CPU
        assert!(!paths.is_empty());
    }

    #[test]
    fn test_normalize_gpu_profile_name() {
        // 3D_FULL_SCREEN splits to ["3D", "FULL", "SCREEN"] → "3d Full Screen"
        assert_eq!(normalize_gpu_profile_name("3D_FULL_SCREEN"), "3d Full Screen");
        assert_eq!(normalize_gpu_profile_name("VIDEO"), "Video");
        assert_eq!(normalize_gpu_profile_name("VR"), "Vr");
        assert_eq!(normalize_gpu_profile_name("COMPUTE"), "Compute");
        assert_eq!(normalize_gpu_profile_name("CUSTOM"), "Custom");
    }
}
