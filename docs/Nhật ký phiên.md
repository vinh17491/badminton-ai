---
tags: [nhật-ký]
---
# Nhật ký phiên

Liên quan: [[00 Trang chủ]] · [[Quy tắc làm việc]]

Mỗi phiên thêm một mục **ở trên cùng**: ngày · đã làm · kết quả test · còn dở.

---

## 2026-12-28 — Phiên 12 (banner clip trận đấu thật)
**Đã làm**
- D27: 11 clip banner cắt từ cảnh giải Fuzhou China Open 2019 (CC BY 3.0), khung cắt bám theo tay vợt, mỗi clip 7 đến 10 giây, ba cỡ. Công cụ: `tools/clip/highlight.py`.
- Sảnh mở đầu bằng sân khấu phủ màn hình: clip, tên, hạng, ELO, nút Vào trận. Thêm ba lối vào Đánh đơn, Đánh đôi, Làm trọng tài, bấm là mở sẵn đúng kiểu trận.
- Clip chạy ở: đăng nhập, lập trận, phòng chờ, đối đầu, bạn bè, cặp ăn ý, kình địch, bục xếp hạng, hồ sơ. Lịch sử đấu và dòng danh sách nhỏ vẫn là ảnh.
- Chỉ phát ô đang hiện, tối đa 9 clip ở máy tính, 4 ở điện thoại. Cuộn mà giật thì tự còn một clip, vẫn giật thì sang chế độ nhẹ. Clip chỉ lưu vào máy khi đã xem.
- `web/build.sh` kiểm tra cú pháp `fx.js`, `relay.js` trước khi build.

**Test:** 130 pass, 4 bỏ qua. Trình duyệt, nhóm giả và trạm giả: 320, 390, 844 nằm ngang, 1440 px; trận đơn và đôi; đồng bộ, mất mạng, sửa, xoá; mất file clip; tắt Chuyển động; không lỗi console, không tràn ngang. Cuộn sảnh: máy thường 60 đến 81 hình/giây; giả lập CPU chậm 6 lần lúc đầu 10, tự chỉnh xong 48.

**Lỗi tìm ra khi thử:** trùng tên biến trong `fx.js` làm app sập lúc mở; lớp tối che hạng và ELO; trùng tên lớp CSS `.way`; clip làm máy yếu cuộn giật. Đã sửa.

**Còn dở / chưa kiểm chứng**
- Điện thoại thật, nhất là clip tự phát trên iPhone khi bật Tiết kiệm pin (dự kiến hiện ảnh).
- Chưa có video dùng lại được của phần lớn thần tượng trong nhóm.

---

## 2026-12-28 — Phiên 11 (nâng cấp toàn bộ bản web, tạm dừng Android và iPhone)
**Đã làm**
- D26: dồn sức cho web. CI chỉ build Android và iPhone khi bấm chạy tay.
- Trận đấu: phòng chờ mới, bảng điểm trọn một màn ở mọi cỡ kể cả điện thoại nằm ngang, phím tắt, đổi bên, chuỗi điểm từng ván, khoảnh khắc trận đấu.
- Sảnh, bạn bè, lập trận, xếp hạng, hồ sơ: thêm bảng gặp từng người, cặp ăn ý, kèo cân nhất, cách hạng trên bao nhiêu điểm, kệ khung thẻ.
- Khung app: hiện hình trước rồi mới tải ảnh; tự lên bản mới khi an toàn, không đổi giữa lúc bấm điểm hay đang gõ; đi được bằng bàn phím.
- Đồng bộ: chỉ một máy gửi thay vì cả nhóm, bị trạm cấm thì nghỉ dài dần, đồng hồ sai vẫn gửi được, máy hết chỗ thì giữ lại thử tiếp, người lạ cùng WiFi không bịa được trận giữa hai người bạn của mình.
- Phân tích video (bản laptop): chạy tiếp từ mốc khi tắt giữa chừng, sửa lỗi video dọc và lẫn người ngoài sân.
- Máy ảo Android sập ở sảnh: do gradient từ ba đoạn màu. Có quy tắc ở đầu `style.css` và test chặn.

