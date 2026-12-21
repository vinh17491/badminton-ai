# Hướng dẫn cho Claude — dự án Badminton AI

Trước khi làm bất cứ việc gì trong dự án này:
1. Đọc `docs/00 Trang chủ.md` rồi `docs/Quy tắc làm việc.md` (vault Obsidian ở thư mục `docs/`).
2. Các bất biến trong "Quy tắc làm việc" mục A **không được làm khác đi** khi chưa hỏi chủ dự án.
3. Thiết kế chuẩn: `docs/LOCAL_FIRST.md`. Quyết định và tiến độ: `docs/PLAN.md`. Khi yêu cầu mới mâu thuẫn với tài liệu, dừng lại và hỏi.

Sau mỗi phiên làm việc: cập nhật `docs/Nhật ký phiên.md`, mục "Đang ở đâu" trong `docs/00 Trang chủ.md`, bảng lộ trình trong `docs/PLAN.md`, và `docs/Câu hỏi mở.md` nếu có câu hỏi hoặc rủi ro mới.

Trả lời chủ dự án bằng tiếng Việt.

Lệnh thường dùng:
- `cargo test`
- `cargo build --release -p badminton-cli --features directml`
- Model không có trong git: chạy `scripts/download_models.ps1`.
