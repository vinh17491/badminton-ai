#!/usr/bin/env bash
# Chạy trong máy ảo Android: cài app, mở, chụp màn hình, lưu log. Lỗi nếu app không còn chạy.
set -u
mkdir -p smoke-out
adb install -r smoke.apk
adb logcat -c
adb shell am start -n dev.badmintonai.app/dev.dioxus.main.MainActivity
sleep 40
adb exec-out screencap -p > smoke-out/android-1.png
adb logcat -d > smoke-out/logcat.txt
PID=$(adb shell pidof dev.badmintonai.app | tr -d '\r')
echo "pid=$PID"
if [ -z "$PID" ]; then
  echo "APP KHÔNG CHẠY"; grep -iE "FATAL|panic|AndroidRuntime|rust" smoke-out/logcat.txt | tail -60; exit 1
fi
# Gõ thử tên và bấm Tạo tài khoản (toạ độ tương đối theo màn hình).
SIZE=$(adb shell wm size | grep -oE '[0-9]+x[0-9]+' | tail -1); W=${SIZE%x*}; H=${SIZE#*x}
adb shell input tap $((W/2)) $((H*30/100)); sleep 2
adb shell input text "Minh"; sleep 2
adb exec-out screencap -p > smoke-out/android-2.png
adb logcat -d > smoke-out/logcat.txt
grep -iE "panic|FATAL" smoke-out/logcat.txt | tail -20 || true
exit 0
