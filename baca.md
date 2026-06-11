# Lenovo Legion Power Management Architecture (Windows) and Linux Equivalent

Executive Summary: Modern Lenovo Legion gaming laptops use a sophisticated power-management stack that includes Lenovo utilities (Vantage/Legion Edge), Windows power plans, OEM drivers, and ACPI/EC firmware to control CPU/GPU power states, battery charging, and thermal/fan behavior. Key features include “Quiet/Balanced/Performance” modes (tied to different CPU/GPU power limits), Hybrid Mode (Optimus graphics switching), Battery Conservation/Rapid Charge modes, and custom fan/thermal profiles. To replicate this on Arch Linux, we map each Windows feature to Linux subsystems (e.g. cpufreq, intel_pstate/amd_pstate, nvidia/amdgpu, ACPI interfaces, battery daemons, etc.), identify needed kernel modules (ACPI/WMI drivers, ideapad_acpi, etc.), and use tools like tlp, thermald, fancontrol, acpid, and power-profiles-daemon. We also outline methods (using acpidump, WMI tools, reverse-engineering) to extract ACPI/EC methods and Windows driver behavior, provide example scripts and udev rules (e.g. to set battery thresholds or disable the GPU), and recommend primary sources (Lenovo docs, Linux kernel docs, GitHub projects like *LenovoLegionLinux*). The following report details the Windows stack, ACPI/EC interfaces, and a step-by-step Arch Linux implementation plan, with mappings and diagrams of component interactions.

## Windows Software Stack: Vantage/Legion Edge and Power Plans  
Lenovo ships Legion laptops with Lenovo Vantage (Gaming) and a special “Legion Edge” interface that bundle *Windows power plans* and device-specific controls. For instance, Vantage’s Hybrid Mode “automatically switches between graphics modes” (integrated vs. discrete) to favor battery life for light tasks and unleash the discrete GPU for gaming【11†L119-L124】. Legion Edge provides *Quiet*, *Balanced*, and *Performance* modes that adjust CPU and GPU limits (e.g. up to ~80W, 95W, or 130W on an NVIDIA RTX 3070) and fan curves【9†L278-L286】. Changing the Legion mode can even switch Windows power plans automatically【20†L74-L81】. Vantage also includes Battery Conservation Mode (limits charge to ~55–60%) and Rapid Charge (fast-charging when plugged in)【34†L1151-L1155】【38†L343-L351】. Thermal management modes (often called *Balanced*, *Full Speed*, etc.) let users override the custom fan curve and CPU/GPU boost behavior. All these features typically interact via WMI and ACPI: pressing Fn hotkeys or selecting a mode sends an ACPI/WMI command to the EC, which adjusts power limits and fan profiles. Windows OEM drivers (ACPI driver, vendor kernel drivers) and services (Lenovo Service Bridge, Energy Management) handle the low-level interfaces.

## ACPI Tables and EC Methods  
Legion BIOS/EC provides ACPI methods for power profiles and battery functions. Common ACPI hooks include _PR_ (processor states), _PTS (platform thermal states), and device-specific methods (SBMC, FCGM, etc.) in the embedded controller. For example, reverse-engineering shows Legion’s ACPI path \_SB.PC00.LPCB.EC0 with methods like VPC0.SBMC to enable/disable rapid charge【37†L189-L197】, and FCGM to query conservation mode. The *LenovoLegionLinux* project decompiled these: it found methods to switch performance modes (quiet/balanced/perf) and control fan curves and charge modes via the EC【38†L343-L351】【38†L365-L369】. Generally, the EC monitors temperature sensors (CPU, GPU, “IC” for internal), exposes fan control, and contains registers for power modes. The ACPI firmware (DSDT/SSDT) may define WMI GUIDs as well: e.g. Legion’s Windows WMI GUID that triggers an EC method to set GPU TGP (via the “NVIDIA Platform Controller (NVPCF)”) was identified in a Linux WMI driver attempt【9†L278-L286】【9†L325-L329】. Battery status and thresholds are also managed via ACPI _DSM methods and EC registers.

