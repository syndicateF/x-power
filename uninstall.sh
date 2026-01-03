#!/bin/bash
# x-power uninstall script
# Completely removes x-power from the system - ZERO LEFTOVERS

set -e

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

echo -e "${GREEN}╔════════════════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║              x-power Complete Uninstallation               ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════════════════╝${NC}"

# Must NOT be root (we'll use sudo where needed)
if [ "$EUID" -eq 0 ]; then
    echo -e "${RED}Do not run this script as root!${NC}"
    echo "Run as your normal user. sudo will be used when needed."
    exit 1
fi

echo ""
echo -e "${YELLOW}[1/6] Stopping service and killing processes...${NC}"
# Stop service first
sudo systemctl stop x-power 2>/dev/null || true
sudo systemctl disable x-power 2>/dev/null || true
sudo systemctl unmask x-power 2>/dev/null || true
# Kill any lingering processes (D-Bus activation, etc.)
sudo killall x-power-daemon 2>/dev/null || true
echo -e "  ${GREEN}✓${NC} Service stopped and processes killed"

echo ""
echo -e "${YELLOW}[2/6] Removing binaries...${NC}"
sudo rm -rf /usr/lib/x-power
echo -e "  ${GREEN}✓${NC} /usr/lib/x-power removed"

echo ""
echo -e "${YELLOW}[3/6] Removing systemd service files...${NC}"
# Remove service and any backups
sudo rm -f /etc/systemd/system/x-power.service*
sudo rm -f /usr/lib/systemd/system/x-power.service*
echo -e "  ${GREEN}✓${NC} Systemd service files removed"

echo ""
echo -e "${YELLOW}[4/6] Removing D-Bus configuration...${NC}"
sudo rm -f /usr/share/dbus-1/system-services/org.xshell.Power.service
sudo rm -f /usr/share/dbus-1/system.d/org.xshell.Power.conf
# Reload D-Bus to unregister the service
sudo systemctl reload dbus 2>/dev/null || sudo killall -HUP dbus-daemon 2>/dev/null || true
echo -e "  ${GREEN}✓${NC} D-Bus files removed and reloaded"

echo ""
echo -e "${YELLOW}[5/6] Removing Polkit policy...${NC}"
sudo rm -f /usr/share/polkit-1/actions/org.xshell.power.policy
echo -e "  ${GREEN}✓${NC} Polkit policy removed"

echo ""
echo -e "${YELLOW}[6/6] Removing state directory...${NC}"
sudo rm -rf /var/lib/x-power
echo -e "  ${GREEN}✓${NC} State directory removed"

echo ""
echo "Reloading systemd daemon..."
sudo systemctl daemon-reload

# Verification
echo ""
echo -e "${YELLOW}Verification - checking for leftovers...${NC}"
LEFTOVERS=0

if [ -d "/usr/lib/x-power" ]; then
    echo -e "  ${RED}✗${NC} /usr/lib/x-power still exists!"
    LEFTOVERS=1
fi

if [ -f "/etc/systemd/system/x-power.service" ]; then
    echo -e "  ${RED}✗${NC} x-power.service still exists!"
    LEFTOVERS=1
fi

if [ -f "/usr/share/dbus-1/system-services/org.xshell.Power.service" ]; then
    echo -e "  ${RED}✗${NC} D-Bus service file still exists!"
    LEFTOVERS=1
fi

if [ -d "/var/lib/x-power" ]; then
    echo -e "  ${RED}✗${NC} State directory still exists!"
    LEFTOVERS=1
fi

if pgrep -x "x-power-daemon" > /dev/null; then
    echo -e "  ${RED}✗${NC} x-power-daemon process still running!"
    LEFTOVERS=1
fi

if [ $LEFTOVERS -eq 0 ]; then
    echo -e "  ${GREEN}✓${NC} All files removed successfully!"
fi

echo ""
echo -e "${GREEN}╔════════════════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║         x-power has been completely uninstalled            ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════════════════╝${NC}"
echo ""
echo "Note: Source code in ~/.local/src/x-power is NOT removed."
echo "      Run 'rm -rf ~/.local/src/x-power' to remove source."
