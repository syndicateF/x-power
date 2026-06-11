//! System capabilities - discovered ONCE, cached forever
//!
//! Sysfs is NOT a cheap API. We probe once at startup and cache
//! the results for the lifetime of the daemon.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use tracing::info;

use crate::discovery::{
    self, BoostInfo, PlatformProfileInfo, PolicyInfo, PstateMode,
};
use crate::sysfs::{amd_gpu, lenovo, power_source, temperature};

/// Complete system capabilities snapshot
///
/// This struct is immutable after creation - capabilities don't
/// change during daemon runtime (short of kernel hot-reload)
#[derive(Debug, Clone)]
pub struct Capabilities {
    // System info
    pub kernel_version: String,

    // AMD P-State
    pub pstate_mode: PstateMode,

    // CPU policies (dynamically discovered)
    pub policies: Vec<PolicyInfo>,

    // Aggregated from policies
    pub cpu_count: usize,
    pub policy_count: usize,
    pub primary_driver: String,
    pub epp_available: bool,
    pub available_governors: Vec<String>,
    pub available_epp: Vec<String>,

    // Platform profile
    pub platform_profile: Option<PlatformProfileInfo>,

    // Boost
    pub boost: Option<BoostInfo>,

    // AMD GPU
    pub amd_gpu_available: bool,
    pub amd_gpu_profiles: Vec<(u32, String)>,

    // Lenovo ideapad_acpi features
    pub fan_mode_available: bool,
    pub camera_power_available: bool,
    pub usb_charging_available: bool,
    pub fn_lock_available: bool,

    // Power source
    pub ac_adapter_available: bool,

    // Temperature sensors
    pub cpu_temp_available: bool,
    pub gpu_temp_available: bool,
}

impl Capabilities {
    /// Probe all capabilities from sysfs (call ONCE at startup)
    pub fn discover() -> Self {
        info!("Discovering system capabilities...");

        let kernel_version = discovery::kernel_version();
        let pstate_mode = discovery::discover_pstate_mode();
        let policies = discovery::enumerate_policies();

        // Aggregate from all policies
        let cpu_count: usize = policies
            .iter()
            .flat_map(|p| &p.affected_cpus)
            .collect::<HashSet<_>>()
            .len()
            .max(policies.len());

        let policy_count = policies.len();

        let primary_driver = policies
            .first()
            .map(|p| p.driver.clone())
            .unwrap_or_else(|| "unknown".into());

        // EPP available if ANY policy has it
        let epp_available = policies.iter().any(|p| p.epp_available);

        // Union of all available governors (deduplicated)
        // Union of all available governors (deduplicated, order preserved)
        let mut available_governors: Vec<String> = policies
            .iter()
            .flat_map(|p| p.available_governors.clone())
            .collect();
        available_governors.sort(); // Sort alphabetically for consistency
        available_governors.dedup();

        // Union of all available EPP values (deduplicated)
        // PREFER ORDER from first policy (usually performance -> power)
        // HashSet destroys order, so we avoid it.
        let available_epp = if let Some(first_epp_policy) = policies.iter().find(|p| !p.available_epp.is_empty()) {
            // Use the order from the first valid policy (sysfs is usually ordered)
            first_epp_policy.available_epp.clone()
        } else {
            // Fallback: collect all and dedup
            let mut all_epps: Vec<String> = policies
                .iter()
                .flat_map(|p| p.available_epp.clone())
                .collect();
             all_epps.sort();
             all_epps.dedup();
             all_epps
        };

        let platform_profile = discovery::discover_platform_profile();
        let boost = discovery::discover_boost();

        // AMD GPU discovery
        let (amd_gpu_available, amd_gpu_profiles) = discover_amd_gpu();

        // Lenovo features
        let fan_mode_available = lenovo::fan_mode_available();
        let camera_power_available = lenovo::camera_power_available();
        let usb_charging_available = lenovo::usb_charging_available();
        let fn_lock_available = lenovo::fn_lock_available();

        // Power source
        let ac_adapter_available = power_source::ac_available();

        // Temperature sensors
        let cpu_temp_available = temperature::cpu_temp_available();
        let gpu_temp_available = temperature::gpu_temp_available();

        let caps = Self {
            kernel_version,
            pstate_mode,
            policies,
            cpu_count,
            policy_count,
            primary_driver,
            epp_available,
            available_governors,
            available_epp,
            platform_profile,
            boost,
            amd_gpu_available,
            amd_gpu_profiles,
            fan_mode_available,
            camera_power_available,
            usb_charging_available,
            fn_lock_available,
            ac_adapter_available,
            cpu_temp_available,
            gpu_temp_available,
        };

        caps.log();
        caps
    }

