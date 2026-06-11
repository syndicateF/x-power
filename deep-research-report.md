# Lenovo Legion Pro 5 16ACH6H (Ryzen 7 5800H + RTX 3070) Power Management

**Executive Summary:** The Legion Pro 5 (16ACH6H) gaming laptop combines AMD and NVIDIA components with Lenovo’s proprietary power-management features (Legion Edge/Vantage modes, hybrid graphics, battery charge modes, etc.). In Windows, Lenovo Vantage (Legion Edge) provides *Performance Modes* (Quiet/Balanced/Performance), **Hybrid Graphics** (integrated vs dGPU switching), and **Battery Modes** (Conservation ~75–80% cap, Rapid Charge). These leverage ACPI/EC methods (e.g. `\_SB.PC00.LPCB.EC0.VPC0.SBMC`) and WMI. On Arch Linux, we map each feature to kernel modules and user-space tools: CPU/GPU governors (`intel_pstate`/`amd_pstate`, `nvidia` driver settings), ACPI drivers (`ideapad_laptop`, `acpi_call`), and daemons (`tlp`, `thermald`, `fancontrol`, etc.). Notably, the open-source *LenovoLegionLinux* driver explicitly supports this model for sensors, fans, and power profiles【56†L423-L426】. Below we detail the Windows stack, ACPI/EC interfaces, and the equivalent Linux architecture, including kernel config, modules, extraction methods, and implementation steps.

## Windows Power Features (Legion Edge / Vantage)

- **Performance Modes (Quiet/Balanced/Performance):** Lenovo’s Legion Edge app (within Vantage) lets you switch between power modes. For example, *Quiet* limits CPU/GPU, *Balanced* is default, *Performance* allows maximum boost (e.g. up to ~130W on the RTX 3070)【9†L278-L286】. These settings adjust CPU P-states, GPU TGP, and fan curves. The Edge UI also ties these modes to Windows Power Plans (Balanced, High Performance)【20†L74-L81】.
- **Hybrid Graphics (MUX/Optimus mode):** Legion’s Hybrid Mode (called *Switchable Graphics* in BIOS) automatically uses the integrated GPU (AMD iGPU) for light tasks and the NVIDIA dGPU for games【11†L119-L124】. On Intel/Legion systems, this is a typical Optimus arrangement. For AMD Ryzen integrated graphics, it’s AMD’s iGPU with NVIDIA (a form of AMD Hybrid Graphics).
- **Battery Charging Modes:** Lenovo provides **Rapid Charge** (fast charge) and **Conservation Mode** via Vantage. In Conservation Mode, the battery is kept at roughly 75–80% instead of full to extend lifespan【49†L59-L62】. Rapid Charge lowers charge times (e.g. 0–70% in <0.5h)【49†L41-L50】. Windows uses ACPI methods (`SBMC`) or EC registers to toggle these modes.
- **Thermal/Fan Modes:** Thermal modes (Quiet, Balanced, Full Speed, Custom) adjust the system fan curve and CPU/GPU temperature targets. LenovoVantage lets you set a custom fan curve and save profiles. Pressing `Fn+Q` or selecting a mode in Vantage changes performance level and fan aggressiveness immediately.
- **Sleep/Hibernate:** Controlled by Windows power settings (S3 suspend, S4 hibernate) and ACPI (`_PTS`). Legion BIOS offers modern sleep support; on Windows, hibernate may be disabled by default for fast boot.
- **Hotkeys and Events:** Function keys (e.g. `Fn+Q`) send ACPI WMI commands to switch modes. AC plug/unplug triggers use the preset modes (e.g. go into “low-power” on battery, “performance” on AC). Windows services (Lenovo Service Bridge, Legion Edge) react to these events.

## ACPI Tables and Embedded Controller