## Windows-to-Linux Feature Mapping

| Windows Feature                         | Linux Equivalents                                        | Notes / Gaps                                      |
|-----------------------------------------|----------------------------------------------------------|---------------------------------------------------|
| Power Profiles: Quiet/Balanced/Perf (Legion modes) | CPU governors (intel_pstate, amd_pstate), custom scripts to set NVIDIA/AMD limits, custom fancurves via fancontrol/thermald | No built-in Legion mode switch; emulate via systemd power-profiles, cpupower, nvidia-smi or ACPI calls【9†L278-L286】【38†L365-L369】. |
| Windows Power Plans (Balanced/High Perf) | systemd-logind power profiles or TLP/powertop tunables, cpufreq-set | Linux uses CPU scaling governors and user daemons instead.                     |
| Lenovo Hybrid Mode (Optimus)        | PRIME GPU offload: e.g. intel-driver + nvidia-prime, optimus-manager, xrandr or prime-run | Linux can switch GPUs; no LG-specific UI. Also, acpi_call to power off dGPU (see below).【11†L119-L124】 |
| Battery Conservation Mode (60% cap) | ideapad-laptop driver, acpi_call or tlp (STOP_CHARGE_THRESH) | Ideapad ACPI exposes conservation_mode; TLP can set thresholds. Arch/TLP wiki notes conservation via /sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/conservation_mode (echo 1/0)【37†L189-L197】. |
| Rapid Charge (enable/disable)       | Custom ACPI call \\_SB.PC00.LPCB.EC0.VPC0.SBMC 0x07/0x08, or tlp/acpi_call scripts | The ACPI method exists but Linux kernel lacks a driver; use acpi_call to toggle it. Arch user successfully disabled Rapid Charge this way【37†L189-L197】【37†L209-L216】. |
| NVIDIA TGP Limits (80W/130W)       | nvidia-smi power-limit, or NVPCF ACPI method (unimplemented) | Linux lacks NVPCF driver; nvidia-smi or custom ACPI calls needed. LegionWMI project notes inability to change TGP without NVPCF driver【9†L278-L286】【9†L325-L329】. |
| Thermal Modes / Fan Curves         | fancontrol (via /etc/fancontrol), thermald, custom hwmon scripts | No vendor UI; user can set custom curves with tools. LenovoLegionLinux provides a hwmon driver to control fans via sysfs【22†L63-L66】【38†L343-L351】. |
| Sleep/Hibernate (ACPI S3/S4)       | systemd-suspend, systemd-hibernate; ensure CONFIG_SUSPEND enabled, swap for hibernate | Standard Linux behavior. Use systemctl suspend etc. |
| Hotkeys (Fn+Q, Fn+Pause, etc.)     | acpid (ACPI events), vendor WMI modules (lenovo-wmi, ideapad-laptop) | ACPI events can be caught by acpid. Lenovo Legion often uses generic ideapad-acpi or wmiacpi. Reverse-engineered Legion project even allows Fn+Q mode via software【38†L365-L369】. |
| Battery Critical Actions           | systemd-logind settings (HandlePowerKey=…, HandleLidSwitch=…, CriticalAction=poweroff/suspend) | Configurable in /etc/systemd/logind.conf. Can also use upower rules for alerts. |
| EC Sensors and LEDs                | ec_sys module or LenovoLegionLinux (legion_hwmon-isa-*), /sys/class/leds/ | The LenovoLegionLinux driver exposes a legion_hwmon device with fan RPMs and temps【22†L63-L66】. LEDs (Y-logo, etc.) can be controlled via sysfs with that driver. |
| Windows Services (Lenovo Bridge, Vantage) | Not needed; use distro packages (e.g. *lenovolegionlinux*) and Linux tools | Lenovo Service Bridge updates can be skipped; Legion UI functions replicated by Linux drivers (see *LenovoLegionLinux*). |

