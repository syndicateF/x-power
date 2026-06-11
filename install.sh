#!/bin/bash
set -e

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

echo -e "${GREEN}╔════════════════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║        x-power Installation (System Bus Architecture)      ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════════════════╝${NC}"

# Check if running as root
if [[ $EUID -eq 0 ]]; then
    echo -e "${RED}Do not run this script as root!${NC}"
    echo "Run as your normal user. sudo will be used when needed."
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INSTALL_DIR="/usr/lib/x-power"
DBUS_DIR="/usr/share/dbus-1/system-services"
DBUS_CONF_DIR="/usr/share/dbus-1/system.d"
POLKIT_DIR="/usr/share/polkit-1/actions"
SYSTEMD_DIR="/etc/systemd/system"

echo -e "\n${YELLOW}[1/7] Building release binaries...${NC}"
cd "$SCRIPT_DIR"
cargo build --release

echo -e "\n${YELLOW}[2/8] Installing daemon and helpers...${NC}"
# Stop service first to prevent 'Text file busy'
sudo systemctl stop x-power 2>/dev/null || true

sudo mkdir -p "$INSTALL_DIR"
sudo cp target/release/x-power-daemon "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-profile "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-governor "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-epp "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-boost "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-gpu "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-charge_type "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-fan_mode "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-camera "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-usb_charging "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-fn_lock "$INSTALL_DIR/"
sudo chmod 755 "$INSTALL_DIR"/*

echo -e "\n${YELLOW}[3/8] Installing D-Bus system service file...${NC}"
sudo mkdir -p "$DBUS_DIR"
sudo cp dbus/org.xshell.Power.service "$DBUS_DIR/"

echo -e "\n${YELLOW}[4/8] Installing D-Bus system configuration...${NC}"
sudo mkdir -p "$DBUS_CONF_DIR"
cat << 'EOF' | sudo tee "$DBUS_CONF_DIR/org.xshell.Power.conf" > /dev/null
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <!-- Only root can own the service -->
  <policy user="root">
    <allow own="org.xshell.Power"/>
  </policy>

  <!-- Anyone can send messages to the service -->
  <policy context="default">
    <allow send_destination="org.xshell.Power"/>
    <allow receive_sender="org.xshell.Power"/>
  </policy>
</busconfig>
EOF

echo -e "\n${YELLOW}[5/8] Installing Polkit policy...${NC}"
sudo cp polkit/org.xshell.power.policy "$POLKIT_DIR/"

echo -e "\n${YELLOW}[6/8] Installing systemd service...${NC}"
sudo cp systemd/x-power.service "$SYSTEMD_DIR/"
# Create state directory (required by systemd ReadWritePaths)
sudo mkdir -p /var/lib/x-power

echo -e "\n${YELLOW}[7/8] Installing resume hook...${NC}"
sudo install -Dm755 systemd/x-power-resume.sh /usr/lib/systemd/system-sleep/x-power-resume.sh

sudo systemctl daemon-reload

echo -e "\n${YELLOW}[8/8] Starting service...${NC}"
sudo systemctl enable x-power.service
sudo systemctl restart x-power.service

sleep 2
if sudo systemctl is-active --quiet x-power.service; then
    echo -e "${GREEN}Service is running!${NC}"
else
    echo -e "${RED}Service failed to start. Check: sudo journalctl -u x-power.service${NC}"
    exit 1
fi

echo -e "\n${GREEN}╔════════════════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║                Installation Complete!                      ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════════════════╝${NC}"

echo -e "\nD-Bus service: ${GREEN}org.xshell.Power${NC} (SYSTEM BUS)"
echo -e "Object path: ${GREEN}/org/xshell/Power${NC}"

echo -e "\n${YELLOW}Test with:${NC}"
echo "  busctl --system get-property org.xshell.Power /org/xshell/Power org.xshell.Power PlatformProfile"
echo "  busctl --system call org.xshell.Power /org/xshell/Power org.xshell.Power SetPlatformProfile s \"performance\""