**Test:** 130 pass, 4 bỏ qua (cần file mật khẩu hoặc đo tay). Trên trình duyệt, nhóm giả và trạm giả: 320, 390, 844 nằm ngang, 1440 px; trận đơn và đôi; 5 máy đồng bộ; mất mạng, sửa, xoá trận; lên bản mới từ bản cũ 20/20; không lỗi console, không tràn ngang.

**Còn dở / chưa kiểm chứng**
- Điện thoại thật; trạm thật với bản đồng bộ mới.
- Phân tích video gộp vào nhưng phiên này chưa chạy lại với video thật; bản Windows chưa mở xem lại.
- Bản sửa sập máy ảo chưa chạy lại trên bản đã gộp (Android tạm dừng).

---

## 2026-12-27 — Phiên 10 (giao diện máy tính + điện thoại, chuyển động)
**Đã làm**
- D25: bỏ khối "Tự đồng bộ đang bật", thay bằng icon ở góc phải trên; bấm vào thì gửi lại và báo tình trạng.
- Máy tính: menu đầu trang, sảnh ba cột, bạn bè và chọn người dạng thẻ, xếp hạng hai cột, hồ sơ ba cột, bảng điểm lớn, màn đăng nhập chia đôi. Điện thoại giữ thanh dưới.
- 12 ảnh động 3D tự dựng: sân có pha cầu, quả cầu, cúp, 9 huy hiệu hạng. Bảng LED chạy kết quả thật.
- Hiệu ứng: số đếm lên, thẻ nghiêng theo chuột, hai đội lao vào màn đối đầu, cầu bay khi ghi điểm, bục trồi lên, đèn quét.
- Máy chậm (giả lập CPU yếu 6 lần): cuộn sảnh từ khoảng 13 lên 43 hình/giây nhờ chế độ nhẹ tự bật.

**Test:** 73 pass. Đánh thử trận đơn và đôi ở 320, 390, 1024, 1440 px; 5 máy khớp ELO qua trạm thật; mất mạng, sửa tỷ số, xoá trận đều khớp; không lỗi console, không tràn ngang. Bản Windows mở đúng giao diện mới.

**Còn dở / chưa kiểm chứng**
- Chưa xem trên iPhone hay Android thật.

---

## 2026-12-27 — Phiên 9 (một máy lo hết trận, tự đồng bộ)
**Đã làm**
- D23: bỏ mời/tham gia/xác nhận, lưu là tính ELO, chủ trận sửa hoặc xoá trong 24 giờ, chặn người lạ ghi tên mình vào trận.
- D24: tự đồng bộ qua 4 trạm Nostr, mã hoá đầu cuối, tự gửi bù, chạy chung một đường cho web và bản cài.
- Kiểm chữ ký một lần cho mỗi sự kiện để dựng trạng thái nhanh hơn.

**Test:** 72 pass. Dùng một nhóm giả riêng trên trạm thật: trận đôi 4 máy chỉ bấm trên một máy, 3 máy kia nhận sau khoảng 1 giây; máy đăng nhập sau tự có lịch sử; hai máy mất mạng cùng lưu trận rồi có mạng lại, sửa tỷ số, xoá trận: ELO khớp trên mọi máy. Bản Windows nhận đủ dữ liệu. 9 tài khoản thật đăng nhập được, dữ liệu tạo bằng gói cũ nâng cấp được.

**Lỗi tìm ra khi thử:** mỗi lần đổi màn lại chạy thêm một bản đồng bộ → đã sửa.

**Chưa kiểm chứng**
- Điện thoại thật.

---

## 2026-12-27 — Phiên 8 (gói sống động)
**Đã làm**
- D22: thẻ khoe trận và thẻ khoe người chơi, âm thanh + rung + đọc điểm, màn nhận/lên hạng, ô kình địch, thành tích đối đầu ở hồ sơ bạn và trước trận, nhiệm vụ tuần (3 nhiệm vụ đổi luân phiên, xong 1 tuần mở khung vàng, 4 tuần khung hoàng gia), bảng mùa tháng.

