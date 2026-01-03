# x-power

**AAA+ OS-Grade Power Management Daemon for x-shell**

Dynamic capability discovery, zero hardcoding, self-healing safe mode.

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                    x-power Architecture                          │
├─────────────────────────────────────────────────────────────────┤
│  QML UI → D-Bus (System Bus) → x-power-daemon (root) → sysfs   │
│                                        ↓                         │
│                              Polkit Authorization                │
│                                        ↓                         │
│                              Helper Binaries → sysfs writes      │
└─────────────────────────────────────────────────────────────────┘
```

## Features

| Feature | Description |
|---------|-------------|
| **Platform Profile** | Fn+Q modes (low-power, balanced, performance) |
| **CPU Governor** | Kernel frequency scaling policy |
| **EPP** | Energy Performance Preference (amd-pstate active/guided only) |
| **CPU Boost** | Turbo boost enable/disable |
| **AMD GPU Profile** | Power profile for AMD graphics |
| **Battery Charge Type** | Long Life / Standard charging mode |

---

## Installation

```bash
cd ~/.local/src/x-power
./install.sh
```

The installer will:
1. Build release binaries
2. Install to `/usr/lib/x-power/`
3. Configure D-Bus and Polkit
4. Enable and start the systemd service

---

## Uninstallation

```bash
cd ~/.local/src/x-power
./uninstall.sh
```

Or manually:
```bash
sudo systemctl stop x-power
sudo systemctl disable x-power
sudo rm -rf /usr/lib/x-power
sudo rm -f /etc/systemd/system/x-power.service
sudo rm -f /usr/share/dbus-1/system-services/org.xshell.Power.service
sudo rm -f /usr/share/dbus-1/system.d/org.xshell.Power.conf
sudo rm -f /usr/share/polkit-1/actions/org.xshell.power.policy
sudo rm -f /usr/lib/systemd/system-sleep/x-power-resume.sh
sudo rm -rf /var/lib/x-power
sudo systemctl daemon-reload
```

---

## Kernel/Driver Changes

### Automatic Detection

x-power **automatically detects** system capabilities at daemon startup:

- **No reinstall needed** when kernel or driver changes
- Simply restart the daemon: `sudo systemctl restart x-power`
- Or reboot - detection happens on every boot

### How It Works

```
Boot → Capabilities::discover() → Cache all sysfs info → Compare hash
                                                              ↓
                                      Hash mismatch? → Validate saved state
                                                              ↓
                                      Apply only valid settings, discard invalid
```

### Example Scenarios

| Scenario | What Happens |
|----------|--------------|
| Switch `amd_pstate=passive` → `active` | EPP becomes available, daemon detects and exposes it |
| Switch `active` → `passive` | EPP unavailable, saved EPP settings ignored, UI hides EPP |
| Kernel upgrade | Hash changes, all settings validated against new capabilities |

---

## D-Bus Interface

- **Service:** `org.xshell.Power`
- **Path:** `/org/xshell/Power`
- **Bus:** System

### Properties (Read)

| Property | Type | Description |
|----------|------|-------------|
| `KernelVersion` | string | e.g., `6.18.2-arch2-1` |
| `AmdPstateMode` | string | `Active (EPP)`, `Passive (Kernel)`, `Guided (Hybrid)` |
| `CpuDriver` | string | `amd-pstate-epp`, `amd-pstate`, `acpi-cpufreq` |
| `PolicyCount` | u32 | Number of CPU frequency policies |
| `CpuCount` | u32 | Total CPU cores |
| `EppAvailable` | bool | Whether EPP exists on this system |
| `EppControllable` | bool | EPP available AND governor != performance |
| `PlatformProfile` | string | Current profile |
| `CpuGovernor` | string | Current governor |
| `EnergyPerformancePreference` | string | Current EPP |
| `CpuBoostEnabled` | bool | Boost state |
| `AmdGpuProfile` | u32 | Current GPU profile ID |
| `SafeModeActive` | bool | Any feature locked |
| `LastError` | string | Last error message |

### Methods

| Method | Signature | Description |
|--------|-----------|-------------|
| `SetPlatformProfile` | `s → b` | Set profile, returns success |
| `SetGovernor` | `s → b` | Set CPU governor |
| `SetEpp` | `s → b` | Set EPP (fails if unavailable) |
| `SetCpuBoost` | `b → b` | Enable/disable boost |
| `SetAmdGpuProfile` | `u → b` | Set GPU profile (0-6) |
| `SetChargeType` | `s → b` | Set battery charge type |
| `RestoreState` | `→` | Restore saved settings |
| `ResetSafeMode` | `→` | Clear all safe mode locks |

### Signals

| Signal | Signature | Description |
|--------|-----------|-------------|
| `ProfileChanged` | `s` | Platform profile changed |
| `GovernorChanged` | `s` | Governor changed |
| `EppChanged` | `s` | EPP changed |
| `BoostChanged` | `b` | Boost changed |
| `GpuProfileChanged` | `u` | GPU profile changed |
| `ErrorOccurred` | `ss` | Operation + error message |
| `SafeModeActivated` | | Global safe mode triggered |

---

## Command Line Usage

### Query Current State

```bash
# All properties at once
busctl --system get-property org.xshell.Power /org/xshell/Power org.xshell.Power \
  PlatformProfile CpuGovernor EppAvailable AmdPstateMode

