#!/bin/bash
set -e

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

echo -e "${GREEN}╔════════════════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║            x-power Installation Script                     ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════════════════╝${NC}"

# Check if running as root
if [[ $EUID -eq 0 ]]; then
    echo -e "${RED}Do not run this script as root!${NC}"
    echo "Run as your normal user. sudo will be used when needed."
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INSTALL_DIR="/usr/lib/x-power"
POLKIT_DIR="/usr/share/polkit-1/actions"
SYSTEMD_USER_DIR="$HOME/.config/systemd/user"

echo -e "\n${YELLOW}[1/5] Building release binaries...${NC}"
cd "$SCRIPT_DIR"
cargo build --release

echo -e "\n${YELLOW}[2/5] Installing daemon and helpers...${NC}"
sudo mkdir -p "$INSTALL_DIR"
sudo cp target/release/x-power-daemon "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-profile "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-governor "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-epp "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-boost "$INSTALL_DIR/"
sudo cp target/release/x-power-helper-gpu "$INSTALL_DIR/"
sudo chmod 755 "$INSTALL_DIR"/*

echo -e "\n${YELLOW}[3/5] Installing Polkit policy...${NC}"
sudo cp polkit/org.xshell.power.policy "$POLKIT_DIR/"

echo -e "\n${YELLOW}[4/5] Installing systemd service...${NC}"
mkdir -p "$SYSTEMD_USER_DIR"
cp systemd/x-power.service "$SYSTEMD_USER_DIR/"
systemctl --user daemon-reload

echo -e "\n${YELLOW}[5/5] Starting service...${NC}"
systemctl --user enable x-power.service
systemctl --user start x-power.service

echo -e "\n${GREEN}╔════════════════════════════════════════════════════════════╗${NC}"
echo -e "${GREEN}║                Installation Complete!                      ║${NC}"
echo -e "${GREEN}╚════════════════════════════════════════════════════════════╝${NC}"

echo -e "\nD-Bus service: ${GREEN}org.xshell.Power${NC}"
echo -e "Object path: ${GREEN}/org/xshell/Power${NC}"

echo -e "\n${YELLOW}Test with:${NC}"
echo "  busctl --user introspect org.xshell.Power /org/xshell/Power"
echo "  busctl --user get-property org.xshell.Power /org/xshell/Power org.xshell.Power PlatformProfile"
