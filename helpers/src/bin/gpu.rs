//! Helper: Set AMD GPU Power Profile
//! 
//! Usage: x-power-helper-gpu <profile_id>
//! 
//! Writes to /sys/class/drm/cardX/device/pp_power_profile_mode

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn find_gpu_path() -> Option<String> {
    let drm_base = Path::new("/sys/class/drm");
    
    if let Ok(entries) = fs::read_dir(drm_base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            
            // Look for cardX (not cardX-HDMI, etc.)
            if name_str.starts_with("card") && !name_str.contains('-') {
                let profile_path = entry.path().join("device/pp_power_profile_mode");
                if profile_path.exists() {
                    return Some(profile_path.to_string_lossy().to_string());
                }
            }
        }
    }
    
    None
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    
    if args.len() != 2 {
        eprintln!("[x-power] Usage: {} <profile_id>", args[0]);
        return ExitCode::from(1);
    }

    let profile_id: u32 = match args[1].parse() {
        Ok(n) => n,
        Err(_) => {
            eprintln!("[x-power] ERROR: Invalid profile ID: {}", args[1]);
            return ExitCode::from(2);
        }
    };

    eprintln!("[x-power] Setting AMD GPU profile = {}", profile_id);

    // Validate range (0-6 for AMD GPUs)
    if profile_id > 6 {
        eprintln!("[x-power] ERROR: Invalid profile ID '{}'. Must be 0-6", profile_id);
        return ExitCode::from(3);
    }

    // Find GPU path
    let gpu_path = match find_gpu_path() {
        Some(p) => p,
        None => {
            eprintln!("[x-power] ERROR: AMD GPU not found");
            return ExitCode::from(4);
        }
    };

    // Write profile
    if let Err(e) = fs::write(&gpu_path, profile_id.to_string()) {
        eprintln!("[x-power] ERROR: Failed to write GPU profile: {}", e);
        return ExitCode::from(5);
    }

    eprintln!("[x-power] SUCCESS: AMD GPU profile = {}", profile_id);
    ExitCode::SUCCESS
}
