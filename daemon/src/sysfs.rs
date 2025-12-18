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
    const CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";

    pub fn current() -> Result<String, SysfsError> {
        read_trimmed(Path::new(PATH))
    }

    pub fn available() -> Result<Vec<String>, SysfsError> {
        let content = read_trimmed(Path::new(CHOICES_PATH))?;
        Ok(content.split_whitespace().map(String::from).collect())
    }

    pub fn is_available() -> bool {
        Path::new(PATH).exists()
    }
}

/// CPU Governor
pub mod governor {
    use super::*;

    pub fn current() -> Result<String, SysfsError> {
        // Read from cpu0 as representative
        read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
        ))
    }

    pub fn available() -> Result<Vec<String>, SysfsError> {
        let content = read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors",
        ))?;
        Ok(content.split_whitespace().map(String::from).collect())
    }

    /// Get all CPU governor paths dynamically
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
        read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference",
        ))
    }

    pub fn available() -> Result<Vec<String>, SysfsError> {
        let content = read_trimmed(Path::new(
            "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_available_preferences",
        ))?;
        Ok(content.split_whitespace().map(String::from).collect())
    }

    pub fn is_available() -> bool {
        Path::new("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference").exists()
    }

    /// Get all CPU EPP paths dynamically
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

    pub fn is_available() -> bool {
        Path::new(PATH).exists()
    }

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

    /// Available profile IDs and names
    pub fn available() -> Result<Vec<(u32, String)>, SysfsError> {
        let path = find_path().ok_or_else(|| SysfsError::PathNotFound("AMD GPU".into()))?;
        let content = read_trimmed(&path)?;
        
        let mut profiles = Vec::new();
        
        for line in content.lines().skip(1) { // Skip header
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(id) = parts[0].parse::<u32>() {
                    let name = parts[1].trim_end_matches(':').to_string();
                    profiles.push((id, name));
                }
            }
        }
        
        Ok(profiles)
    }

    pub fn is_available() -> bool {
        find_path().is_some()
    }
}

/// Helper to extract CPU number from path
fn extract_cpu_num(path: &Path) -> u32 {
    path.to_string_lossy()
        .split("cpu")
        .last()
        .and_then(|s| s.split('/').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// CPU driver info
pub fn cpu_driver() -> Result<String, SysfsError> {
    read_trimmed(Path::new(
        "/sys/devices/system/cpu/cpu0/cpufreq/scaling_driver",
    ))
}

/// Number of CPUs
pub fn cpu_count() -> usize {
    num_cpus::get()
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
}
