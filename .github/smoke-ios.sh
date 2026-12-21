#!/usr/bin/env bash
# Chạy trên runner macOS: mở iPhone Simulator, cài app, mở, chụp màn hình + log.
set -eu
mkdir -p smoke-out
APP=$(find dist-sim -maxdepth 2 -name "*.app" -type d | head -1)
echo "app=$APP"
DEV=$(xcrun simctl list devices available | grep -m1 -E "iPhone" | grep -oE '[0-9A-F]{8}-([0-9A-F]{4}-){3}[0-9A-F]{12}')
echo "device=$DEV"
xcrun simctl boot "$DEV"
xcrun simctl bootstatus "$DEV" -b
xcrun simctl install "$DEV" "$APP"
xcrun simctl launch --console-pty "$DEV" dev.badmintonai.app > smoke-out/ios-console.txt 2>&1 &
sleep 40
xcrun simctl io "$DEV" screenshot smoke-out/ios-1.png
if xcrun simctl spawn "$DEV" launchctl list | grep -q badmintonai; then echo "app đang chạy"; else echo "APP KHÔNG CHẠY"; cat smoke-out/ios-console.txt | tail -50; exit 1; fi
