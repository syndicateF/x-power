//! Helper: Set CPU Boost
//! 
//! Usage: x-power-helper-boost <0|1>
//! 
//! Writes to /sys/devices/system/cpu/cpufreq/boost

use std::env;
use std::fs;
use std::process::ExitCode;

const BOOST_PATH: &str = "/sys/devices/system/cpu/cpufreq/boost";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    
    if args.len() != 2 {
        eprintln!("[x-power] Usage: {} <0|1>", args[0]);
        return ExitCode::from(1);
    }

    let value = &args[1];
    eprintln!("[x-power] Setting CPU boost = {}", value);

    // Validate value
    if value != "0" && value != "1" {
        eprintln!("[x-power] ERROR: Invalid value '{}'. Must be 0 or 1", value);
        return ExitCode::from(2);
    }

    // Check path exists
    if !std::path::Path::new(BOOST_PATH).exists() {
        eprintln!("[x-power] ERROR: CPU boost not available on this system");
        return ExitCode::from(3);
    }

    // Write boost
    if let Err(e) = fs::write(BOOST_PATH, value) {
        eprintln!("[x-power] ERROR: Failed to write boost: {}", e);
        return ExitCode::from(4);
    }

    eprintln!("[x-power] SUCCESS: CPU boost = {}", value);
    ExitCode::SUCCESS
}