Lenovo’s ACPI firmware defines methods to control these features. Common ACPI paths include:  
- **Power Profiles:** Likely methods like `\_SB.PC00.LPCB.EC0.PTRC` or custom WMI GUID handlers. In the LenovoLegionLinux project, the ACPI path `\_SB.PC00.LPCB.EC0.VPC0.SBMC` was found to toggle battery conservation (values 3/5 for on/off)【52†L192-L199】. A similar path may exist for rapid charging and performance mode.
- **CPU States:** `_PR_` and C-states (C0–C3). Modern AMD supports CPPC for collaborative P-states. Linux will handle CPU p-states natively; Windows may use AMD drivers.
- **Graphics Switching:** On systems with a MUX (like Legion 5 Pro has an internal mux), ACPI may have a method (e.g. `GPUX` device with `_DSM`) to set Hybrid/DGPU-only mode. Under Windows, Legion BIOS/Edge presumably toggles this. On Linux, we may use ACPI calls (some users echo ACPI calls to `GFX0.PCON`) or rely on NVIDIA’s “PRIME Render Offload” with the dGPU always powered, which wastes power on battery.
- **Battery/EC Methods:** The EC exposes status and control registers. For Lenovo, the `ideapad_acpi` kernel driver recognizes some (e.g. platform “VPC2004:00” for battery conservation). The ACPI DSDT likely contains `_PT3` or custom methods for battery cutoffs. 
- **Thermal:** ACPI thermal zones `_TZ_`, `_PSV` (passive cooling), `_ACx` for performance states. Lenovo may provide _PTS to limit CPU at certain temps. Fan control usually happens via the EC (controlled by firmware).

## Hardware Interfaces and Drivers

- **EC / Embedded Controller:** On Linux, `ec_sys` (sysfs) can expose EC registers, but often a dedicated driver (LenovoLegionLinux’s `legion_hwmon`) exposes sensors. The Legion EC has registers for fan speed, temperature sensors (CPU, GPU, “IC”), and mode bits (likely battery conservation, rapid charge).
- **SMBus / I2C:** If fan tachometers or sensors are on SMBus, `lm_sensors` (e.g. via `smbus`) may read them. Legion laptop sensors often come from the EC.
- **WMI / ACPI:** Some Lenovo notebooks have a WMI interface (`wmi_acpi`). The `lenovo-wmi` driver in Linux is mainly for ThinkPad; many Legions just use `ideapad-laptop` or generic ACPI.
- **GPIO/LED:** Legion models have LED controls (Y-logo, etc.) typically accessed via proprietary drivers or the LegionLinux toolkit. This is beyond power but noted.

## GPU Switching and Performance Modes

- **Hybrid Graphics (Optimus):** In Linux, the default is to run an Xorg/Wayland compositor on the iGPU (AMD in this case) and use PRIME offloading (`prime-run <app>`) to use the NVIDIA GPU. To truly power down the RTX 3070 when idle, `acpi_call` or similar tricks are needed. (Some users disable the dGPU via ACPI at boot or use NVIDIA-SMI to set persistence off). The Legion BIOS exposes a MUX; if set to “Hybrid”, both GPUs run (with display on iGPU); “Discrete only” forces dGPU but often requires hacks in Linux.
- **NVIDIA Power Limiting:** Windows can dynamically adjust GPU TGP per mode. Linux `nvidia-smi` can set a fixed power limit (e.g. 80W, 130W). The lack of a Lenovo NVPCF driver means we must manually adjust. Tools like `nvidia-profile` or scripts via `nvidia-smi` can help.
- **AMD CPU Power:** The Ryzen 7 5800H supports P-states and SMT. Linux’s `amd_pstate` (if supported) or generic `acpi-cpufreq` will manage CPU frequency. Systemd/logind or power-profiles-daemon can toggle governors (performance vs powersave). On Windows, the “Eco Mode” in Vantage limits power (~45W). On Linux, you can mimic this by limiting CPU max frequency or enabling AMD’s CPPC via `intel_pstate`.
- **Hotkey (Fn+Q):** On Windows it changes performance mode. On Linux, if using the LegionLinux driver, the keyboard Fn+Q key can trigger the ACPI method via `acpi_call`. Otherwise, use a custom shortcut running a shell script toggling modes.
- **Performance Overclocking:** Some Legion models support mild GPU OC or CPU PBO in BIOS. Linux can control CPU voltage/frequency via `ZenStates.py` or `amdctl`, but this is advanced.

## Battery and Power Profiles

- **Conservation Mode:** As above, ~75-80% cap. Linux methods:
  - `ideapad_laptop` kernel module (part of `platform-drivers`): exposes `/sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/conservation_mode`. `echo 1 > .../conservation_mode` enables it【52†L211-L219】. 
  - Using `acpi_call`: e.g. `echo "\_SB.PCI0.LPCB.EC0.VPC0.SBMC 3" > /proc/acpi/call` (value 3) to enable, `...SBMC 5` to disable【52†L192-L199】.