**Test:** 66 pass. Chạy thật bằng Edge: 10 trận đơn hai máy (nhận hạng Bạc, màn lên hạng hiện một lần), trận đôi bốn máy, xuất ảnh khoe cho cả đơn lẫn đôi; không lỗi console.

**Chưa kiểm chứng**
- Điện thoại thật: tiếng, rung, giọng đọc, gửi ảnh sang Zalo.

---

## 2026-12-27 — Phiên 7 (giao diện sáng, thẻ người chơi)
**Đã làm**
- D21: bỏ nền tối. Nền nhà thi đấu, khối trắng, ảnh nền vận động viên cho từng người ở sảnh, hồ sơ, phòng chờ, màn đối đầu, bục xếp hạng và danh sách. Máy tính hiện hai cột.
- Vòng chỉ số sáu nhánh: Thực chiến (Ghi điểm, Phòng thủ, Giao cầu, Bản lĩnh, Bền bỉ, Phong độ) và Tự chấm (Đập cầu, Phòng thủ, Trên lưới, Tốc độ, Thể lực, Chiến thuật). Xem hồ sơ bạn thì chồng thêm chỉ số của mình.
- Người chơi tự đổi ảnh nền, câu nói, lối đánh, tay thuận.
- Mở rộng gói nhóm test thêm 2 người mà không ai mất tài khoản; máy đã đăng nhập tự nhận.

**Test:** 61 pass. Đăng nhập đủ 9 tài khoản; máy tạo bằng gói cũ mở bản mới vẫn đúng tài khoản và có đủ người. Chạy thật bằng Edge: trận đơn hai máy, trận đôi bốn máy, lưu thẻ và máy bạn nhìn thấy; không lỗi console, không tràn ngang từ 320 px, tương phản chữ trên nền phẳng đạt 4.5:1.

**Chưa kiểm chứng**
- Điện thoại thật; độ mượt trên máy yếu; màn quay video và chọn ảnh sau phân tích (chỉ đổi màu).

---

## 2026-12-23 — Phiên 6 (giao diện kiểu game)
**Đã làm**
- D20: làm lại toàn bộ giao diện. Thêm trang hồ sơ bạn bè, tỉ lệ thắng, chuỗi trận, 8 huy chương, biểu đồ ELO, diễn biến trận theo từng pha, cơ hội thắng theo ELO, sơ đồ ô giao cầu, báo điểm quyết định.
- Đổi mật khẩu chung của nhóm test (D18) theo yêu cầu, tạo lại `group.json`: 7 tài khoản mới, ELO về mặc định. Cả 7 đăng nhập được qua test `group_login`. Máy đang giữ tài khoản cũ phải xoá dữ liệu app rồi đăng nhập lại.
- Khi trọng tài bấm điểm, bảng điểm nằm trên cùng. Nút huỷ kết bạn chuyển vào hồ sơ bạn bè và hỏi lại trước khi huỷ.

**Test:** 58 pass. Chạy thật bằng Edge với kho dữ liệu riêng: 12 trận đơn xếp hạng qua hai máy (lên hạng Bạc sau 10 trận), **trận đôi 4 máy lần đầu chạy trọn** (+20/+20/−20/−20), không lỗi console, không tràn ngang ở 320, 360 và 390 px.

**Chưa kiểm chứng**
- Điện thoại thật; màn quay video và chọn ảnh sau phân tích (chỉ đổi màu, chưa chạy lại).

---

## 2026-12-22 — Phiên 5 (bản web cho điện thoại)
**Đã làm**
- D19: bản web chạy trên iPhone/Android không cần cài, tự đăng lên GitHub Pages qua CI. Tách `store` và `sync` thành phần chung + native/web. Ghép đôi bằng QR, đồng bộ WebRTC.
- Lỗi gặp khi chạy thử và đã sửa: ghi từng mục riêng nên tắt nhanh là mất dữ liệu (gộp một giao dịch); thư viện quét QR đầu tiên trượt khi mã nghiêng (đổi rqrr → rxing); app sập khi quét QR và khi mở tab Tôi (gọi đồng hồ/thư mục mà trình duyệt không có).

