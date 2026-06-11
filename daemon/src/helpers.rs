//! Helper spawning module
//!
//! Daemon runs as ROOT, calls helpers DIRECTLY (no sudo/pkexec).
//! Each helper is a one-shot binary that validates, writes, and exits.
//! Helpers use POLICY-BASED paths, not CPU-based paths.

use std::process::Command;
use std::thread;
use std::time::Duration;
use thiserror::Error;

use crate::discovery::PolicyInfo;

#[derive(Error, Debug)]
pub enum HelperError {
    #[allow(dead_code)]
    #[error("Helper not found: {0}")]
    NotFound(String),
    #[error("Helper failed: {0}")]
    Failed(String),
    #[error("Spawn failed: {0}")]
    SpawnFailed(#[from] std::io::Error),
}

/// Base path for helper binaries
const HELPER_BASE: &str = "/usr/lib/x-power";

/// Delay between sequential writes (ms)
const WRITE_DELAY_MS: u64 = 50;

/// Delay between different setting types (ms)
#[allow(dead_code)]
const SETTING_DELAY_MS: u64 = 300;

/// Spawn a helper directly (daemon runs as root, no sudo needed)
fn spawn_helper(helper_name: &str, args: &[&str]) -> Result<(), HelperError> {
    let helper_path = format!("{}/{}", HELPER_BASE, helper_name);

    let output = Command::new(&helper_path).args(args).output()?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(HelperError::Failed(stderr.to_string()))
    }
}

/// Set platform profile
pub async fn set_platform_profile(profile: &str) -> Result<(), HelperError> {
    spawn_helper("x-power-helper-profile", &[profile])
}

/// Set CPU governor for all discovered policies
///
/// Uses policy-based paths (not cpu-based)
pub async fn set_governor(policies: &[PolicyInfo], governor: &str) -> Result<(), HelperError> {
    for policy in policies {
        spawn_helper(
            "x-power-helper-governor",
            &[&policy.id.to_string(), governor],
        )?;
        thread::sleep(Duration::from_millis(WRITE_DELAY_MS));
    }
    Ok(())
}

/// Set EPP for all policies that support it
///
/// Only writes to policies where EPP is available
pub async fn set_epp(policies: &[PolicyInfo], epp: &str) -> Result<(), HelperError> {
    for policy in policies.iter().filter(|p| p.epp_available) {
        spawn_helper("x-power-helper-epp", &[&policy.id.to_string(), epp])?;
        thread::sleep(Duration::from_millis(WRITE_DELAY_MS));
    }
    Ok(())
}

/// Set CPU boost
pub async fn set_boost(enabled: bool) -> Result<(), HelperError> {
    let value = if enabled { "1" } else { "0" };
    spawn_helper("x-power-helper-boost", &[value])
}

/// Set AMD GPU power profile
pub async fn set_gpu_profile(profile_id: u32) -> Result<(), HelperError> {
    spawn_helper("x-power-helper-gpu", &[&profile_id.to_string()])
}

/// Set battery charge type
pub async fn set_charge_type(charge_type: &str) -> Result<(), HelperError> {
    spawn_helper("x-power-helper-charge_type", &[charge_type])
}

/// Set Lenovo fan mode
pub async fn set_fan_mode(mode: u32) -> Result<(), HelperError> {
    spawn_helper("x-power-helper-fan_mode", &[&mode.to_string()])
}

/// Set Lenovo camera power
pub async fn set_camera_power(enabled: bool) -> Result<(), HelperError> {
    let value = if enabled { "1" } else { "0" };
    spawn_helper("x-power-helper-camera", &[value])
}

/// Set Lenovo USB charging (always-on)
pub async fn set_usb_charging(enabled: bool) -> Result<(), HelperError> {
    let value = if enabled { "1" } else { "0" };
    spawn_helper("x-power-helper-usb_charging", &[value])
}

/// Set Lenovo Fn lock
pub async fn set_fn_lock(enabled: bool) -> Result<(), HelperError> {
    let value = if enabled { "1" } else { "0" };
    spawn_helper("x-power-helper-fn_lock", &[value])
}

/// Apply a full power preset with proper delays between settings
#[allow(dead_code)]
pub async fn apply_preset(
    policies: &[PolicyInfo],
    profile: Option<&str>,
    governor: Option<&str>,
    epp: Option<&str>,
    boost: Option<bool>,
) -> Result<(), HelperError> {
    // Platform profile first
    if let Some(p) = profile {
        set_platform_profile(p).await?;
        thread::sleep(Duration::from_millis(SETTING_DELAY_MS));
    }

    // Then governor
    if let Some(g) = governor {
        set_governor(policies, g).await?;
        thread::sleep(Duration::from_millis(SETTING_DELAY_MS));
    }

    // Then EPP (only if any policy supports it)
    if let Some(e) = epp {
        if policies.iter().any(|p| p.epp_available) {
            set_epp(policies, e).await?;
            thread::sleep(Duration::from_millis(SETTING_DELAY_MS));
        }
    }

    // Finally boost
    if let Some(b) = boost {
        set_boost(b).await?;
    }

    Ok(())
}
