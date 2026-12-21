---
tags: [nhật-ký]
---
# Nhật ký phiên

Liên quan: [[00 Trang chủ]] · [[Quy tắc làm việc]]

Mỗi phiên thêm một mục **ở trên cùng**: ngày · đã làm · kết quả test · còn dở.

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