**Test:** 58 pass (thêm test phiên giữ mở hai chiều). Chạy thật trong trình duyệt với hai kho dữ liệu riêng: đăng nhập (sai/đúng mật khẩu), tạo trận → tham gia → bấm điểm 21-5 21-0 → hai bên xác nhận → 1220/1180, quét QR nghiêng 7–23° (camera giả), mở khi mất mạng, nhấn giữ chọn cảm xúc.

**Chưa kiểm chứng**
- iPhone/Android thật: camera, nối WiFi giữa hai máy, giữ dữ liệu lâu ngày.

---

## 2026-12-22 — Phiên 4 (nhóm tài khoản tạo sẵn)
**Đã làm**
- Quyết định D18: đăng nhập tên + mật khẩu cho nhóm tạo sẵn (`core::group`, tab "Đăng nhập", huy hiệu Admin). 7 tài khoản, 1 admin, tất cả là bạn của nhau.

**Test:** 57 pass. Test đăng nhập `group_login` (cần file mật khẩu) chạy riêng cho từng tài khoản: 7/7 pass, gồm cả sai mật khẩu bị từ chối. Chạy app thật hai tài khoản: đủ 6 bạn, thấy nhau, lời mời vào trận tới máy kia.

**Chưa kiểm chứng**
- Gõ mật khẩu và bấm "Vào app" bằng tay trong giao diện (công cụ tự động không được gõ vào ô mật khẩu). Đăng nhập trên điện thoại.

---

## 2026-12-22 — Phiên 3 (kiểm thử toàn bộ, sửa lỗi)
**Đã kiểm chứng (chạy thật)**
- 55 test tự động pass (trước ghi 60 là đếm sai; thêm test trận đôi xếp hạng + test đọc movement.json).
- Bản Windows tải từ Release: mở được, công cụ phân tích chạy GPU (DirectML) từ thư mục giải nén.
- Khôi phục tài khoản bằng 12 từ trên "máy mới" → lịch sử trận, ELO, bình luận tự đồng bộ về qua mạng nội bộ.
- Laptop trạm phân tích: chọn file video → phân tích GPU (30s video ≈ 36s) → chọn ảnh gợi ý → lưu 6 ảnh → hỏi "Xoá video / Tiếp tục chọn ảnh" → xoá: file gốc của người dùng vẫn giữ, thư mục tạm dọn sạch, bảng di chuyển + bộ sưu tập hiển thị.
- Máy ảo Android 13 và iPhone Simulator (CI): app mở, giao diện đúng. Android: tạo tài khoản thành công, hiện 12 từ, `app.db` ghi vào bộ nhớ app.

**Lỗi tìm thấy và đã sửa**
1. Bảng di chuyển luôn hiện "Không đủ dữ liệu" (so "Measured" nhưng file ghi "measured").
2. Trận đôi bị phân tích như trận đơn (thiếu `--doubles`).
3. Laptop trạm phân tích không chọn được video khi video đã gắn trên điện thoại → thêm nút "Chọn file video trên máy này" (trùng vân tay thì chỉ liên kết).
4. Tắt app sau khi phân tích mà chưa chọn ảnh → mất trình chọn ảnh → giờ mở lại vẫn chọn tiếp.
5. Chú thích ảnh "nhanh nhất 6.4 m/s" mâu thuẫn bảng "5.0 m/s" → dùng đúng số của bảng.
6. Hộp chọn file Windows không nhận `.mov` (iPhone) → thêm .mov/.m4v/.mkv/.avi/.3gp.
7. Bản Windows thiếu ffmpeg → script tải model tải luôn ffmpeg (LGPL, BtbN); app báo rõ nếu thiếu model/ffmpeg.
8. Thông báo "cửa sổ sẽ mở" sai khi đã có góc sân.
9. Android: giữ WifiManager.MulticastLock để nhận gói tìm máy (chưa kiểm chứng trên máy thật).

**Chưa kiểm chứng được**
- Bấm 4 góc sân bằng chuột thật (cửa sổ minifb không điều khiển được ở chế độ nền).
- Nhấn giữ 0.5s để chọn cảm xúc (cần thao tác chuột thật).
- Camera/chọn video trong WebView Android/iOS, đồng bộ WiFi giữa điện thoại thật.