## ACPI/EC Extraction and Reverse-Engineering  

To identify EC methods and WMI interfaces, use tools like acpidump (on Linux with acpica) or Windows utilities (RWEverything, Intel AML). For example, dumping the DSDT/SSDT tables and decompiling with iasl reveals methods like SBMC and FCGM for charge modes【37†L189-L197】【37†L236-L243】. On Windows, tools like Lenovo Settings (legacy) or Vantage and acpi_query DLL can be used; Wireshark with WMITrace can capture Lenovo service calls.

In the Arch forum example, dumping ACPI and searching for “power profiles” led to the right methods【37†L236-L243】. 

_Safe Testing:_ Always test ACPI calls with caution. Use acpidump on Linux and test methods in a VM if possible. The user guide is to write to /proc/acpi/call (after loading acpi_call.ko) and verify results. For example, on a Legion 7, \_SB.PC00.LPCB.EC0.VPC0.SBMC 0x08 was shown to disable rapid charging and was confirmed by checking the battery (user reported “battery no longer heats up”【37†L209-L216】). Always cross-check on a live Windows system first.

## Linux Kernel Modules and Interfaces

To replicate this functionality in Linux, enable and use the following kernel features and modules:

- ACPI and WMI: Kernel config options CONFIG_ACPI (all ACPI subsystems), CONFIG_ACPI_WMI, CONFIG_HOTPLUG_PCI_ACPI. On Lenovo, sometimes ideapad-laptop module works (Legion is Ideapad-like) for battery conservation and hotkeys. Load acpi_call (from AUR or compile) for custom ACPI calls (GPU poweroff, charge modes).
- CPUFreq/Cpuidle: Enable intel_pstate, amd_pstate or acpi-cpufreq, cpufreq, cpuidle, and HWP if Intel speed shift is desired. User tools: cpupower, tuned, or Power-Profiles-Daemon.
- GPU: For NVIDIA Optimus, enable nvidia-drm (proprietary) or nouveau; nvidia kernel module for performance mode. Consider PRIME offloading (nvidia-prime), or optimus-manager. For AMD discrete GPUs, enable AMDGPU driver with Radeon/DC support.
- Thermal/Fan: hwmon support, including ec_sys (for generic EC), and if available, use the LenovoLegionLinux driver (legion_hwmon) which provides /sys/class/hwmon/legion_* to read temps and set fans. Alternatively, standard thinkpad_acpi (less likely) or WMI-based modules.
- Battery: upowerd or TLP can manage battery, along with kernel INT3400 battery modules (ACPI battery drivers) and battery/hotplug subsystem.
- Misc: input subsystem for hotkeys; leds for keyboard and logo lights; usb-hid for possible Mode switch devices.

Userspace daemons/configs:
- TLP/power-profiles-daemon: to set battery thresholds and CPU modes. TLP’s START_CHARGE_THRESH_BAT0 / STOP_CHARGE_THRESH_BAT0 (in /etc/tlp.conf) can emulate conservation mode. (ArchWiki: *TLP* has settings for charge thresholds on supported laptops.) 
- thermald: auto thermal management (usually covered by BIOS on gaming laptops, but can help).
- fancontrol (lm_sensors): to apply custom fan curves. Combine with sensors-detect and the hwmon interface exposed by LenovoLegionLinux. 
- acpid: catch AC/BAT events; use /etc/acpi/events/ rules to run scripts on lid close or battery thresholds.
- systemd-logind: ensure HandleLidSwitch, HandlePowerKey, and low-battery actions are set in /etc/systemd/logind.conf.
- upowerd: desktop notifications on battery status and critical levels.

## Implementation Plan for Arch Linux