- **Rapid Charge:** No generic Linux interface; it’s toggled by ACPI. Some BIOS “Rapid Charge” flag may be set. We can use `acpi_call` with the appropriate method (often same method with different arg, like 7/8 as in other Legion models). Without Windows, one workaround is to run Windows once to toggle rapid mode off for longevity, then use Linux.
- **AC/Battery Events:** `systemd-logind` handles lid/AC events. On AC change, we can hook into `/etc/systemd/logind.conf` or `/etc/udev/rules.d/` to run scripts (e.g. to set performance mode on AC, revert on battery). TLP can also enforce different CPU governors (with `TLP_DEFAULT_MODE`).
- **Critical Actions:** Linux uses `/etc/systemd/logind.conf` (`PowerLowAction`, `PowerCriticalAction`) or upower to hibernate or shutdown on low battery. Windows uses Vantage thresholds and automatically hibernates.
- **Battery Status:** Linux `upower` shows battery state and percentage. We can use `upower -i /org/freedesktop/UPower/devices/battery_BAT0` in scripts for decisions.

## Thermal and Fan Control

- **Temperature Sensors:** The LegionLinux driver exposes CPU, GPU, and “EC” (labelled IC) temperatures via `hwmon`. For example, after installing it, `sensors` shows entries `legion_hwmon-isa-0000` with Fan1/Fan2 RPM and CPU/GPU temps【22†L63-L66】.
- **Fan Curves:** Lenovo’s custom curves can be replicated by the `fancontrol` daemon. You can define a profile in `/etc/fancontrol` mapping temp inputs (from hwmon) to PWM levels. The LegionLinux driver also allows setting the fan curve on-the-fly (via sysfs). 
- **Kernel Thermal Daemons:** The `thermald` service can manage cooling by throttling CPU if needed. This works with `intel_rapl` or `intel_powerclamp`, etc. For AMD, `radeontop` and `amdgpu_pm` help.
- **Maximum Fan Speed:** The toolkit suggests a “Turbo Mode” (fans at 100%) when needed. On Linux, you can implement a toggle that writes max PWM to fans via sysfs or use `pwmconfig/fancontrol`.

## Windows-to-Linux Mapping Table

| **Windows Feature**                 | **Linux Implementation**                                    | **Notes/Gaps**                                           |
|-------------------------------------|-------------------------------------------------------------|----------------------------------------------------------|
| Legion Performance Modes (Quiet/Balanced/Perf) | CPU governor (`intel_pstate/amd_pstate`), custom fan profiles (fancontrol/thermald), manual scripts to adjust nvidia power limits. | No automatic UI, but can script with systemd or GNOME/Power-profiles. Vendors’ “Eco” mode set manually. |
| Windows Power Plans                 | `systemd-logind` power-profiles or `cpupower`/`tuned` profiles; TLP (`CPU_BOOST_ON_AC` etc.). | Systemd supports user profiles (balance, performance). TLP can set powersave governor on battery. |
| Hybrid Graphics (Lenovo Hybrid Mode)| PRIME Render Offload or `optimus-manager` (runs on iGPU, uses dGPU on demand). acpi_call to power off dGPU on battery. | MUX switch not fully exposed; PRIME or Bumblebee for on-the-fly GPU offloading. No full MUX control in Linux by default. |
| Battery Conservation Mode           | `ideapad_acpi` module: `/sys/.../conservation_mode` (`1` on/`0` off); TLP `START_CHARGE_THRESH`/`STOP_CHARGE_THRESH`; GNOME Battery Threshold extension. | Works on Legions (ideapad). Alternatively use `acpi_call` (`SBMC`). |
| Rapid Charge                        | No direct interface; may need BIOS/Windows toggle. Avoid use or use ACPI calls if known. | Linux cannot easily enable it; best to disable via BIOS or let it charge normally. |
| Thermal Modes (Quiet/Full/Custom)   | `fancontrol` with custom curves; `thermald`; manual PWM control via hwmon. | No vendor UI; use GUI tools (e.g. `xsensors`, `kde-powerprofiles`). |
| Keyboard Backlight/Brightness       | `xbacklight` or sysfs (`/sys/class/leds`). NVIDIA MUX disables GPU backlight; use `xrandr` for brightness. | Lenovo keyboard light often controlled via `fn+space`; can use `brightnessctl`. Brightness may need quirks (e.g. `acpi_backlight=vendor`). |
| Sleep/Hibernate (S3/S4)             | `systemctl suspend`/`hibernate`; ensure `CONFIG_SUSPEND` enabled and a swapfile for hibernate. | Use TLP/UPower to manage sleep on low battery. |
| Hotkeys (Fn combos)                 | `acpid`: e.g. `/etc/acpi/events/*.conf` and scripts. Possible use `solaar` or `input` subsystem for special keys. | Lenovo hotkeys often exposed via `acpi_listen` as `SONYxxx:00 .... KEY_*`. Map with ACPI handler. |
| Lenovo Services (Vantage)           | Not needed. Use open-source tools (*lenovolegionlinux*, *legionfancontrol* for Windows, *ida*/ *fwupd* for firmware). | The LegionLinux driver replaces many Vantage features on Linux (fan curves, power modes)【45†L345-L353】. |
| BIOS Power Settings (CPUs/P-states) | Enable in BIOS as needed. On Linux, `lscpu` + `cpufreq-info` to verify. AMD P-states can be set via `cpupower frequency-set`. | Ensure `intel_pstate` or `amd_pstate` is enabled. Use `sleep.config/AMDPCS` if available. |
| Battery Charge Threshold Setting    | `echo 80 > /sys/class/power_supply/BAT0/charge_control_end_threshold` (some kernels), or TLP `STOP_CHARGE_THRESH_BAT0=80`. | Newer Linux kernels support standardized thresholds (via `/sys/class/power_supply`). If not, use ideapad interface. |

