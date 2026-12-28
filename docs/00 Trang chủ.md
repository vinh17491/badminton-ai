---
tags: [moc]
cập_nhật: 2026-12-28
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
| [[PLAN]] | Quyết định D1–D26, lộ trình, trạng thái code | Nguồn chuẩn về quyết định và tiến độ |
| [[Kiến trúc code]] | Các crate, lệnh CLI, model, chạy và test thế nào | Bản đồ code |
| [[Nhật ký phiên]] | Mỗi phiên làm việc đã làm gì, theo ngày | Lịch sử |
| [[Câu hỏi mở]] | Điều chưa chốt, rủi ro cần kiểm chứng | Việc treo |
| [[REPOSITORY_RESEARCH]] | Khảo sát repo, license | Tham khảo |

## Đang ở đâu (cập nhật mỗi phiên)
- **Đã xong (2026-12-22):** app Dioxus đầy đủ luồng chính (tài khoản 12 từ, bạn bè qua WiFi, phòng chờ, bấm điểm BWF, xác nhận/tranh chấp, ELO số nguyên, bảng tin + cảm xúc + bình luận, xếp hạng, video, phân tích, chọn ảnh, xoá video). Kiểm thử toàn bộ (phiên 3): sửa 9 lỗi; khôi phục 12 từ, trạm phân tích, chọn ảnh, xoá video chạy thật; app mở được trên máy ảo Android + iPhone Simulator. 58 test pass. Có nhóm tài khoản tạo sẵn, đăng nhập bằng tên + mật khẩu (phiên 4).
- **Repo:** https://github.com/vinh17491/badminton-ai (công khai). CI build APK Android, IPA iOS chưa ký, zip Windows → Release `latest-build`.
- **Bản web cho điện thoại (phiên 5):** https://vinh17491.github.io/badminton-ai/ — không cần cài, không cần laptop. Xem [[Cài trên iPhone]].
- **Ưu tiên hiện tại (D26): bản web.** Android và iPhone tạm dừng, chưa phát hành.
- **Banner clip trận đấu thật (phiên 12, D27):** sảnh mở ra bằng clip phủ màn hình; thẻ, phòng đấu, đối đầu, xếp hạng, hồ sơ đều có clip chạy. Cắt bằng `tools/clip/highlight.py`.
- **Nâng cấp toàn bộ bản web (phiên 11):** bảng điểm trọn màn, sảnh và hồ sơ nhiều số liệu hơn, tự lên bản mới, đồng bộ chắc hơn.
- **Giao diện mới cho máy tính và điện thoại (phiên 10, D25):** menu trên và lưới nhiều cột ở máy tính, ảnh động 3D, bảng LED, hiệu ứng, icon đồng bộ thay khối thông báo.
- **Một máy lo hết trận + tự đồng bộ qua Internet (phiên 9, D23, D24):** không quét mã, không bấm đồng ý. Chi tiết: [[LOCAL_FIRST]] mục 12.
- **Gói sống động (phiên 8, D22):** thẻ khoe Zalo, âm thanh và đọc điểm, màn lên hạng, kình địch, nhiệm vụ tuần, mùa tháng.
- **Giao diện sáng + thẻ người chơi (phiên 7, D21):** ảnh nền vận động viên cho từng người, vòng chỉ số sáu nhánh, nền nhà thi đấu.
- **Giao diện kiểu game (phiên 6, D20):** sảnh, màn đối đầu, bảng điểm lớn, bục xếp hạng, huy chương, biểu đồ ELO và diễn biến trận.
- **Bước tiếp theo:** thử bản web trên iPhone thật (quét QR, nối hai máy); nối bản web với laptop để phân tích video; quay video iPhone thật để đo độ chính xác; Bonjour cho iOS; model nhẹ chạy trên điện thoại (F).
