# Badminton AI — PLAN

← [[00 Trang chủ]] · [[Quy tắc làm việc]]

Cập nhật: 2026-12-21 · Trạng thái: **đã chốt hướng, đã rà soát mâu thuẫn**

## 1. Sản phẩm trong một câu
App cầu lông kiểu game, **không server**: tài khoản cố định, kết bạn, tạo trận như phòng chờ, quay hoặc tự bấm điểm, ELO đơn/đôi leo hạng, xem lịch sử đấu của bạn bè. Phân tích video (di chuyển → cầu → cú đánh) chạy **trên máy người dùng, chỉ khi họ bấm**. Giữ ảnh thay cho video. Các máy đồng bộ ngang hàng khi cùng WiFi.

**Thiết kế chi tiết:** [LOCAL_FIRST.md](LOCAL_FIRST.md). Đó là tài liệu chính; tài liệu này chỉ tóm tắt quyết định và trạng thái.

## 2. Quyết định đã chốt

| # | Quyết định |
|---|---|
| D1 | Làm lõi phân tích video trước (Rust, test trên PC), app sau. |
| D2 | Quay mặc định **1080p60**. Có iPhone và Android. Mục tiêu cả hai nền tảng. |
| D3 | Camera đặt **sau baseline**. Hỗ trợ **đơn và đôi**. |
| D4 | **Không train lại**: dùng model đã train sẵn (YOLOX, RTMPose, TrackNetV3). Chỉ fine-tune nếu đo thấy chưa đạt trên video sân phong trào. |
| D5 | Chưa thu phí. Ưu tiên model license MIT/Apache, tránh YOLO AGPL. |
| D6 | **ELO**, hai bảng riêng **đơn / đôi**. Đôi: rating cá nhân, đội = trung bình 2 người. |
| D7 | Phân tích ưu tiên **di chuyển trước**, rồi quỹ đạo cầu, rally, cú đánh. |
| D8 | Chỉ clone nông 3 repo cần thiết vào `research/`. |
| D9 | **Rust cho toàn bộ** (lõi, nghiệp vụ, đồng bộ, UI Dioxus). Chỉ camera dùng bridge Swift/Kotlin mỏng. ~~AI không chạy trên điện thoại~~ → thay bởi D11. |
| D10 | Build iOS cần **macOS + Xcode** (Mac thật hoặc runner macOS). Làm Android/desktop trước. |
| D11 | **Không server, không VPS, không tốn tiền.** Local-first, đồng bộ P2P trong WiFi, nhật ký sự kiện có chữ ký. Phân tích trên máy (hoặc trạm laptop khi chủ trận chọn gửi). |
| D12 | **Mô hình game:** tài khoản cố định `Tên#TAG`, kết bạn, chủ trận chỉ mời bạn bè, chỉ người chơi trong trận + bạn bè của họ xem được trận. |
| D13 | Trận xếp hạng tính ELO khi **tất cả người chơi xác nhận**. Sổ ELO cá nhân dạng chuỗi, **số nguyên, tính tất định**, bộ luật có phiên bản. |
| D14 | Hai chế độ: **Quay tự động** / **Tự bấm điểm** (thêm video sau được). Không gì tự phân tích. Bảng tin có nhãn trạng thái + nút icon + nhấn giữ 0.5 giây để thả cảm xúc. |

## 3. Lộ trình

| Bước | Nội dung | Trạng thái |
|---|---|---|
| 1 | Lõi phân tích di chuyển: hiệu chỉnh sân, người + pose, tracker, chỉ số di chuyển, overlay, minimap | ✅ Xong (trên video mẫu) |
| 1b | Công cụ bấm 4 góc sân `badminton calibrate` | ✅ Xong (chưa thử chuột thật) |
| **A0** | ELO số nguyên + tất định + bộ luật có phiên bản | ⏭ Tiếp theo |
| **A** | Tài khoản, kết bạn, nhật ký sự kiện, phòng chờ, xác nhận/tranh chấp, sổ ELO chuỗi, quyền xem, đồng bộ LAN giả lập 2–4 máy | Chưa |
| B | Luật BWF + bấm điểm | Chưa |
| C | Ảnh gợi ý + bộ sưu tập (`badminton highlights`) | Chưa |
| C2 | Cách ly AI khi quay + test | Chưa |
| D | App desktop Dioxus (laptop): bảng tin, trận, bấm điểm, rank, phân tích, chọn ảnh, trạm phân tích | Chưa |
| E | App Android + camera bridge, đồng bộ với laptop | Chưa |
| F | Model nhẹ trên điện thoại, đo thời gian và nhiệt độ thật | Chưa |
| G | iOS (cần Mac) | Chưa |
| Sau | Quỹ đạo cầu (TrackNetV3), rally, cú đánh, AI gợi ý tỷ số, EXP, huy hiệu, giải đấu, kế hoạch tập luyện | Chưa |

## 4. Trạng thái code (2026-12-21)

**Xong:**
- Rust 1.100.1 + VS Build Tools. Workspace 6 crate, **25 test pass**.
- Model YOLOX-m + RTMPose-m (Apache-2.0, ONNX, 149MB) trong `models/`.
- `badminton calibrate`: cửa sổ bấm 4 góc, kính lúp, xem trước vạch sân, lưu `<video>.court.json`.
- `badminton analyze`: video → người + pose → điểm chân → toạ độ sân → tracker → di chuyển. Xuất `overlay.mp4`, `movement.json`, `tracks.csv`. GPU DirectML 14.3 khung/s.

**Hạn chế đã biết:**
- Chưa test video iPhone thật; chưa đo sai số vị trí (mục tiêu < 30cm); đánh đôi chưa test video thật.
- Crate `rating` hiện dùng số thực → **phải đổi** sang số nguyên tất định (bước A0) trước khi dùng cho đồng bộ.
- Tiền xử lý ảnh chạy 1 luồng CPU, còn tối ưu được.
- Chưa có git.

## 5. Rủi ro
- Model train trên video TV chuyên nghiệp; video điện thoại sân phong trào có thể kém chính xác hơn → cần video thật để đo.
- Phân tích trên điện thoại: thời gian và nhiệt độ **chưa đo**.
- Dioxus chưa có API camera → cần bridge Kotlin/Swift; chưa PoC.
- iOS: không chạy ngầm (chỉ đồng bộ khi mở app); cần Mac để build.
- Không server → không có bảng xếp hạng toàn cầu; dữ liệu cập nhật khi gặp nhau cùng WiFi.

## 6. Lịch sử
- **v0 (2026-12-21, đã bỏ):** server Axum + PostgreSQL + GPU server + upload cloud. Thay bằng local-first (D11).