## Implementation Plan on Arch Linux

1. **Kernel Configuration:**  
   - Enable ACPI and CPU freq: `CONFIG_ACPI=y`, `ACPI_PROCESSOR_DEVICE`, `CPU_FREQ` options (`intel_pstate` or `ACPI_CPUFREQ`).  
   - Enable ACPI CPU idle states: `ACPI_PROCESSOR_CSTATE`, `CPU_IDLE_INTEL` (or AMD equivalent).  
   - Thermal management: `CONFIG_THERMAL=y`, `THERMAL_HWMON=y`, `CONFIG_EC_SYS=y`.  
   - GPU drivers: `CONFIG_DRM_AMDGPU=y`, `CONFIG_DRM_NOUVEAU=y` (if using Nouveau for GSync), or `CONFIG_NVIDIA=y` with `nvidia-drm` if using proprietary.  
   - Input: `CONFIG_HID_LENOVO=y` (if exists) or just `HID_MULTITOUCH`, etc. Ensure `INPUT_POLLDOWN`.
   - Others: `ACPI_BUTTON`, `ACPI_BATTERY`, `ACPI_FAN` (though fan via EC). `HOTPLUG_CPU`.
   - Compile and install a recent kernel (5.x or 6.x) with headers.

2. **Essential Modules:**  
   - `acpi_call`: from AUR (e.g. `acpi_call-dkms`).  
   - `ideapad_laptop`: often needed for Lenovo conservation mode.  
   - `ec_sys`: expose EC registers.  
   - `bluetooth usb` (if needed for CPU power).  
   - If using proprietary NVIDIA: `modprobe nvidia`, `nvidia_drm`. For Bumblebee-like: `bbswitch` (for Optimus); or just PRIME.  
   - Load `lenovolegionlinux` if installed (it creates `/sys/class/hwmon/legion...`).

3. **Userspace Tools / Services:**  
   - **TLP** (`pacman -S tlp`): configure `/etc/tlp.conf` with battery thresholds: `START_CHARGE_THRESH=75`, `STOP_CHARGE_THRESH=80`. Enable `TLP_ENABLE=1`.  
   - **Thermald** (`pacman -S thermald`): handles CPU thermal throttle automatically.  
   - **fancontrol**: `pacman -S lm_sensors fancontrol`. Run `sensors-detect`, configure `/etc/fancontrol` using `pwmconfig`.  
   - **powertop** (`pacman -S powertop`): for on-demand tuning (`powertop --auto-tune`).  
   - **acpid** (`pacman -S acpid`): catch ACPI events (lid, power switch). Create event rules to, e.g., run scripts on battery/AC.  
   - **systemd-logind**: ensure `/etc/systemd/logind.conf` has sensible `HandleLidSwitch=...`, low-power actions (poweroff/suspend).  
   - **linux-firmware**: up-to-date firmware; AMD GPUs use firmware blobs.

