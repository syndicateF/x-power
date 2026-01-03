//! Helper: Set Energy Performance Preference (EPP)
//!
//! Usage: x-power-helper-epp <policy_num> <epp_value>
//!
//! Writes to /sys/devices/system/cpu/cpufreq/policyN/energy_performance_preference

use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() != 3 {
        eprintln!("[x-power] Usage: {} <policy_num> <epp_value>", args[0]);
        return ExitCode::from(1);
    }

    let policy_num: u32 = match args[1].parse() {
        Ok(n) => n,
        Err(_) => {
            eprintln!("[x-power] ERROR: Invalid policy number: {}", args[1]);
            return ExitCode::from(2);
        }
    };

    let epp_value = &args[2];
    eprintln!(
        "[x-power] Setting policy{} EPP = {}",
        policy_num, epp_value
    );

    // Path for this POLICY (cpufreq is policy-based)
    let epp_path = format!(
        "/sys/devices/system/cpu/cpufreq/policy{}/energy_performance_preference",
        policy_num
    );
    let available_path = format!(
        "/sys/devices/system/cpu/cpufreq/policy{}/energy_performance_available_preferences",
        policy_num
    );

    // Validate EPP value
    let available = match fs::read_to_string(&available_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "[x-power] ERROR: Failed to read available EPP values: {}",
                e
            );
            return ExitCode::from(3);
        }
    };

    let valid_values: Vec<&str> = available.trim().split_whitespace().collect();

    if !valid_values.contains(&epp_value.as_str()) {
        eprintln!(
            "[x-power] ERROR: Invalid EPP '{}'. Available: {:?}",
            epp_value, valid_values
        );
        return ExitCode::from(4);
    }

    // Write EPP
    if let Err(e) = fs::write(&epp_path, epp_value) {
        eprintln!(
            "[x-power] ERROR: Failed to write EPP to policy{}: {}",
            policy_num, e
        );
        return ExitCode::from(5);
    }

    eprintln!(
        "[x-power] SUCCESS: policy{} EPP = {}",
        policy_num, epp_value
    );
    ExitCode::SUCCESS
}
