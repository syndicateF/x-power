//! Helper: Set Lenovo USB Charging (Always-On)
//!
//! Usage: x-power-helper-usb_charging <0|1>
//! Dynamically discovers ideapad_acpi VPC device and writes usb_charging.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const IDEAPAD_DRIVER_BASE: &str = "/sys/bus/platform/drivers/ideapad_acpi";

fn discover_vpc_attr(attr: &str) -> Option<String> {
    let base = Path::new(IDEAPAD_DRIVER_BASE);
    if !base.exists() {
        return None;
    }

    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("VPC") {
                let path = entry.path().join(attr);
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
        eprintln!("[x-power] Usage: {} <0|1>", args[0]);
        return ExitCode::from(1);
    }

    let value = match args[1].as_str() {
        "0" | "1" => &args[1],
        "true" => "1",
        "false" => "0",
        _ => {
            eprintln!("[x-power] ERROR: Invalid value '{}'. Use 0 or 1", args[1]);
            return ExitCode::from(2);
        }
    };

    let path = match discover_vpc_attr("usb_charging") {
        Some(p) => p,
        None => {
            eprintln!("[x-power] ERROR: usb_charging not found in ideapad_acpi");
            return ExitCode::from(3);
        }
    };

    eprintln!("[x-power] Setting usb_charging = {} (path: {})", value, path);

    if let Err(e) = fs::write(&path, value) {
        eprintln!("[x-power] ERROR: Failed to write usb_charging: {}", e);
        return ExitCode::from(5);
    }

    if let Ok(content) = fs::read_to_string(&path) {
        if content.trim() == value {
            eprintln!("[x-power] SUCCESS: usb_charging = {}", value);
        } else {
            eprintln!("[x-power] WARNING: Written but readback = {}", content.trim());
        }
    }

    ExitCode::SUCCESS
}