1. Kernel Configuration: Enable ACPI and GPU drivers:  
   - CONFIG_ACPI=y, ACPI_DEVICE_CLASS, ACPI_WMI, HOTPLUG_PCI_ACPI, SUSPEND, INTEL_PSTATE (if Intel), AMD_PSTATE (if AMD).  
   - CONFIG_NVIDIA_DRM=y (if using proprietary NVIDIA), or CONFIG_DRM_AMDGPU=m, CONFIG_DRM_NOUVEAU=m.  
   - CONFIG_CPU_IDLE_INTEL/__AMD, CONFIG_THERMAL=y.  
   - Consider CONFIG_EC_SYS for generic EC sysfs.  

2. Install Modules/Packages:  
   - modprobe acpi_call, ideapad_laptop (some Legions emulate Ideapad ACPI).  
   - Install lenovolegionlinux driver (AUR *lenovolegionlinux-dkms-git*) to get legion_hwmon. Or compile from github.  
   - Install TLP (pacman -S tlp), powertop, thermald, fancontrol (lm_sensors), acpid, systemd.  

3. ACPI Dump & Analysis (optional):  
   - Use sudo acpidump > acpi.dat and iasl -d acpi.dat to get readable tables. Search for SBMC, FCGM, PTS_, or WMI GUIDs. (See Ubuntu’s ACPI debugging guides【37†L236-L243】.)

4. Patches/Workarounds:  
   - If using AMD GPU, recent kernels may require enabling runtime D3 (NVIDIA has its own). If fans not detected, use LenovoLegionLinux to enable hwmon.  
   - For GPU power control: plan to use acpi_call or nvidia-smi. Blacklist nouveau if using proprietary and disable it via GRUB to avoid auto-on.  

5. Settings and Scripts:  
   - Battery Conservation: Add to /etc/tlp.conf: 
    
     START_CHARGE_THRESH_BAT0=55
     STOP_CHARGE_THRESH_BAT0=60
     
 
     or enable via echo 1 | sudo tee /sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/conservation_mode.  
   - Rapid Charge: Create a script (or systemd service) to run at boot or on AC plug:
    
     # disable rapid charge
     modprobe acpi_call
     echo '\_SB.PC00.LPCB.EC0.VPC0.SBMC 0x08' > /proc/acpi/call
     
   - GPU Discrete Off (Hybrid Mode): A systemd service or display-manager hook: 
    
     #!/bin/bash
     modprobe acpi_call
     # Disable NVIDIA GPU on battery
     echo '\_SB.PC00.LPCB.EC0.GFX0.PCON 0x0' > /proc/acpi/call
     
     (The exact ACPI method name may vary; some use GFX0.PCON or similar. Test via cat /proc/acpi/call.)  
   - Fan Curves: Create /etc/fancontrol to map hwmon inputs (e.g. legion_hwmon) to fan speed outputs. Use sensors (now shows fans via legion_hwmon【22†L63-L66】) to calibrate.  
   - Thermal Profiles: Use echo conservative > /sys/class/thermal/thermal_zone*/mode (if supported) or rely on TLP and thermald.  

6. Udev Rules:  
   - Trigger battery scripts on AC plug: in /etc/udev/rules.d/, catch POWER_SUPPLY_ACAD=0 (AC unplug) and call the GPU off script.  
   - Catch lid switch or sleep key events via acpid.  

7. Kernel Update and Testing:  
   - After enabling acpi_call and modules, reboot and test:  
     - Run sudo tlp-stat -b to verify thresholds.  
     - Check sensors output shows legion_hwmon-isa-* with fan RPMs (installed driver).  
     - Use powertop to verify CPU governor and device auto-suspend.  
     - Switch power modes with echo commands (as above) and measure effect.  

8. Safety:  
   - EC Bricking: Avoid writing unknown values to \_SB...EC0.*. Only use tested commands. Always note the original value (cat /proc/acpi/call before writing).  
   - BIOS Updates: Keep BIOS/EC updated via Windows or fwupd to avoid firmware bugs.  
   - Backup: Save a copy of ACPI tables (acpidump).  

