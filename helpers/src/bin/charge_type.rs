//! Helper: Set Battery Charge Type
//!
//! Usage: x-power-helper-charge_type <type>
//!
//! Dynamically discovers battery device and writes to the appropriate interface:
//! - charge_types (mainline kernel)
//! - conservation_mode (LTS/older kernels with ideapad_acpi)
//!
//! Valid types: "Standard", "Long_Life" (normalized across backends)

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const POWER_SUPPLY_BASE: &str = "/sys/class/power_supply";
const IDEAPAD_DRIVER_BASE: &str = "/sys/bus/platform/drivers/ideapad_acpi";

/// Backend types
enum ChargeBackend {
    ChargeTypes(String),  // Path to charge_types file
    ConservationMode(String),  // Path to conservation_mode file
}

/// Dynamically discover the first battery device
fn discover_battery() -> Option<String> {
    let base = Path::new(POWER_SUPPLY_BASE);
    if !base.exists() {
        return None;
    }

    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            let type_path = path.join("type");

            if let Ok(content) = fs::read_to_string(&type_path) {
                if content.trim().eq_ignore_ascii_case("battery") {
                    return entry.file_name().to_str().map(String::from);
                }
            }
        }
    }
    None
}

/// Find conservation_mode path (Lenovo ideapad_acpi)
fn find_conservation_mode_path() -> Option<String> {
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
                    return Some(path.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

/// Detect which backend to use (same priority as daemon)
fn detect_backend() -> Option<ChargeBackend> {
    // Priority 1: charge_types (mainline kernel)
    if let Some(battery_name) = discover_battery() {
        let path = format!("{}/{}/charge_types", POWER_SUPPLY_BASE, battery_name);
        if Path::new(&path).exists() {
            // Verify it has valid content
            if let Ok(content) = fs::read_to_string(&path) {
                if !content.trim().is_empty() {
                    return Some(ChargeBackend::ChargeTypes(path));
                }
            }
        }
    }

    // Priority 2: conservation_mode (LTS/older kernels)
    if let Some(path) = find_conservation_mode_path() {
        return Some(ChargeBackend::ConservationMode(path));
    }

    None
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("[x-power] Usage: {} <charge_type>", args[0]);
        eprintln!("[x-power] Valid types: Standard, Long_Life");
        return ExitCode::from(1);
    }

    let charge_type = &args[1];
    eprintln!("[x-power] Setting charge type = {}", charge_type);

    // Input sanitization
    if charge_type.contains(char::is_whitespace) {
        eprintln!("[x-power] ERROR: Invalid charge type '{}'. Must not contain whitespace", charge_type);
        return ExitCode::from(2);
    }

    // Detect backend
    let backend = match detect_backend() {
        Some(b) => b,
        None => {
            eprintln!("[x-power] ERROR: No charge control interface found");
            eprintln!("[x-power] Checked: charge_types, conservation_mode");
            return ExitCode::from(3);
        }
    };

    match backend {
        ChargeBackend::ChargeTypes(path) => {
            eprintln!("[x-power] Using backend: charge_types");
            eprintln!("[x-power] Path: {}", path);

            // Write charge type directly
            if let Err(e) = fs::write(&path, charge_type) {
                eprintln!("[x-power] ERROR: Failed to write charge type: {}", e);
                return ExitCode::from(5);
            }

            // Verify write
            if let Ok(content) = fs::read_to_string(&path) {
                if content.contains(&format!("[{}]", charge_type)) {
                    eprintln!("[x-power] SUCCESS: Verified charge type = {}", charge_type);
                } else {
                    eprintln!("[x-power] WARNING: Write succeeded but verification unclear");
                    eprintln!("[x-power] Current content: {}", content.trim());
                }
            }
        }
        ChargeBackend::ConservationMode(path) => {
            eprintln!("[x-power] Using backend: conservation_mode");
            eprintln!("[x-power] Path: {}", path);

            // Map normalized type to conservation_mode value
            let value = match charge_type.to_lowercase().as_str() {
                "standard" => "0",
                "long_life" => "1",
                _ => {
                    eprintln!("[x-power] ERROR: Unknown charge type '{}' for conservation_mode", charge_type);
                    eprintln!("[x-power] Valid types: Standard, Long_Life");
                    return ExitCode::from(4);
                }
            };

            // Write conservation_mode value
            if let Err(e) = fs::write(&path, value) {
                eprintln!("[x-power] ERROR: Failed to write conservation_mode: {}", e);
                return ExitCode::from(5);
            }

            // Verify write
            if let Ok(content) = fs::read_to_string(&path) {
                let read_value = content.trim();
                if read_value == value {
                    eprintln!("[x-power] SUCCESS: Verified conservation_mode = {} ({})", value, charge_type);
                } else {
                    eprintln!("[x-power] WARNING: Write succeeded but value mismatch");
                    eprintln!("[x-power] Expected: {}, Got: {}", value, read_value);
                }
            }
        }
    }

    ExitCode::SUCCESS
}
