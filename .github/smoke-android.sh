#!/usr/bin/env bash
# Chạy trong máy ảo Android: cài app, mở, chụp màn hình, lưu log. Lỗi nếu app không còn chạy.
set -u
mkdir -p smoke-out
# Máy ảo có thể treo giữa chừng: mỗi lệnh tối đa 90 giây, mất máy ảo thì dừng ngay kèm lý do.
adb() { timeout 90 "$(type -P adb)" "$@"; }
alive() {
  [ "$(adb get-state 2>/dev/null | tr -d '\r')" = device ] && return
  echo "MÁY ẢO MẤT KẾT NỐI ở bước: $1"; free -m; pgrep -a qemu | cut -c1-120 || echo "tiến trình máy ảo đã thoát"
  sudo dmesg | grep -iE "oom|killed|segfault|qemu" | tail -8; exit 1
}
adb install -r smoke.apk
adb logcat -c
start() { adb shell am start -n dev.badmintonai.app/dev.dioxus.main.MainActivity; sleep 40; }
start
# Play services của máy ảo đôi khi tự khởi động lại và Android tắt lây app đang dùng font của nó.
# Chỉ đúng lý do đó mới mở lại một lần; app tự sập thì vẫn tính là lỗi.
if [ -z "$(adb shell pidof dev.badmintonai.app | tr -d '\r')" ] &&
   adb logcat -d | grep -q "Killing .*dev.badmintonai.app.*depends on provider com.google.android.gms"; then
  echo "Máy ảo tắt app vì Play services khởi động lại, mở lại một lần"; start
fi
adb exec-out screencap -p > smoke-out/android-1.png
adb logcat -d > smoke-out/logcat.txt
PID=$(adb shell pidof dev.badmintonai.app | tr -d '\r')
echo "pid=$PID"
if [ -z "$PID" ]; then
  echo "APP KHÔNG CHẠY"; grep -iE "FATAL|panic|AndroidRuntime|rust" smoke-out/logcat.txt | tail -60; exit 1
fi
# Tạo tài khoản: chạm ô tên (~81% chiều cao), gõ, ẩn bàn phím, cuộn cuối trang, chạm nút (~74%).
SIZE=$(adb shell wm size | grep -oE '[0-9]+x[0-9]+' | tail -1); W=${SIZE%x*}; H=${SIZE#*x}
adb shell input tap $((W/2)) $((H*808/1000)); sleep 2
adb shell input text "Minh"; sleep 2
adb exec-out screencap -p > smoke-out/android-2.png
adb shell input keyevent 111; sleep 2
for _ in 1 2; do adb shell input swipe $((W/2)) $((H*7/10)) $((W/2)) $((H*2/10)) 300; sleep 1; done
adb shell input tap $((W/2)) $((H*742/1000)); sleep 6
adb exec-out screencap -p > smoke-out/android-3.png
# Màn hình 12 từ → bấm nút cuối trang để vào app.
adb shell input tap $((W/2)) $((H*760/1000)); sleep 4
alive "vào sảnh"
adb exec-out screencap -p > smoke-out/android-4.png
adb shell run-as dev.badmintonai.app ls -la files 2>&1 | tee smoke-out/files.txt || true
adb logcat -d > smoke-out/logcat.txt
grep -iE "panic|FATAL" smoke-out/logcat.txt | tail -20 || true
PID=$(adb shell pidof dev.badmintonai.app | tr -d '\r'); echo "pid sau khi tạo tài khoản=$PID"
[ -n "$PID" ] || { echo "APP ĐÃ DỪNG"; exit 1; }
# Mở lại với chuyển động bật (máy ảo tắt sẵn nên app chạy ở chế độ tĩnh), xem sảnh có trụ được không.
adb shell settings put global animator_duration_scale 1.0; adb shell am force-stop dev.badmintonai.app; sleep 2; start
alive "sảnh có chuyển động"
adb exec-out screencap -p > smoke-out/android-5.png
adb shell dumpsys meminfo dev.badmintonai.app | grep -E "TOTAL PSS|Graphics" | tee smoke-out/mem.txt
adb logcat -d > smoke-out/logcat-2.txt
[ -n "$(adb shell pidof dev.badmintonai.app | tr -d '\r')" ] || { echo "APP DỪNG KHI CÓ CHUYỂN ĐỘNG"; grep -iE "FATAL|panic|lowmemory|Killing" smoke-out/logcat-2.txt | tail -20; exit 1; }
exit 0
