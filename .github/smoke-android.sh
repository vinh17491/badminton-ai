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
# Tạo tài khoản: chạm ô tên (~38% chiều cao), gõ, ẩn bàn phím, chạm nút (~85%).
SIZE=$(adb shell wm size | grep -oE '[0-9]+x[0-9]+' | tail -1); W=${SIZE%x*}; H=${SIZE#*x}
adb shell input tap $((W/2)) $((H*386/1000)); sleep 2
adb shell input text "Minh"; sleep 2
adb exec-out screencap -p > smoke-out/android-2.png
adb shell input keyevent 111; sleep 2
adb shell input tap $((W/2)) $((H*847/1000)); sleep 6
adb exec-out screencap -p > smoke-out/android-3.png
# Màn hình 12 từ → bấm nút cuối trang để vào app.
adb shell input tap $((W/2)) $((H*74/100)); sleep 4
adb exec-out screencap -p > smoke-out/android-4.png
adb shell run-as dev.badmintonai.app ls -la files 2>&1 | tee smoke-out/files.txt || true
adb logcat -d > smoke-out/logcat.txt
grep -iE "panic|FATAL" smoke-out/logcat.txt | tail -20 || true
PID=$(adb shell pidof dev.badmintonai.app | tr -d '\r'); echo "pid sau khi tạo tài khoản=$PID"
[ -n "$PID" ] || { echo "APP ĐÃ DỪNG"; exit 1; }
exit 0