# Capability check
busctl --system get-property org.xshell.Power /org/xshell/Power org.xshell.Power EppAvailable
# Output: b true/false

# Check P-State mode  
busctl --system get-property org.xshell.Power /org/xshell/Power org.xshell.Power AmdPstateMode
# Output: s "Active (EPP)" or s "Passive (Kernel)"
```

### Set Values

```bash
# Set platform profile
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power \
  SetPlatformProfile s "performance"

# Set governor
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power \
  SetGovernor s "schedutil"

# Set EPP (only works if available)
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power \
  SetEpp s "balance_performance"

# Enable boost
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power \
  SetCpuBoost b true

# Set GPU profile (0=auto, 1-6=specific profiles)
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power \
  SetAmdGpuProfile u 0
```

### Safe Mode

```bash
# Check if any feature is locked
busctl --system get-property org.xshell.Power /org/xshell/Power org.xshell.Power SafeModeActive

# Reset safe mode (unlock all features)
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power ResetSafeMode
```

### Service Management

```bash
# Check status
sudo systemctl status x-power

# View logs
sudo journalctl -u x-power -f

# Restart (triggers capability re-detection)
sudo systemctl restart x-power

# Stop
sudo systemctl stop x-power
```

---

## Safe Mode System

### How It Works

| Threshold | Action |
|-----------|--------|
| 3 consecutive failures | Lock that specific feature |
| 5 consecutive successes | Auto-unlock the feature |
| 60 seconds cooldown | Allow retry after cooldown expires |
| 3+ features locked | Global safe mode |

### Per-Feature Locking

Each feature is tracked independently:
- `governor` - CPU governor writes
- `epp` - EPP writes
- `boost` - CPU boost writes
- `gpu` - GPU profile writes
- `platform_profile` - Platform profile writes
- `battery` - Charge type writes

### Recovery

```bash
# Wait 60 seconds, or...
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power ResetSafeMode
```

---

## Files

| Path | Purpose |
|------|---------|
| `/usr/lib/x-power/x-power-daemon` | Main daemon |
| `/usr/lib/x-power/x-power-helper-*` | Privileged helper binaries |
| `/etc/systemd/system/x-power.service` | Systemd service |
| `/usr/share/dbus-1/system-services/org.xshell.Power.service` | D-Bus activation |
| `/usr/share/dbus-1/system.d/org.xshell.Power.conf` | D-Bus policy |
| `/usr/share/polkit-1/actions/org.xshell.power.policy` | Polkit authorization |
| `/usr/lib/systemd/system-sleep/x-power-resume.sh` | Resume hook |
| `/var/lib/x-power/state.json` | Persistent state |

---

## Troubleshooting

### Service Won't Start

```bash
sudo journalctl -u x-power -n 50
```

Common issues:
- Missing `/var/lib/x-power` directory → `sudo mkdir -p /var/lib/x-power`
- D-Bus config missing → reinstall

### EPP Not Working

```bash
busctl --system get-property org.xshell.Power /org/xshell/Power org.xshell.Power EppAvailable
```

If `b false`:
- You're in `amd_pstate=passive` mode
- Or your CPU doesn't support EPP
- Check: `cat /sys/devices/system/cpu/amd_pstate/status`

### Safe Mode Stuck

```bash
busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power ResetSafeMode
```

---

## License

MIT
