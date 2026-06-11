//! Helper: Set Lenovo Fan Mode
//!
//! Usage: x-power-helper-fan_mode <mode>
//! Dynamically discovers ideapad_acpi VPC device and writes fan_mode.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const IDEAPAD_DRIVER_BASE: &str = "/sys/bus/platform/drivers/ideapad_acpi";

fn discover_vpc_fan_mode() -> Option<String> {
    let base = Path::new(IDEAPAD_DRIVER_BASE);
    if !base.exists() {
        return None;
    }

    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("VPC") {
                let path = entry.path().join("fan_mode");
                if path.exists() {
                    return Some(path.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("[x-power] Usage: {} <fan_mode>", args[0]);
        return ExitCode::from(1);
    }

    let mode: u32 = match args[1].parse() {
        Ok(v) => v,
        Err(_) => {
            eprintln!("[x-power] ERROR: Invalid fan mode '{}'. Must be a number", args[1]);
            return ExitCode::from(2);
        }
    };

    let path = match discover_vpc_fan_mode() {
        Some(p) => p,
        None => {
            eprintln!("[x-power] ERROR: fan_mode not found in ideapad_acpi");
            return ExitCode::from(3);
        }
    };

    eprintln!("[x-power] Setting fan_mode = {} (path: {})", mode, path);

    if let Err(e) = fs::write(&path, mode.to_string()) {
        eprintln!("[x-power] ERROR: Failed to write fan_mode: {}", e);
        return ExitCode::from(5);
    }

    // Verify
    if let Ok(content) = fs::read_to_string(&path) {
        if content.trim() == mode.to_string() {
            eprintln!("[x-power] SUCCESS: fan_mode = {}", mode);
        } else {
            eprintln!("[x-power] WARNING: Written but readback = {}", content.trim());
        }
    }

    ExitCode::SUCCESS
}
