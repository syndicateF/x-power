//! x-power-daemon - Power management daemon for x-shell
//! 
//! Provides D-Bus interface for power control with:
//! - Safe mode protection
//! - Sequential writes with delays
//! - Proper error handling

mod sysfs;
mod helpers;
mod dbus;

use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;
use zbus::connection::Builder;

use dbus::{PowerInterface, PowerState};

const SERVICE_NAME: &str = "org.xshell.Power";
const OBJECT_PATH: &str = "/org/xshell/Power";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .compact()
        .init();

    info!("x-power-daemon starting...");

    // Log system capabilities
    info!("CPU driver: {}", sysfs::cpu_driver().unwrap_or_else(|_| "unknown".into()));
    info!("CPU count: {}", sysfs::cpu_count());
    info!("Platform profile: {}", if sysfs::platform_profile::is_available() { "available" } else { "not available" });
    info!("EPP: {}", if sysfs::epp::is_available() { "available" } else { "not available" });
    info!("CPU boost: {}", if sysfs::boost::is_available() { "available" } else { "not available" });
    info!("AMD GPU: {}", if sysfs::amd_gpu::is_available() { "available" } else { "not available" });

    // Create shared state
    let state = Arc::new(RwLock::new(PowerState::default()));

    // Create D-Bus interface
    let interface = PowerInterface::new(state.clone());

    // Build connection
    let conn = Builder::session()?
        .name(SERVICE_NAME)?
        .serve_at(OBJECT_PATH, interface)?
        .build()
        .await?;

    info!("D-Bus service registered: {}", SERVICE_NAME);
    info!("Object path: {}", OBJECT_PATH);
    info!("x-power-daemon ready");

    // Keep running
    std::future::pending::<()>().await;

    Ok(())
}
