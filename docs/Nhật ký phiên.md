---
tags: [nhật-ký]
---
# Nhật ký phiên

Liên quan: [[00 Trang chủ]] · [[Quy tắc làm việc]]

Mỗi phiên thêm một mục **ở trên cùng**: ngày · đã làm · kết quả test · còn dở.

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
