---
tags: [mở]
cập_nhật: 2026-12-28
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

- [ ] **Bản web trên iPhone thật:** thêm vào MH chính, camera quét QR, hai máy nối được qua WiFi (một số router chặn máy nói chuyện với nhau), dữ liệu còn nguyên sau nhiều ngày.
- [ ] **Giao diện mới trên máy thật:** độ mượt trên điện thoại yếu, chữ và vùng chạm trên iPhone có tai thỏ.
- [x] APK/IPA mở được trên máy ảo (CI). - [ ] Trên điện thoại thật; WebView có mở camera/chọn video qua `<input type=file capture>` không.
- [ ] Android: multicast lock đã thêm — kiểm chứng hai điện thoại Android tự thấy nhau.
- [ ] Phân tích video dài (cả trận 40 phút ≈ 40+ phút GPU, CPU lâu hơn nhiều) — cần cho chọn đoạn hoặc chạy tiếp sau khi tắt.
- [ ] iPhone: UDP broadcast bị iOS chặn (cần quyền multicast của Apple) → cần Bonjour (NWBrowser) hoặc dùng nhập IP.
- [ ] Khoá ký Android cố định: lưu trong GitHub Secrets (chủ dự án cần tự đặt hoặc cho phép) để cài bản mới không phải gỡ bản cũ.

- [ ] **Mật khẩu nhóm rất dễ đoán** mà gói tài khoản nằm trong repo công khai: ai đoán ra thì đọc và ghi được dữ liệu đồng bộ của nhóm. Nên đổi trước khi chơi thật (đổi = tài khoản mới, ELO về đầu).
- [ ] **Giao diện D25 trên điện thoại thật:** có mượt không, có nóng máy hay tốn pin không, chế độ nhẹ có tự bật đúng lúc không. Ảnh động thêm khoảng 2,8 MB cho lần tải đầu của bản web.
- [ ] **Trạm chuyển tin chặn tạm** (phiên 11 đã cho gửi thưa và nghỉ dài dần, mới thử với trạm giả): khi thử nhiều máy liên tục từ một mạng, `relay.damus.io` chặn vì gửi quá nhanh; các trạm còn lại vẫn chạy. Cần xem nhóm 9 người chung một WiFi có gặp không.
- [ ] **Tự đồng bộ trên điện thoại thật (D24):** nối lại sau khi khoá màn hình, dùng 4G, nhà mạng có chặn trạm nào không. Trạm công cộng có thể đổi luật hoặc đóng: theo dõi mục Đồng bộ trong Hồ sơ.
- [ ] **Gói sống động trên máy thật (D22):** iPhone có mở bảng chia sẻ sang Zalo không, có giọng đọc tiếng Việt không, có kêu khi gạt im lặng không (iOS thường tắt tiếng web); rung không chạy trên Safari. Bản cài (WebView) có thể không có bảng chia sẻ → lưu ảnh hoặc nhấn giữ ảnh.

## Chưa chốt
- [ ] **Clip banner (D27):** giấy phép CC BY chỉ nói về bản quyền video, không cho quyền dùng hình ảnh vận động viên và logo nhà tài trợ trên sân để kinh doanh. **Trước khi thu phí phải thay hoặc xin phép**, như ảnh ở D21.
- [ ] Chưa có video được phép dùng lại của Lin Dan, Lee Chong Wei, Axelsen, Shida, Yamaguchi, Tiến Minh; banner của họ đang dùng pha đấu của người khác. Nhóm tự quay video của mình thì thay được ngay.
- [ ] **Ảnh vận động viên (D21):** giấy phép Creative Commons chỉ nói về bản quyền ảnh, không cho quyền dùng hình ảnh cá nhân để kinh doanh. App đang miễn phí và ghi rõ không được bảo trợ; **trước khi thu phí phải thay hoặc xin phép**. Riêng ảnh Nguyễn Tiến Minh do một cửa hàng đăng lên Commons, nguồn gốc chưa chắc chắn → nên thay khi có ảnh khác.
- [ ] Admin có cần quyền thật không (ví dụ khoá thành viên, sửa trận)? Hiện chỉ là huy hiệu; cho quyền sửa trận/ELO là đổi luật A6, A8.
- [ ] Trước khi dùng thật: đổi mật khẩu chung thành mật khẩu riêng từng người (sẽ ra tài khoản mới).
- [ ] License mã nguồn của repo (đang công khai **không kèm license** = giữ mọi bản quyền; người khác chỉ xem được, không được phép dùng lại).
- [ ] Bạn bè dùng iPhone cài app thế nào lâu dài (sideload ký lại mỗi 7 ngày, hay Apple Developer 99 USD/năm).
- [ ] Có cho chủ trận cấp quyền "thêm video" cho người chơi khác không ([[LOCAL_FIRST]] 11.6).

## Giới hạn đã chấp nhận
- Không có bảng xếp hạng toàn cầu (cần server).
- Không cưỡng chế xoá được dữ liệu trên máy không bao giờ mở lại app.
