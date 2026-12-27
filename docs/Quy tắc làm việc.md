---
tags: [luật]
cập_nhật: 2026-12-27
---
# Quy tắc làm việc

Liên quan: [[00 Trang chủ]] · [[LOCAL_FIRST]] · [[PLAN]]

## A. Bất biến của sản phẩm — KHÔNG được làm khác đi
Muốn đổi một điều trong danh sách này thì **phải hỏi chủ dự án trước**, rồi ghi quyết định mới vào [[PLAN]] (bảng D) và [[Nhật ký phiên]].

1. **Rust** là ngôn ngữ chính cho mọi phần. Chỉ lớp camera dùng bridge Swift/Kotlin mỏng. Không Python trong sản phẩm.
2. **Không server riêng, không VPS, không dịch vụ trả phí, không đăng ký.** Local-first: dữ liệu gốc ở máy người dùng. Tự đồng bộ qua trạm công cộng miễn phí, **luôn mã hoá trước khi gửi**, không gửi ảnh/video (D24, đổi 2026-12-27). Nối thẳng trong WiFi là dự phòng.
3. **Lúc quay không chạy AI.** Model không được nạp khi đang quay. Phải có test chứng minh.
4. **Không gì tự chạy ngầm gây nóng máy:** không tự phân tích, không tự gửi video. Mọi việc nặng chờ người dùng bấm.
5. **Mô hình game:** tài khoản cố định `Tên#TAG`, kết bạn, chủ trận chỉ mời bạn bè, không có tên gõ tự do trong trận.
6. **Của ai người đó quản:** chỉ chủ trận sửa trận/video/ảnh/phân tích của mình. Người khác chỉ xem và thả cảm xúc.
7. **Ai xem được:** người chơi trong trận + bạn bè của họ. Video gốc chỉ chủ trận xem.
8. **ELO:** hai bảng đơn/đôi riêng; **một máy lưu kết quả là tính ngay**, không cần ai xác nhận (D23, đổi 2026-12-27); **số nguyên, tính tất định** theo thứ tự giờ lưu, bộ luật có phiên bản; chủ trận sửa/xoá được trong 24 giờ, sau đó khoá.
9. **Hai chế độ trận:** Quay tự động / Tự bấm điểm (thêm video sau được).
10. **Giữ ảnh thay cho video:** gợi ý ảnh → người dùng chọn → hỏi "xoá video hay chọn tiếp". Mỗi trận một bộ sưu tập riêng.
11. **AI không bịa:** mọi kết luận có độ tin cậy. Không đủ dữ liệu thì ghi "không đủ dữ liệu", không đoán.
12. **Model:** dùng model đã train sẵn, ưu tiên MIT/Apache, **không dùng YOLO/ultralytics (AGPL)**, không dùng code không có license.
13. **Không đăng công khai:** video có bản quyền, video người chơi, model nặng, email/thông tin cá nhân.

## B. Quy trình mỗi phiên làm việc
1. **Trước khi làm:** đọc [[00 Trang chủ]] → [[Quy tắc làm việc]] → phần liên quan trong [[LOCAL_FIRST]] / [[PLAN]].
2. **Khi gặp mâu thuẫn** giữa yêu cầu mới và tài liệu: dừng lại, hỏi chủ dự án. Không tự chọn.
3. **Sau khi làm xong:**
   - Thêm một mục vào [[Nhật ký phiên]] (ngày, đã làm gì, kết quả test, việc còn dở).
   - Cập nhật mục "Đang ở đâu" trong [[00 Trang chủ]] và bảng lộ trình trong [[PLAN]].
   - Quyết định mới → thêm dòng D mới trong [[PLAN]]. Không sửa âm thầm quyết định cũ: gạch đi và ghi bị thay bởi D nào.
   - Câu hỏi hoặc rủi ro mới → [[Câu hỏi mở]].
4. **Mỗi thông tin chỉ ghi ở một chỗ.** Thiết kế ở [[LOCAL_FIRST]], quyết định và tiến độ ở [[PLAN]]. Nơi khác chỉ liên kết tới, không chép lại.
5. **Không đánh dấu "xong"** khi chưa có test hoặc chưa chạy thật. Ghi rõ cái gì chưa kiểm chứng.
