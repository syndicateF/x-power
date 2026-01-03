#!/bin/bash
# /usr/lib/systemd/system-sleep/x-power-resume.sh
# Restore power state on resume with validation

case "$1" in
    post)
        # Wait for system to stabilize
        sleep 1
        
        # Check if daemon is running
        if ! busctl --system status org.xshell.Power &>/dev/null; then
            logger -t x-power "Daemon not available on resume"
            exit 0
        fi
        
        # Trigger restore (daemon validates internally)
        if busctl --system call org.xshell.Power /org/xshell/Power \
            org.xshell.Power RestoreState 2>/dev/null; then
            logger -t x-power "State restored on resume"
        else
            logger -t x-power "Failed to restore state on resume"
        fi
        ;;
esac
