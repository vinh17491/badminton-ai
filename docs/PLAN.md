# Badminton AI — PLAN

← [[00 Trang chủ]] · [[Quy tắc làm việc]]

Cập nhật: 2026-12-22 · Trạng thái: **app desktop chạy được đầy đủ luồng; Android/iOS build qua CI**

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
| D10 | ~~Build iOS cần Mac thật~~ → thay bởi D15. |
| D11 | **Không server, không VPS, không tốn tiền.** Local-first, ~~đồng bộ P2P trong WiFi~~ (D24), nhật ký sự kiện có chữ ký. Phân tích trên máy (hoặc trạm laptop khi chủ trận chọn gửi). |
| D12 | **Mô hình game:** tài khoản cố định `Tên#TAG`, kết bạn, chủ trận chỉ mời bạn bè, chỉ người chơi trong trận + bạn bè của họ xem được trận. |
| D13 | ~~Trận xếp hạng tính ELO khi tất cả người chơi xác nhận~~ (D23). Sổ ELO cá nhân dạng chuỗi, **số nguyên, tính tất định**, bộ luật có phiên bản. |
| D14 | Hai chế độ: **Quay tự động** / **Tự bấm điểm** (thêm video sau được). Không gì tự phân tích. Bảng tin có nhãn trạng thái + nút icon + nhấn giữ 0.5 giây để thả cảm xúc. |
| D15 | **iOS không tốn tiền:** build IPA chưa ký trên GitHub Actions (macOS, repo công khai), chủ dự án tự ký & cài bằng Sideloadly/AltStore với Apple ID miễn phí (ký lại mỗi 7 ngày). Android: APK ký khoá tạm trong CI. |
| D16 | **Đồng bộ:** tìm máy bằng UDP broadcast (cổng 47474) + nhập IP:cổng thủ công; truyền bằng TCP + mã hoá Noise (NN, ChaCha20-Poly1305), xác thực bằng chữ ký thiết bị trên mã băm bắt tay. Thay cho ứng viên mDNS + QUIC/iroh (nhẹ hơn, ít phụ thuộc). |
| D17 | **Phân tích trên desktop chạy CLI `badminton` ở tiến trình riêng** (model chỉ nạp khi bấm; tắt tiến trình = giải phóng). Điện thoại chưa có phân tích (bước F) → dùng laptop làm trạm phân tích bằng cùng tài khoản. |
| D18 | **Nhóm tài khoản tạo sẵn, đăng nhập bằng tên + mật khẩu** (theo yêu cầu chủ dự án, để dễ test), chạy song song với tạo mới/12 từ. Vẫn không server: tên + mật khẩu → Argon2id → 12 từ. Hồ sơ, bạn bè, admin nằm trong gói mã hoá đóng kèm app. **Admin chỉ là vai trò hiển thị**, không vượt quyền chủ trận và không sửa ELO (giữ A6, A8). Chi tiết: [[LOCAL_FIRST]] 10.1. |
| D19 | **Bản web (PWA) cho điện thoại**, vì iPhone không cài app miễn phí được nếu không có máy tính (chủ dự án: "có vài người chỉ có mỗi điện thoại"). Cùng code Rust biên dịch sang WebAssembly, đặt trên GitHub Pages (chỉ chứa app tĩnh, **không nhận dữ liệu người chơi** → vẫn đúng luật không server). Dữ liệu ở IndexedDB. Đồng bộ bằng WebRTC nối thẳng, ghép đôi bằng 2 lần quét QR, không STUN/TURN. |
| D20 | **Giao diện kiểu client game** (chủ dự án: "đẹp như Valorant / Liên Minh"). ~~Nền mực xanh, vàng cho hành động chính, đội A màu ngọc, đội B màu san hô.~~ (thay bằng D21) Icon, huy hiệu, hạng, sân cầu là **SVG tự vẽ**; không dùng hình hay logo của Riot. Không blur ~~, không ảnh nền~~ (D21), để máy yếu vẫn mượt. Font Saira Condensed (OFL) nhúng sẵn. Tên hạng hiển thị tiếng Việt (Tân Binh → Đại Cao Thủ), tên trong bộ luật ELO v1 giữ nguyên. Thống kê, huy chương, cơ hội thắng tính tại máy từ dữ liệu sẵn có, không thêm sự kiện mới. |
| D21 | **Giao diện sáng kiểu FIFA + thẻ người chơi** (chủ dự án: D20 "quá tối khó thấy khó nhìn"). Nền là ảnh nhà thi đấu phủ màu thảm xanh, khối trắng chữ mực, vàng cho hành động chính, đội A xanh dương, đội B hồng cánh sen. Mỗi người có **ảnh nền vận động viên** (tự đổi được), câu nói, lối đánh, tay thuận. **Vòng chỉ số sáu nhánh**, hai bảng tách rõ: *Thực chiến* tính từ trận đã xác nhận (thiếu dữ liệu thì để trống, giữ A11) và *Tự chấm* (ghi rõ là tự chấm). Ảnh lấy từ Wikimedia Commons có giấy phép dùng lại, luôn kèm nguồn (`apps/app/assets/photos/CREDITS.md` và mục Nguồn ảnh trong app). Không dùng hình của EA/FIFA/Riot. |
| D22 | **Gói sống động** (chủ dự án: "tự động hoá mọi thứ, không hỏi"): thẻ khoe (ảnh trận hoặc thẻ người chơi để gửi Zalo, **chỉ gửi khi người dùng bấm**, luôn ghi nguồn ảnh), âm thanh + rung + đọc điểm (tổng hợp tại máy, không file nhạc; đọc điểm mặc định tắt), màn lên hạng, kình địch và thành tích đối đầu, nhiệm vụ tuần mở khung thẻ, bảng mùa theo tháng. Tất cả suy ra từ trận đã xác nhận, **không thêm sự kiện, không đặt lại ELO** (giữ A8). Mốc tuần/tháng theo giờ Việt Nam. Phần gọi trình duyệt là một file JS nhỏ `fx.js`, mọi phép tính ở Rust. |
| D23 | **Một máy lo hết trận** (chủ dự án: "chỉ cần 1 máy ấn giùm 2 bên", công bằng do người chơi tự quản). Chủ trận chọn người, xếp đội, bấm điểm, lưu là xong: không mời, không tham gia, không xác nhận. ELO tính ngay. Chủ trận sửa hoặc xoá được trong **24 giờ**, sau đó khoá. ELO tính theo thứ tự (giờ lưu, id trận) trên mọi trận đã có, trận về muộn thì tính lại. Thay phần xác nhận của D13. |
| D24 | **Tự đồng bộ qua Internet, không quét mã** (chủ dự án: tự động, miễn phí, không đăng ký). Dùng 4 trạm chuyển tin Nostr công cộng, mọi thứ **mã hoá trước khi gửi**, trạm không đọc được. Dữ liệu gốc vẫn ở máy từng người; trạm mất thì máy nào còn sẽ gửi lại. Không dùng GitHub làm nơi nhận vì phải nhúng khoá ghi vào web công khai, ai cũng lấy được. Chỉ cho nhóm tài khoản tạo sẵn; không gửi ảnh, video. Nối WiFi/QR giữ làm dự phòng. Thay "chỉ trong WiFi" của D11. |
| D25 | **Giao diện cho cả máy tính lẫn điện thoại, có chuyển động** (chủ dự án: "rất trống rỗng", "thiên về mobile"). Máy tính dùng hết chiều ngang, menu ở đầu trang; điện thoại giữ thanh dưới. Đồng bộ chỉ còn **một icon** ở góc phải trên (xanh: xong, vàng: đang gửi, đỏ: chờ mạng), không hiện khối thông báo. Ảnh động là **WebP tự dựng 3D** (`tools/art`), không lấy GIF trên mạng vì bản quyền. Bảng LED chỉ chạy tin có thật. Hiệu ứng chỉ dùng transform/opacity; máy chậm tự chuyển chế độ nhẹ, người dùng tắt hẳn được ở Hồ sơ → Chuyển động. |
| D26 | **Dồn sức cho bản web, tạm dừng Android và iPhone** (chủ dự án: nhiều chức năng chưa hoàn thiện nên chưa phát hành bản cài; web dùng chung cho mọi máy). CI chỉ build Android, iPhone khi bấm chạy tay; bản sửa lỗi sập máy ảo vẫn giữ trong code. Làm lại khi chủ dự án bảo. |
| D27 | **Banner là clip trận đấu thật, chạy lặp** (chủ dự án: muốn video highlight, không phải ảnh tĩnh làm cho động). Repo và web công khai nên chỉ dùng video **có giấy phép cho dùng lại**, không lấy clip từ TikTok, YouTube, Facebook của người khác (A13). Hiện cắt từ một video CC BY 3.0 về Fuzhou China Open 2019, nguồn ghi ở `apps/app/assets/clips/CREDITS.md` và trong Hồ sơ. Người trong clip không nhất thiết là thần tượng của người chơi: app hiện ảnh và tên thần tượng riêng. Máy yếu, chế độ tiết kiệm dữ liệu hoặc tắt Chuyển động thì hiện ảnh. |

