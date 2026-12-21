---
tags: [moc]
cập_nhật: 2026-12-21
---
# 🏸 Badminton AI — Trang chủ

> **Đọc trang này trước khi làm bất cứ việc gì.** Mọi người (và Claude) làm việc trên dự án đều bắt đầu từ đây, rồi đọc [[Quy tắc làm việc]].

## Dự án là gì
App cầu lông kiểu game, **không server**: tài khoản cố định `Tên#TAG`, kết bạn, tạo trận như phòng chờ, quay hoặc tự bấm điểm, ELO đơn/đôi để leo hạng, xem lịch sử đấu của bạn bè. Phân tích video chạy **trên máy người dùng, chỉ khi họ bấm**. Giữ ảnh thay cho video. Các máy đồng bộ ngang hàng khi cùng WiFi. Viết bằng **Rust**.

## Bản đồ tài liệu

| Ghi chú | Nội dung | Vai trò |
|---|---|---|
| [[Quy tắc làm việc]] | Những điều **không được làm khác đi** + quy trình cập nhật vault | Luật |
| [[LOCAL_FIRST]] | Thiết kế sản phẩm chi tiết (đồng bộ, tài khoản, ELO, trận, ảnh, bảng tin) | **Nguồn chuẩn duy nhất về thiết kế** |
| [[PLAN]] | Quyết định D1–D14, lộ trình, trạng thái code | Nguồn chuẩn về quyết định và tiến độ |
| [[Kiến trúc code]] | Các crate, lệnh CLI, model, chạy và test thế nào | Bản đồ code |
| [[Nhật ký phiên]] | Mỗi phiên làm việc đã làm gì, theo ngày | Lịch sử |
| [[Câu hỏi mở]] | Điều chưa chốt, rủi ro cần kiểm chứng | Việc treo |
| [[REPOSITORY_RESEARCH]] | Khảo sát repo, license | Tham khảo |

## Đang ở đâu (cập nhật mỗi phiên)
- **Đã xong:** lõi phân tích di chuyển (`badminton analyze`), công cụ bấm 4 góc sân (`badminton calibrate`), ELO bản đầu (còn dùng số thực). 25 test pass.
- **Repo:** https://github.com/vinh17491/badminton-ai (công khai, nhánh `main`). Vault Obsidian = thư mục `docs/`.
- **Bước tiếp theo:** PoC iOS (camera quay 10 giây, build bằng GitHub Actions, bạn tự sideload) → A0 (ELO số nguyên tất định) → A (tài khoản, kết bạn, đồng bộ).
