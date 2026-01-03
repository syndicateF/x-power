//! x-power-daemon - Power management daemon for x-shell
//!
//! System D-Bus service for power control with:
//! - Dynamic capability discovery
//! - Capability-aware persistence
//! - Smart per-feature safe mode
//! - Policy-based CPU frequency control
//! - Polkit authorization

mod capabilities;
mod dbus;
mod discovery;
mod helpers;
mod persistence;
mod safemode;
mod sysfs;

use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;
use zbus::connection::Builder;

use capabilities::Capabilities;
use dbus::{PowerInterface, PowerState};
use persistence::PersistentState;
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

    info!("x-power-daemon v2 starting (system bus)...");

    // Discover capabilities ONCE at startup (sysfs is not cheap)
    let caps = Arc::new(Capabilities::discover());

    // Load persistent state (validated against capabilities)
    let persistent_config = Arc::new(RwLock::new(PersistentState::load(&caps)));

    // Create shared runtime state
    let state = Arc::new(RwLock::new(PowerState::default()));

    // Create safe mode manager
    let safemode = Arc::new(RwLock::new(SafeModeManager::new()));

    // Create D-Bus interface with all dependencies
    let interface = PowerInterface::new(
        state.clone(),
        persistent_config.clone(),
        caps.clone(),
        safemode.clone(),
    );

    // Build connection on SYSTEM BUS
    let _conn = Builder::system()?
        .name(SERVICE_NAME)?
        .serve_at(OBJECT_PATH, interface)?
        .build()
        .await?;

    info!("D-Bus service registered on SYSTEM BUS: {}", SERVICE_NAME);
    info!("Object path: {}", OBJECT_PATH);
    info!("x-power-daemon ready (Polkit authorization enabled)");

    // Keep running
    std::future::pending::<()>().await;

    Ok(())
}
