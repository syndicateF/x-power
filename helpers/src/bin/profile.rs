//! Helper: Set platform profile
//! 
//! Usage: x-power-helper-profile <profile>
//! 
//! Validates input and writes to /sys/firmware/acpi/platform_profile

use std::env;
use std::fs;
use std::process::ExitCode;

const PROFILE_PATH: &str = "/sys/firmware/acpi/platform_profile";
const CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    
    if args.len() != 2 {
        eprintln!("[x-power] Usage: {} <profile>", args[0]);
        return ExitCode::from(1);
    }

    let profile = &args[1];
    eprintln!("[x-power] Setting platform_profile = {}", profile);

    // Validate profile
    let available = match fs::read_to_string(CHOICES_PATH) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[x-power] ERROR: Failed to read available profiles: {}", e);
            return ExitCode::from(2);
        }
    };

    let valid_profiles: Vec<&str> = available.trim().split_whitespace().collect();
    
    if !valid_profiles.contains(&profile.as_str()) {
        eprintln!("[x-power] ERROR: Invalid profile '{}'. Available: {:?}", profile, valid_profiles);
        return ExitCode::from(3);
    }

    // Write profile
    if let Err(e) = fs::write(PROFILE_PATH, profile) {
        eprintln!("[x-power] ERROR: Failed to write profile: {}", e);
        return ExitCode::from(4);
    }

    eprintln!("[x-power] SUCCESS: platform_profile = {}", profile);
    ExitCode::SUCCESS
}