---

## 2026-12-22 — Phiên 2 (tự động hoá tới app hoàn chỉnh)
**Đã làm**
- A0: ELO số nguyên tất định (bảng tra 81 giá trị, nội suy số nguyên), bộ luật v1.
- B: crate `scoring` — luật BWF đơn/đôi, event sourcing, hoàn tác, xoay vòng giao cầu đôi, đổi sân ở 11.
- A: crate `core` — danh tính 12 từ (BIP-39) + khoá thiết bị, sự kiện ký Ed25519, bạn bè, phòng chờ, xếp đội, kết quả, xác nhận/tranh chấp/sửa, sổ ELO chuỗi (một mắt xích không xác nhận được hai trận), quyền xem, máy trạng thái chống AI khi quay. Trạng thái không phụ thuộc thứ tự nhận và đồng hồ máy.
- `store` (SQLite + ảnh theo nội dung) và `sync` (UDP broadcast + TCP/Noise, xác thực thiết bị, chỉ gửi thứ bên kia được xem, không bao giờ gửi video gốc).
- CLI `badminton suggest`: gợi ý ảnh đáng lưu (bứt tốc, lùi sâu, lên lưới, ngang rộng).
- App Dioxus desktop đầy đủ màn hình. Chạy thử thật bằng điều khiển máy: hai bản app kết bạn, tạo trận, bấm điểm, xác nhận → ELO 1220/1180, bình luận + thích đồng bộ. Sửa 2 lỗi hiển thị phát hiện khi chạy thử.
- CI GitHub Actions: test, APK Android (ký khoá tạm), IPA iOS chưa ký, zip Windows — **cả 4 job xanh**, file đăng ở Release `latest-build`. Sửa 2 lỗi CI: checksum dx (file .sha256 có 2 dòng), Maven Central trả 429 (thêm bộ đệm Gradle + thử lại).
- Quyết định mới D15–D17 trong [[PLAN]].

**Test:** 60 pass.

**Còn dở / chưa kiểm chứng**
- Chưa cài APK/IPA lên máy thật. Nút quay (mở camera qua ô chọn file) chưa thử trên điện thoại.
- Luồng phân tích trong app (chọn file video → bấm góc sân → phân tích → chọn ảnh) chưa bấm thử trọn vẹn trong giao diện (các bước CLI đã chạy riêng).
- Không đặt được GitHub Secret cho khoá ký Android (bị chặn) → khoá tạm mỗi lần build.

---

## 2026-12-21 — Phiên 1
**Đã làm**
- Khảo sát khoảng 30 repo, chọn và clone nông 3 repo (rtmlib, badminton-pipeline-repro, TrackNetV3). → [[REPOSITORY_RESEARCH]]
- Cài Rust 1.100.1 + VS Build Tools.
- Viết crate `court`, `movement`, `rating`, `vision`, `tracking`, CLI `badminton analyze`. Tải model YOLOX-m + RTMPose-m.
- Sửa lỗi homography ra dấu âm làm mất mọi điểm (có test hồi quy).
- Bật GPU DirectML: 14.3 khung/s.
- Công cụ `badminton calibrate` (cửa sổ bấm 4 góc, kính lúp, xem trước vạch sân).
- **Đổi hướng:** bỏ server → local-first P2P (D11), mô hình game tài khoản + bạn bè (D12–D14). → [[LOCAL_FIRST]]
- Rà soát plan: sửa 7 mâu thuẫn, bổ sung 6 thiếu sót (mục 11 của [[LOCAL_FIRST]]).
- Chọn cách build iOS không tốn tiền: GitHub Actions macOS + chủ dự án tự sideload (Sideloadly/AltStore).
- Dựng vault Obsidian này. Khởi tạo git (email ẩn danh noreply của GitHub). Tạo repo công khai https://github.com/vinh17491/badminton-ai. Không đưa lên: video (có bản quyền), model, repo nghiên cứu.

**Test:** 25/25 pass.

**Còn dở**
- Chưa thử `calibrate` bằng chuột thật.
- Chưa có video iPhone thật để đo độ chính xác.
- ELO còn dùng số thực (bước A0).
