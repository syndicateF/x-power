//! Helper spawning module
//! 
//! Spawns privileged helper binaries via pkexec for write operations.
//! Each helper is a one-shot binary that validates, writes, and exits.

use std::process::Command;
use std::time::Duration;
use thiserror::Error;
use tokio::time::sleep;

#[derive(Error, Debug)]
pub enum HelperError {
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
const SETTING_DELAY_MS: u64 = 300;

/// Spawn a helper with pkexec
fn spawn_helper(helper_name: &str, args: &[&str]) -> Result<(), HelperError> {
    let helper_path = format!("{}/{}", HELPER_BASE, helper_name);
    
    let output = Command::new("pkexec")
        .arg(&helper_path)
        .args(args)
        .output()?;
    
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

/// Set CPU governor for all cores (sequential with delay)
pub async fn set_governor(governor: &str) -> Result<(), HelperError> {
    let cpu_count = num_cpus::get();
    
    for cpu in 0..cpu_count {
        spawn_helper("x-power-helper-governor", &[&cpu.to_string(), governor])?;
        sleep(Duration::from_millis(WRITE_DELAY_MS)).await;
    }
    
    Ok(())
}

/// Set EPP for all cores (sequential with delay)
pub async fn set_epp(epp: &str) -> Result<(), HelperError> {
    let cpu_count = num_cpus::get();
    
    for cpu in 0..cpu_count {
        spawn_helper("x-power-helper-epp", &[&cpu.to_string(), epp])?;
        sleep(Duration::from_millis(WRITE_DELAY_MS)).await;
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

/// Apply a full power preset with proper delays between settings
pub async fn apply_preset(
    profile: Option<&str>,
    governor: Option<&str>,
    epp: Option<&str>,
    boost: Option<bool>,
) -> Result<(), HelperError> {
    // Platform profile first
    if let Some(p) = profile {
        set_platform_profile(p).await?;
        sleep(Duration::from_millis(SETTING_DELAY_MS)).await;
    }
    
    // Then governor
    if let Some(g) = governor {
        set_governor(g).await?;
        sleep(Duration::from_millis(SETTING_DELAY_MS)).await;
    }
    
    // Then EPP
    if let Some(e) = epp {
        set_epp(e).await?;
        sleep(Duration::from_millis(SETTING_DELAY_MS)).await;
    }
    
    // Finally boost
    if let Some(b) = boost {
        set_boost(b).await?;
    }
    
    Ok(())
}
