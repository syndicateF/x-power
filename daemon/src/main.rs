//! x-power-daemon v3 - Power management daemon for x-shell
//!
//! System D-Bus service for power control with:
//! - Dynamic capability discovery
//! - Capability-aware persistence
//! - Smart per-feature safe mode
//! - AC/Battery auto-switch power profiles
//! - Lenovo ideapad_acpi feature control
//! - Sleep/resume state management
//! - Temperature monitoring

mod capabilities;
mod dbus;
mod discovery;
mod helpers;
mod persistence;
mod power_monitor;
mod safemode;
mod sysfs;

use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn, Level};
use tracing_subscriber::FmtSubscriber;
use zbus::connection::Builder;

use capabilities::Capabilities;
use dbus::{PowerInterface, PowerState};
use persistence::PersistentState;
use power_monitor::PowerMonitorState;
use safemode::SafeModeManager;

const SERVICE_NAME: &str = "org.xshell.Power";
const OBJECT_PATH: &str = "/org/xshell/Power";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    let _subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .compact()
        .init();

    info!("x-power-daemon v3 starting (system bus)...");

    // Discover capabilities ONCE at startup (sysfs is not cheap)
    let caps = Arc::new(Capabilities::discover());

    // Load persistent state (validated against capabilities)
    let persistent_config = Arc::new(RwLock::new(PersistentState::load(&caps)));

    // Create shared runtime state
    let state = Arc::new(RwLock::new(PowerState::default()));

    // Create safe mode manager
    let safemode = Arc::new(RwLock::new(SafeModeManager::new()));

    // Create power monitor state (shared with D-Bus)
    let monitor_state = Arc::new(RwLock::new(PowerMonitorState::default()));

    // Start power source monitor (AC/battery polling)
    power_monitor::start_monitor(
        persistent_config.clone(),
        caps.clone(),
        safemode.clone(),
        monitor_state.clone(),
    );

    // Create D-Bus interface with all dependencies
    let interface = PowerInterface::new(
        state.clone(),
        persistent_config.clone(),
        caps.clone(),
        safemode.clone(),
        monitor_state.clone(),
    );

    // Build connection on SYSTEM BUS
    let conn = Builder::system()?
        .name(SERVICE_NAME)?
        .serve_at(OBJECT_PATH, interface)?
        .build()
        .await?;

    info!("D-Bus service registered on SYSTEM BUS: {}", SERVICE_NAME);
    info!("Object path: {}", OBJECT_PATH);

    // Listen for sleep/resume signals from systemd-logind
    spawn_sleep_monitor(conn.clone(), persistent_config.clone(), caps.clone(), safemode.clone());

    info!("x-power-daemon v3 ready (Polkit authorization enabled)");

    // Keep running
    std::future::pending::<()>().await;

    Ok(())
}

/// Listen for systemd-logind PrepareForSleep signal
fn spawn_sleep_monitor(
    conn: zbus::Connection,
    config: Arc<RwLock<PersistentState>>,
    caps: Arc<Capabilities>,
    safemode: Arc<RwLock<SafeModeManager>>,
) {
    tokio::spawn(async move {
        // Subscribe to PrepareForSleep signal using match rule
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.login1.Manager").unwrap()
            .member("PrepareForSleep").unwrap()
            .build();

        let proxy = match zbus::fdo::DBusProxy::new(&conn).await {
            Ok(p) => p,
            Err(e) => {
                warn!("Failed to create D-Bus proxy for sleep monitor: {}", e);
                return;
            }
        };

        if let Err(e) = proxy.add_match_rule(rule).await {
            warn!("Failed to add match rule for PrepareForSleep: {}", e);
            return;
        }

        info!("Sleep/resume monitor listening for PrepareForSleep signals");

        use futures_util::StreamExt;
        let mut stream = zbus::MessageStream::from(&conn);

        while let Some(Ok(msg)) = stream.next().await {
            let header = msg.header();

            // Filter for PrepareForSleep signal
            let is_sleep_signal = header.member().is_some_and(|m| m.as_str() == "PrepareForSleep")
                && header.interface().is_some_and(|i: &zbus::names::InterfaceName<'_>| i.as_str() == "org.freedesktop.login1.Manager");

            if !is_sleep_signal {
                continue;
            }

            let going_to_sleep: bool = match msg.body().deserialize() {
                Ok(b) => b,
                Err(e) => {
                    warn!("Failed to parse PrepareForSleep: {}", e);
                    continue;
                }
            };

            if going_to_sleep {
                info!("System going to sleep, saving state...");
                let cfg = config.read().await;
                cfg.save();
                info!("State saved before sleep");
            } else {
                info!("System resumed from sleep, restoring state...");
                let cfg = config.read().await;

                // Restore platform profile
                if let Some(ref profile) = cfg.platform_profile {
                    if let Err(e) = helpers::set_platform_profile(profile).await {
                        warn!("Resume: failed to restore profile: {}", e);
                        safemode.write().await.record_failure("profile", &e.to_string());
                    }
                }

                // Restore governor
                if let Some(ref gov) = cfg.governor {
                    if let Err(e) = helpers::set_governor(&caps.policies, gov).await {
                        warn!("Resume: failed to restore governor: {}", e);
                        safemode.write().await.record_failure("governor", &e.to_string());
                    }
                }

                // Restore EPP
                if let Some(ref epp) = cfg.epp {
                    if caps.epp_available {
                        if let Err(e) = helpers::set_epp(&caps.policies, epp).await {
                            warn!("Resume: failed to restore EPP: {}", e);
                        }
                    }
                }

                // Restore boost
                if let Some(boost) = cfg.cpu_boost {
                    if let Err(e) = helpers::set_boost(boost).await {
                        warn!("Resume: failed to restore boost: {}", e);
                    }
                }

                // Restore GPU profile
                if caps.amd_gpu_available {
                    if let Some(gpu) = cfg.amd_gpu_profile {
                        if let Err(e) = helpers::set_gpu_profile(gpu).await {
                            warn!("Resume: failed to restore GPU profile: {}", e);
                        }
                    }
                }

                info!("State restoration after resume complete");
            }
        }
    });
}