## 3. Lộ trình

| Bước | Nội dung | Trạng thái |
|---|---|---|
| 1 | Lõi phân tích di chuyển: hiệu chỉnh sân, người + pose, tracker, chỉ số di chuyển, overlay, minimap | ✅ Xong (trên video mẫu) |
| 1b | Công cụ bấm 4 góc sân `badminton calibrate` | ✅ Xong (chưa thử chuột thật) |
| A0 | ELO số nguyên + tất định + bộ luật v1 (`crates/rating`) | ✅ Xong · 7 test |
| A | Tài khoản 12 từ, khoá thiết bị, kết bạn, nhật ký sự kiện ký số, phòng chờ, xác nhận/tranh chấp/sửa kết quả, sổ ELO chuỗi, quyền xem (`crates/core`) | ✅ Xong · 14 test |
| A2 | Đăng nhập tên + mật khẩu cho nhóm tạo sẵn (`core::group`, D18) | ✅ Xong · 2 test + 1 test cần file mật khẩu |
| A' | Lưu SQLite + ảnh theo nội dung (`crates/store`), đồng bộ LAN có mã hoá + lọc quyền xem (`crates/sync`) | ✅ Xong · 4 test (mô phỏng 4 máy) |
| B | Luật BWF đơn/đôi, hoàn tác, xoay vòng giao cầu đôi, đổi sân (`crates/scoring`) | ✅ Xong · 6 test |
| C | Gợi ý ảnh đáng lưu `badminton suggest` + chọn ảnh + hỏi xoá video + bộ sưu tập | ✅ Chạy trọn trong app với video mẫu |
| C2 | Máy trạng thái chống chạy AI khi quay (`core::activity`) + phân tích ở tiến trình riêng | ✅ Xong · 3 test |
| D | App Dioxus: tạo tài khoản, bạn bè quanh đây, phòng chờ, xếp đội, bấm điểm, quay/nhập tỷ số, xác nhận, ELO, bảng tin + cảm xúc (nhấn giữ 0.5s) + bình luận, xếp hạng, hồ sơ, sổ ELO, phân tích, chọn ảnh | ✅ Desktop chạy thật (2 bản app, 1 máy) |
| E | Android (APK qua CI) | ✅ Build + mở được trên máy ảo Android 13 (CI) · chưa thử máy thật |
| F | Model nhẹ trên điện thoại, đo thời gian và nhiệt độ thật | Chưa |
| G | iOS (IPA chưa ký qua CI + Sideloadly) | ✅ Build + mở được trên iPhone Simulator (CI) · chưa thử iPhone thật |
| G2 | Bản web cho iPhone/Android (https://vinh17491.github.io/badminton-ai/) | ✅ Chạy trọn trên trình duyệt máy tính (đăng nhập, trận xếp hạng, đồng bộ WebRTC, quét QR bằng camera giả, offline) · chưa thử điện thoại thật |
| G3 | Giao diện kiểu game (D20) | ✅ Chạy thật trên trình duyệt máy tính ở cỡ điện thoại · chưa xem trên điện thoại thật |
| G4 | Giao diện sáng, ảnh nền từng người, vòng chỉ số (D21) | ✅ Chạy thật trên trình duyệt máy tính (320 px đến 1280 px) · chưa xem trên điện thoại thật |
| G5 | Thẻ khoe, âm thanh, lên hạng, kình địch, nhiệm vụ tuần, mùa tháng (D22) | ✅ Chạy thật trên trình duyệt máy tính · chưa nghe/gửi thử trên điện thoại thật |
| G6 | Một máy lo hết trận (D23), tự đồng bộ qua Internet (D24) | ✅ Chạy thật 5 máy trên trình duyệt + bản Windows qua trạm thật · chưa thử điện thoại thật |
| G7 | Bố cục máy tính + điện thoại, ảnh động 3D, bảng LED, icon đồng bộ (D25) | ✅ Chạy thật trên trình duyệt (320 đến 1440 px) và bản Windows · chưa xem trên điện thoại thật |
| G8 | Nâng cấp toàn bộ bản web, đồng bộ chắc hơn, tự lên bản mới (phiên 11) | ✅ Chạy thật trên trình duyệt với trạm giả · chưa thử điện thoại thật |
| G9 | Banner clip trận đấu thật, sảnh kiểu sân khấu, lối vào Đơn / Đôi / Trọng tài (D27) | ✅ Chạy thật trên trình duyệt ở cỡ máy tính và điện thoại · chưa xem trên điện thoại thật |
| H | Nối bản web với bản cài (để laptop phân tích video của trận tạo trên web) | Chưa |
| Sau | Quỹ đạo cầu (TrackNetV3), rally, cú đánh, AI gợi ý tỷ số, EXP, huy hiệu, giải đấu, kế hoạch tập luyện, QR kết bạn, mDNS/Bonjour cho iOS | Chưa |

## 4. Trạng thái code (2026-12-22)

**Xong:** 10 crate + app, 130 test pass + 4 test đăng nhập cần file mật khẩu (kiểm thử toàn bộ phiên 3: xem [[Nhật ký phiên]]). Chạy thử thật trên Windows: hai bản app (hai tài khoản) tự thấy nhau qua mạng nội bộ, kết bạn, tạo trận đơn xếp hạng, bấm điểm 21-1 21-0 (đúng luật giao cầu, đổi sân, hoàn tác), cả hai xác nhận → ELO 1200→1220 / 1200→1180, bình luận và lượt thích đồng bộ.

**Hạn chế đã biết:**
- Chưa test video iPhone thật; chưa đo sai số vị trí (mục tiêu < 30cm); đánh đôi chưa test video thật.
- Android/iOS: mở được trên máy ảo, **chưa cài thử trên máy thật**. Nút "Quay" dùng ô chọn file có `capture` (mở camera của hệ điều hành) — chưa kiểm chứng trên WebView Android/iOS.
- iOS chặn broadcast/multicast nếu không có quyền đặc biệt của Apple → trên iPhone có thể không tự thấy nhau; dùng "Kết nối bằng địa chỉ IP" (cần thêm Bonjour sau).
- APK ký bằng khoá tạm mỗi lần build → cài bản mới phải gỡ bản cũ (mất dữ liệu trên máy đó; khôi phục bằng 12 từ + đồng bộ từ bạn bè).
- Bản web: chưa thêm/phân tích video; không đồng bộ được với bản cài; phải quét QR lại mỗi lần tắt màn hình hoặc rời app.
- Bấm 4 góc sân chưa kiểm chứng bằng chuột thật.
- 12 từ khôi phục lưu dạng chữ thường trong SQLite của app (chưa dùng Keychain/Keystore).
- Sửa kết quả SAU khi đã tính ELO (mục 11.2) chưa làm — hiện kết quả bị khoá hẳn.
- Chưa có thu hồi thiết bị trong giao diện (đã có trong lõi).

## 5. Rủi ro
- Model train trên video TV chuyên nghiệp; video điện thoại sân phong trào có thể kém chính xác hơn → cần video thật để đo.
- Phân tích trên điện thoại: thời gian và nhiệt độ **chưa đo**.
- Dioxus chưa có API camera → cần bridge Kotlin/Swift; chưa PoC.
- iOS: không chạy ngầm (chỉ đồng bộ khi mở app); cần Mac để build.
- Không server → không có bảng xếp hạng toàn cầu; nhóm tạo sẵn cập nhật khi mở app có mạng, người ngoài nhóm khi nối thẳng hai máy.

## 6. Lịch sử
- **v0 (2026-12-21, đã bỏ):** server Axum + PostgreSQL + GPU server + upload cloud. Thay bằng local-first (D11).