## Component Interaction and Mode Flow (Mermaid)  
flowchart LR
  subgraph Windows Side
    Vantage -->|calls ACPI/WMI| EC_Firmware
    PowerButton -->|ACPI Event| OS_PowerMgmt
    LegionEdge -->|Custom profile| OS_PowerPlans
    HybridMode_Click -->|WMI/ACPI| GraphicsAdapter
  end
  subgraph Linux Side
    systemd_Logind -->|Power/BAT events| OS_PowerMgmt
    TLP/PowerDaemon -->|sets| cpufreq[intel_pstate/amd_pstate]
    acpi_call -->|executes| EC_Firmware
    prime/optimus -->|GPU Switch| GraphicsAdapter
    fancontrol -->|via hwmon| FanHardware
  end
  subgraph Hardware
    GraphicsAdapter -->|Power draw/Idle| GPU_PowerManagement
    EC_Firmware -->|controls| FanHardware
    Battery -->|provides power| SystemBoard
    CPU -->|throttles| SystemBoard
  end
  Vantage -.->|Sync| OS_PowerMgmt
  OS_PowerMgmt -->|invoke| GraphicsAdapter
  GraphicsAdapter -->|charge states| Battery
This diagram shows how Windows Vantage/Legion Edge and Linux power daemons invoke ACPI/WMI calls to the embedded controller (EC) and GPU, affecting hardware (CPU/GPU power states, fans, battery). “OS_PowerMgmt” abstracts the respective Windows or Linux power subsystem.

## Sample Unit File (Mode Switching)

For example, a systemd service to disable the NVIDIA GPU on battery (triggered by AC change) could be:

`ini
# /etc/systemd/system/legion-hybrid.service
[Unit]
Description=Legion Hybrid Mode: disable NVIDIA GPU on battery
After=multi-user.target

[Service]
Type=oneshot
ExecStart=/usr/bin/bash -c "\
  modprobe acpi_call; \
  echo '\_SB.PC00.LPCB.EC0.GFX0.PCON 0x0' > /proc/acpi/call \
"

tomi, [3/11/26 9:30 AM]
[Install]
WantedBy=multi-user.target
`
Enable it with `systemctl enable legion-hybrid.service`.

## Recommended Sources

- Lenovo Documentation: User guides and Vantage feature pages (e.g. Legion Edge page)【11†L119-L124】, Lenovo forums (for ACPI queries).  
- Firmware/ACPI Dumps: Collect via `acpidump` or use others’ dumps (Lenovo bug reports).  
- Windows Drivers: Inspect Lenovo Service Bridge or energy management drivers for EC commands.  
- Linux Kernel Docs: See `Documentation/` for ACPI, battery, cpufreq.  
- GitHub Projects: *johnfanv2/LenovoLegionLinux* (provides a Linux driver and tools)【38†L325-L328】【38†L343-L351】, *adnanpri/legion-wmi* (WMI driver attempt)【9†L278-L286】【9†L325-L329】.  
- Community Wikis/Forums: ArchWiki (power management, Hybrid Graphics) and Arch/Ubuntu forums (user reports on Legion modes, ACPI calls, conservation mode)【22†L63-L66】【32†L111-L119】.

Sources: These details are drawn from Lenovo’s own documentation and community reverse-engineering efforts. For instance, the LenovoLegionLinux project documentation highlights controlling the fan curve, power modes, rapid charging, etc. via ACPI/EC reverse-engineering【38†L325-L328】.  The Legion WMI driver notes the discrete GPU’s power limits per mode and Linux’s lack of NVPCF support【9†L278-L286】.  Arch forum posts illustrate using `acpi_call` to disable Rapid Charge【37†L189-L197】【37†L209-L216】 and to shut off the dGPU for power saving【32†L111-L119】. The Lenovo Vantage site describes Hybrid Mode and battery profiles【11†L119-L124】, and Lenovo marketing explains the 60% charge Conservation Mode【34†L1151-L1155】. These sources inform the above Linux implementation plan.