//! Helper: Set CPU Governor
//!
//! Usage: x-power-helper-governor <policy_num> <governor>
//!
//! Writes to /sys/devices/system/cpu/cpufreq/policyN/scaling_governor

use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() != 3 {
        eprintln!("[x-power] Usage: {} <policy_num> <governor>", args[0]);
        return ExitCode::from(1);
    }

    let policy_num: u32 = match args[1].parse() {
        Ok(n) => n,
        Err(_) => {
            eprintln!("[x-power] ERROR: Invalid policy number: {}", args[1]);
            return ExitCode::from(2);
        }
    };

    let governor = &args[2];
    eprintln!(
        "[x-power] Setting policy{} governor = {}",
        policy_num, governor
    );

    // Paths for this POLICY (cpufreq is policy-based, not cpu-based)
    let gov_path = format!(
        "/sys/devices/system/cpu/cpufreq/policy{}/scaling_governor",
        policy_num
    );
    let available_path = format!(
        "/sys/devices/system/cpu/cpufreq/policy{}/scaling_available_governors",
        policy_num
    );

    // Validate governor
    let available = match fs::read_to_string(&available_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "[x-power] ERROR: Failed to read available governors: {}",
                e
            );
            return ExitCode::from(3);
        }
    };

    let valid_governors: Vec<&str> = available.trim().split_whitespace().collect();

    if !valid_governors.contains(&governor.as_str()) {
        eprintln!(
            "[x-power] ERROR: Invalid governor '{}'. Available: {:?}",
            governor, valid_governors
        );
        return ExitCode::from(4);
    }

    // Write governor
    if let Err(e) = fs::write(&gov_path, governor) {
        eprintln!(
            "[x-power] ERROR: Failed to write governor to policy{}: {}",
            policy_num, e
        );
        return ExitCode::from(5);
    }

    eprintln!(
        "[x-power] SUCCESS: policy{} governor = {}",
        policy_num, governor
    );
    ExitCode::SUCCESS
}
