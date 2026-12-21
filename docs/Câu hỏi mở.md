---
tags: [mở]
cập_nhật: 2026-12-21
---
# Câu hỏi mở & rủi ro cần kiểm chứng

Liên quan: [[00 Trang chủ]] · [[PLAN]]

Đánh dấu `[x]` khi đã giải quyết và ghi kết quả + ngày.

## Cần kiểm chứng bằng thực tế
- [ ] Độ chính xác phân tích trên **video iPhone 1080p60** quay sau baseline ở sân phong trào (mục tiêu: sai số vị trí < 30cm, giữ ID ≥ 95% thời gian rally).
- [ ] Đánh đôi trên video thật: hai người cùng nửa sân có bị đổi ID không, đổi bao nhiêu.
- [ ] Phân tích trên điện thoại: bao lâu cho 1 trận, máy nóng tới đâu (model nhẹ YOLOX-tiny + RTMPose-s, 5–10 khung/s).
- [ ] Dioxus + camera trên iOS chạy được không (PoC qua GitHub Actions + sideload).
- [ ] Công cụ `calibrate`: thao tác chuột/phím thật có mượt không.
- [ ] Hạn mức build macOS miễn phí của GitHub Actions hiện tại (repo công khai: được cho là không giới hạn phút).

## Chưa chốt
- [ ] License mã nguồn của repo (đang công khai **không kèm license** = giữ mọi bản quyền; người khác chỉ xem được, không được phép dùng lại).
- [ ] Bạn bè dùng iPhone cài app thế nào lâu dài (sideload ký lại mỗi 7 ngày, hay Apple Developer 99 USD/năm).
- [ ] Có cho chủ trận cấp quyền "thêm video" cho người chơi khác không ([[LOCAL_FIRST]] 11.6).

## Giới hạn đã chấp nhận
- Không có bảng xếp hạng toàn cầu (cần server).
- Không cưỡng chế xoá được dữ liệu trên máy không bao giờ mở lại app.