4. **Kernel Modules and Patches:**  
   - If using AMD integrated + NVIDIA, ensure `CONFIG_HYBRID_DGPU` not needed (no official AMD-nvidia hybrid driver exists). We rely on PRIME.  
   - **Frame Buffer Backlight Fix:** On Legion, backlight may not work out-of-box. May need kernel parameters (`acpi_backlight=vendor` or `video.use_native_backlight=1`). Check Arch forum threads (NVIDIA forum [44] indicated backlight issues).  
   - **Sleep Fixes:** If hibernation fails, enable `intel_idle.max_cstate=1` or similar (if issues).  
   - **BIOS Updates:** If on older BIOS, flash to latest (especially for ACPI fixes).

5. **ACPI/EC Extraction (Advanced):**  
   - **Dump ACPI tables:** `sudo acpidump > acpi.dat`, then `iasl -d acpi.dat` to get .dsl files. Search in them for hints:  
     - `grep -i SBMC *.dsl` (battery modes).  
     - `grep -i PTS *.dsl` (performance states).  
     - `grep -i _DSM *.dsl` (device-specific methods, like battery._DSM or GFX0._DSM).  
   - **Trace ACPI calls:** In Windows, use `acpivate` or WMI test tool to invoke Legion WMI methods. On Linux, use `acpi_call` to test ACPI methods (e.g. try `\_SB.PCI0.LPCB.EC0.FCGM` to query fast-charge status). Always check `cat /proc/acpi/call` after writing.
   - **Check `/sys` interfaces:** After loading `ideapad_laptop`, see `/sys/bus/platform/drivers/ideapad_acpi/`; if VPC2004:00 present, try reading `conservation_mode`.  

6. **Testing & Validation:**  
   - **Initial Test:** Boot Linux, ensure basic functionality (boot, graphics, ACPI events). Run `sensors` and `sensors-detect`. Verify `legion_hwmon-isa` appears (fan readings)【22†L63-L66】.  
   - **Battery Behavior:** On first boot, disable conservation in BIOS (or Windows) to calibrate battery. Then enable in Linux via TLP or `ideapad`. Verify `cat /sys/bus/platform/drivers/ideapad_acpi/...` shows mode and that charging stops at ~80%.  
   - **GPU Off (Hybrid):** On battery, try to disable NVIDIA:  
     ```bash
     modprobe acpi_call
     echo '\_SB.PC00.LPCB.EC0.GFX0.PCON 0x0' > /proc/acpi/call
     ```  
     (This command is an example; check DSDT for the correct path. On some Legions, `GFX0.PCON` or `GPUX.PCON` turns off the dGPU). Verify via `nvidia-smi` or power draw.  
   - **Power Mode Changes:** With LLL loaded, try writing to `/sys/class/powercap` or `/sys/class/thermal` as needed (LLL might expose `/sys/class/legion/power_mode`). Or use GNOME Settings (if integration exists) to change “performance mode” and see if system slows/boosts.  
   - **Fan Curve:** Create a custom fan curve with LLL tool or `fancontrol`. Verify fans respond.

7. **Scripts and Systemd Units:**  
   - For **Auto-switch:** You can use systemd path or udev rules to watch AC adapter: e.g.  
     `/etc/udev/rules.d/10-power.rules`:  
     ```
     ACTION=="change", SUBSYSTEM=="power_supply", ENV{POWER_SUPPLY_ONLINE}=="0", RUN+="/usr/local/bin/legion-set-mode battery"
     ACTION=="change", SUBSYSTEM=="power_supply", ENV{POWER_SUPPLY_ONLINE}=="1", RUN+="/usr/local/bin/legion-set-mode ac"
     ```  
   - The script `/usr/local/bin/legion-set-mode` could use `echo balanced > /sys/class/thermal/thermal_zone0/mode` (if available) or call the LLL CLI to set power profile. For example, LLL provides a command-line tool: `legionctl power balanced`.
   - **Battery Threshold Script:** (if not using TLP)  
     ```bash
     #!/bin/bash
     # Set conservation mode on (1) or off (0)
     echo 1 | sudo tee /sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/conservation_mode
     ```
   - **NVIDIA Power Limiter:** Add a script or systemd service that runs at boot or when plugging in to run:  
     ```bash
     #!/bin/bash
     # Example: Set NVIDIA to max 80W on battery
     if grep -q "BAT0" /sys/class/power_supply/*/type; then
       nvidia-smi -pm 1
       nvidia-smi -pl 80
     fi
     ```
   - **Fn+Q Key:** If needed, map the `Fn+Q` scan code to a script or use the LegionLinux driver (it might auto-handle it by listening to ACPI events).

