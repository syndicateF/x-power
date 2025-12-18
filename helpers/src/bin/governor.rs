//! Helper: Set CPU Governor
//! 
//! Usage: x-power-helper-governor <cpu_num> <governor>
//! 
//! Writes to /sys/devices/system/cpu/cpuN/cpufreq/scaling_governor

use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    
    if args.len() != 3 {
        eprintln!("Usage: {} <cpu_num> <governor>", args[0]);
        return ExitCode::from(1);
    }

    let cpu_num: u32 = match args[1].parse() {
        Ok(n) => n,
        Err(_) => {
            eprintln!("Invalid CPU number: {}", args[1]);
            return ExitCode::from(2);
        }
    };

    let governor = &args[2];

    // Paths for this CPU
    let gov_path = format!(
        "/sys/devices/system/cpu/cpu{}/cpufreq/scaling_governor",
        cpu_num
    );
    let available_path = format!(
        "/sys/devices/system/cpu/cpu{}/cpufreq/scaling_available_governors",
        cpu_num
    );

    // Validate governor
    let available = match fs::read_to_string(&available_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read available governors: {}", e);
            return ExitCode::from(3);
        }
    };

    let valid_governors: Vec<&str> = available.trim().split_whitespace().collect();
    
    if !valid_governors.contains(&governor.as_str()) {
        eprintln!("Invalid governor: {}. Available: {:?}", governor, valid_governors);
        return ExitCode::from(4);
    }

    // Write governor
    if let Err(e) = fs::write(&gov_path, governor) {
        eprintln!("Failed to write governor to cpu{}: {}", cpu_num, e);
        return ExitCode::from(5);
    }

    ExitCode::SUCCESS
}