    /// Log capabilities in a nice format
    fn log(&self) {
        info!("╔══════════════════════════════════════════════════════════╗");
        info!("║            x-power System Capabilities                   ║");
        info!("╠══════════════════════════════════════════════════════════╣");
        info!("║ Kernel: {:<49} ║", self.kernel_version);
        info!("║ Driver: {:<49} ║", self.primary_driver);
        info!(
            "║ P-State Mode: {:<43} ║",
            self.pstate_mode.display_name()
        );
        info!(
            "║ Policies: {} | CPUs: {:<37} ║",
            self.policy_count, self.cpu_count
        );
        info!("╠══════════════════════════════════════════════════════════╣");
        info!("║ Features:                                                ║");
        info!(
            "║   Platform Profile: {:<37} ║",
            if self.platform_profile.is_some() {
                "✓"
            } else {
                "✗"
            }
        );
        info!(
            "║   Energy Perf Pref (EPP): {:<31} ║",
            if self.epp_available { "✓" } else { "✗" }
        );
        info!(
            "║   CPU Boost: {:<44} ║",
            if self.boost.is_some() { "✓" } else { "✗" }
        );
        info!(
            "║   AMD GPU: {:<46} ║",
            if self.amd_gpu_available { "✓" } else { "✗" }
        );
        info!(
            "║   Fan Mode: {:<44} ║",
            if self.fan_mode_available { "✓" } else { "✗" }
        );
        info!(
            "║   Camera Power: {:<40} ║",
            if self.camera_power_available { "✓" } else { "✗" }
        );
        info!(
            "║   USB Charging: {:<40} ║",
            if self.usb_charging_available { "✓" } else { "✗" }
        );
        info!(
            "║   AC Adapter: {:<43} ║",
            if self.ac_adapter_available { "✓" } else { "✗" }
        );
        info!(
            "║   CPU Temp: {:<45} ║",
            if self.cpu_temp_available { "✓" } else { "✗" }
        );
        info!("╚══════════════════════════════════════════════════════════╝");
    }

    /// Get first policy (for reading current values)
    #[allow(dead_code)]
    pub fn first_policy(&self) -> Option<&PolicyInfo> {
        self.policies.first()
    }

    /// Check if a governor is valid
    pub fn is_valid_governor(&self, gov: &str) -> bool {
        self.available_governors.contains(&gov.to_string())
    }

    /// Check if an EPP value is valid
    pub fn is_valid_epp(&self, epp: &str) -> bool {
        self.epp_available && self.available_epp.contains(&epp.to_string())
    }

    /// Compute a hash of relevant capabilities for change detection
    ///
    /// Used by persistence to detect kernel/driver changes between reboots
    pub fn compute_hash(&self) -> String {
        use std::collections::hash_map::DefaultHasher;

        let mut hasher = DefaultHasher::new();

        // Hash key capability aspects
        self.kernel_version.hash(&mut hasher);
        self.primary_driver.hash(&mut hasher);
        self.pstate_mode.as_str().hash(&mut hasher);
        self.epp_available.hash(&mut hasher);
        self.policy_count.hash(&mut hasher);
        self.available_governors.len().hash(&mut hasher);
        self.available_epp.len().hash(&mut hasher);
        self.fan_mode_available.hash(&mut hasher);
        self.ac_adapter_available.hash(&mut hasher);

        format!("{:x}", hasher.finish())
    }
}

fn discover_amd_gpu() -> (bool, Vec<(u32, String)>) {
    if !amd_gpu::is_available() {
        return (false, Vec::new());
    }

    let profiles = amd_gpu::available().unwrap_or_default();
    (true, profiles)
}