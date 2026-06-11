#!/bin/bash
# x-power resume hook
# Fallback: restores power settings after sleep/hibernate
# Main logic is handled by daemon via login1 D-Bus signal
#
# Placed at: /usr/lib/systemd/system-sleep/x-power-resume.sh

case "$1" in
    post)
        # Small delay to ensure daemon is ready after resume
        sleep 1
        busctl --system call org.xshell.Power /org/xshell/Power \
            org.xshell.Power RestoreState 2>/dev/null || true
        ;;
esac