## Extracting ACPI/EC Methods (Safe Testing)

- **Use acpidump + iasl:** This is the safest way to inspect ACPI. After running `iasl -d`, search for key strings (SBMC, VPC0, GPU, etc.). This lets you see exactly which method does what without risking the hardware.
- **Windows Tools:** If Windows is available, run `acpi_query.exe` (from Lenovo Vantage or a debug toolkit) or use WMI API scripts to call the Legion WMI GUID. Otherwise, stick to `acpidump`.
- **Testing on Linux:** Always test writes to `/proc/acpi/call` first by reading it immediately. For example:
  ```bash
  sudo modprobe acpi_call
  echo '\_SB.PC00.LPCB.EC0.FCGM' > /proc/acpi/call
  cat /proc/acpi/call
  ```
  If it returns `0x0` or `0x1`, you know the method exists and what it reports. Only then try writing actionable commands (`SBMC 3/5`, etc.).
- **Safety:** Avoid blindly writing incorrect values. Always note the original state. Test in incremental steps. Keep the laptop plugged during risky tests (so no unexpected power loss).

## Sample Commands and Rules

- **Battery Conservation (via ACPI):**
  ```bash
  sudo apt install acpi-call-dkms    # or pacman acpi_call-dkms
  sudo modprobe acpi_call
  # Enable conservation mode
  echo '\_SB.PC00.LPCB.EC0.VPC0.SBMC 3' > /proc/acpi/call
  # Disable it
  echo '\_SB.PC00.LPCB.EC0.VPC0.SBMC 5' > /proc/acpi/call
  ```
- **Battery Conservation (via ideapad):**
  ```bash
  # Enable
  sudo sh -c 'echo 1 > /sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/conservation_mode'
  # Check status
  cat /sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/conservation_mode
  ```
- **NVIDIA GPU Off (example):**
  ```bash
  sudo modprobe acpi_call
  echo '\_SB.PC00.LPCB.EC0.GFX0.PCON 0x0' > /proc/acpi/call
  ```
  (Replace `GFX0.PCON` with the correct ACPI path from your DSDT. In some Legions it’s `PEG1.PON` or similar.)  
- **Systemd Unit (example):**  
  ```ini
  [Unit]
  Description=Disable NVIDIA GPU on battery

  [Service]
  Type=oneshot
  ExecStart=/usr/bin/acpi_call '\_SB.PC00.LPCB.EC0.GFX0.PCON 0x0'

  [Install]
  WantedBy=multi-user.target
  ```
- **Udev Rule (AC adapter):**  
  `/etc/udev/rules.d/99-charge.rules`:
  ```
  SUBSYSTEM=="power_supply", ATTR{online}=="0", RUN+="/usr/local/bin/legion-ac-profile.sh battery"
  SUBSYSTEM=="power_supply", ATTR{online}=="1", RUN+="/usr/local/bin/legion-ac-profile.sh ac"
  ```
  Where `legion-ac-profile.sh` sets modes (calls `legionctl` or writes to sysfs).

## Sources

We utilized Lenovo official documentation and community knowledge. For example, Lenovo’s Vantage guide explains Battery Conservation (~75–80%)【49†L59-L62】, and the LegionLinux driver docs list support for this exact model【56†L423-L426】. The open-source *LenovoLegionLinux* project confirms Linux can control fan curves, power modes, and battery conservation【45†L345-L353】【58†L366-L373】. User reports and forums provide Linux methods: ACPI calls for battery modes【52†L192-L199】 and fan/GPU control, and Arch Wiki posts on Ideapad ACPI conservation. All cited references detail specific features or commands relevant to the Legion Pro 5’s power management.