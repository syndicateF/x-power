//! Power Source Monitor - AC/Battery auto-switching
//!
//! Polls sysfs power_supply to detect AC plug/unplug events
//! and automatically applies the appropriate power preset.

use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::time::{self, Duration};
use tracing::{info, warn};

use crate::capabilities::Capabilities;
use crate::helpers;
use crate::persistence::PersistentState;
use crate::safemode::SafeModeManager;
use crate::sysfs;

/// Poll interval for AC status
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// Power source state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery,
    Unknown,
}

impl PowerSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            PowerSource::Ac => "ac",
            PowerSource::Battery => "battery",
            PowerSource::Unknown => "unknown",
        }
    }
}

/// Shared power source state for D-Bus access
pub struct PowerMonitorState {
    pub current_source: PowerSource,
}

impl Default for PowerMonitorState {
    fn default() -> Self {
        Self {
            current_source: PowerSource::Unknown,
        }
    }
}

/// Start the power source monitoring task
///
/// Returns a shared state handle for D-Bus to read current power source
pub fn start_monitor(
    config: Arc<RwLock<PersistentState>>,
    caps: Arc<Capabilities>,
    safemode: Arc<RwLock<SafeModeManager>>,
    monitor_state: Arc<RwLock<PowerMonitorState>>,
) {
    if !caps.ac_adapter_available {
        info!("AC adapter not detected, power monitor disabled");
        return;
    }

    tokio::spawn(async move {
        info!("Power source monitor started (poll interval: {}s)", POLL_INTERVAL.as_secs());

        // Read initial state
        let initial = read_power_source();
        {
            let mut state = monitor_state.write().await;
            state.current_source = initial;
        }
        info!("Initial power source: {}", initial.as_str());

        // Apply preset on startup if auto-switch is enabled
        if initial != PowerSource::Unknown {
            let cfg = config.read().await;
            if cfg.auto_switch_enabled.unwrap_or(false) {
                let preset = match initial {
                    PowerSource::Ac => cfg.ac_profile.as_ref(),
                    PowerSource::Battery => cfg.battery_profile.as_ref(),
                    PowerSource::Unknown => None,
                };

                if let Some(preset) = preset {
                    info!("Auto-switch: applying initial {} preset on startup", initial.as_str());
                    if let Err(e) = helpers::apply_preset(
                        &caps.policies,
                        preset.platform_profile.as_deref(),
                        preset.governor.as_deref(),
                        preset.epp.as_deref(),
                        preset.cpu_boost,
                    )
                    .await
                    {
                        warn!("Failed to apply initial {} preset: {}", initial.as_str(), e);
                        safemode
                            .write()
                            .await
                            .record_failure("auto_switch", &e.to_string());
                    } else {
                        info!("Initial {} preset applied successfully", initial.as_str());
                        safemode.write().await.record_success("auto_switch");
                    }
                }
            }
        }

        let mut last_source = initial;

        let mut interval = time::interval(POLL_INTERVAL);
        loop {
            interval.tick().await;

            let current = read_power_source();

            if current != last_source && current != PowerSource::Unknown {
                info!(
                    "Power source changed: {} → {}",
                    last_source.as_str(),
                    current.as_str()
                );

                // Update shared state
                {
                    let mut state = monitor_state.write().await;
                    state.current_source = current;
                }

                // Apply appropriate preset if auto-switch is enabled
                let cfg = config.read().await;
                if cfg.auto_switch_enabled.unwrap_or(false) {
                    let preset = match current {
                        PowerSource::Ac => cfg.ac_profile.as_ref(),
                        PowerSource::Battery => cfg.battery_profile.as_ref(),
                        PowerSource::Unknown => None,
                    };

                    if let Some(preset) = preset {
                        info!("Auto-switching to {} preset", current.as_str());
                        if let Err(e) = helpers::apply_preset(
                            &caps.policies,
                            preset.platform_profile.as_deref(),
                            preset.governor.as_deref(),
                            preset.epp.as_deref(),
                            preset.cpu_boost,
                        )
                        .await
                        {
                            warn!("Failed to apply {} preset: {}", current.as_str(), e);
                            safemode
                                .write()
                                .await
                                .record_failure("auto_switch", &e.to_string());
                        } else {
                            info!("{} preset applied successfully", current.as_str());
                            safemode.write().await.record_success("auto_switch");
                        }
                    }
                }

                last_source = current;
            } else if current != PowerSource::Unknown && last_source == PowerSource::Unknown {
                // First successful read after unknown
                let mut state = monitor_state.write().await;
                state.current_source = current;
                last_source = current;
            }
        }
    });
}

/// Read current power source from sysfs
fn read_power_source() -> PowerSource {
    match sysfs::power_source::is_ac_online() {
        Ok(true) => PowerSource::Ac,
        Ok(false) => PowerSource::Battery,
        Err(_) => PowerSource::Unknown,
    }
}
