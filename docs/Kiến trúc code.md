---
tags: [code]
cập_nhật: 2026-12-28
---
# Kiến trúc code

Liên quan: [[00 Trang chủ]] · [[PLAN]] · [[LOCAL_FIRST]]

## Workspace Rust (`D:\badminton`)

| Crate | Việc | Test |
|---|---|---|
| `crates/court` | Kích thước sân BWF, các vạch kẻ, homography 4 góc ảnh ↔ sân (chuẩn hoá dấu) | 6 |
| `crates/vision` | Đọc/ghi video qua ffmpeg, YOLOX (tìm người), RTMPose (17 khớp) qua ONNX Runtime; GPU DirectML tuỳ chọn; bộ đếm `INFERENCE_COUNT` | 1 |
| `crates/tracking` | Giữ ID người chơi trên toạ độ sân; mỗi người gắn một nửa sân | 4 |
| `crates/movement` | Quãng đường (điểm neo chống rung), tốc độ, heatmap, 9 vùng; "không đủ dữ liệu" nếu đo < 60% | 6 |
| `crates/rating` | ELO số nguyên tất định, bộ luật v1, hạng | 7 |
| `crates/scoring` | Luật BWF đơn/đôi, hoàn tác, giao cầu, đổi sân | 6 |
| `crates/core` | Danh tính 12 từ, sự kiện ký số, trạng thái (bạn bè, trận, ELO, quyền xem), máy trạng thái chống AI khi quay | 17 |
| `crates/store` | `native`: SQLite + thư mục ảnh/video. `web`: bộ nhớ + IndexedDB (`idb.js`, mỗi thao tác một giao dịch) | 2 |
| `crates/sync` | Tìm máy (UDP 47474), đồng bộ mã hoá Noise, lọc theo quyền xem. Đường truyền là trait `Link`: TCP (`tcp.rs`) hoặc WebRTC (app web); `session` giữ phiên mở | 3 |
| `apps/cli` | Lệnh `badminton`: `calibrate`, `analyze`, `suggest`, `frame` | 4 |
| `apps/app` | App Dioxus (desktop/Android/iOS): toàn bộ giao diện; gọi CLI để phân tích. Bản web thay `net.rs`/`ui_connect.rs` bằng `net_web.rs`/`ui_connect_web.rs` + `rtc.js` | 3 |

Dữ liệu app: `%LOCALAPPDATA%\\badminton-ai` (đổi bằng biến `BADMINTON_DATA`, ví dụ để chạy 2 tài khoản trên 1 máy).

Giao diện app: `game.rs` (icon, huy hiệu, hạng, sân, thống kê, biểu đồ), `card.rs` (ảnh nền, vòng chỉ số, thẻ người chơi), `fun.rs` (kình địch, nhiệm vụ tuần, mùa tháng, lên hạng, thẻ khoe), `cloud.rs` + `relay.js` (tự đồng bộ qua trạm, luật ở `crates/sync/src/relay.rs`), `fx.js` (âm thanh, rung, đọc điểm, vẽ thẻ khoe), `style.css` (toàn bộ màu và khối), `assets/` (font, `photos/` kèm `CREDITS.md`). Web tải ảnh dạng file riêng, bản cài nhúng thẳng.

Giao diện D25: `main.rs` có `TopBar`, `SyncIcon`, `TabBar`; `Led` ở `ui_feed.rs`; ảnh động là component `Art` ở `card.rs`, file ở `apps/app/assets/art/`, cách dựng ở `tools/art/README.md`. Bố cục máy tính nằm cuối `style.css` (mốc 1000 và 1280 px). Hai lớp giảm hiệu ứng: `.still` (người dùng tắt) và `.lite` (`fx.js` tự đo khung hình, dưới 26 hình/giây hai lần thì bật, nhớ 3 ngày).

Clip banner (D27): `Bg { k, clip: true }` ở `card.rs` gắn `data-clip`, `fx.js` tải và phát `clip/<khoá>.mp4` khi ô đang hiện. File ở `apps/app/assets/clips/`, cách cắt ở `tools/clip/highlight.py`.

CSS tách ba file: `style.css` (chung, bố cục máy tính ở cuối), `css/match.css` (trận đấu), `css/social.css` (sảnh, bạn bè, hồ sơ). Mỗi gradient tối đa hai đoạn màu, có test chặn. Mở app và lên bản mới: `web/index.html`, `web/sw.js`.

Phân tích video dài: `apps/cli/src/scan.rs` nhận diện từng đoạn, `checkpoint.rs` ghi mốc để chạy tiếp, `tracks.rs` nối người giữa các khung.

## Lệnh

```powershell
cargo run -p badminton-app          # mở app desktop
cargo test
bash web/build.sh                    # bản web → target/site (FAST=1: build nhanh để thử)
cargo build --release -p badminton-cli --features directml
.\target\release\badminton.exe calibrate videos\tran1.mp4 --at 10
.\target\release\badminton.exe analyze videos\tran1.mp4 --gpu --fps 30 --out out\tran1
```

## Model (không có trong git, tải bằng `scripts/download_models.ps1`)

| File | Nguồn | License |
|---|---|---|
| `models/yolox_m_humanart.onnx` | OpenMMLab rtmlib | Apache-2.0 |
| `models/rtmpose_m_body7_256x192.onnx` | OpenMMLab rtmlib | Apache-2.0 |

Ghi chú quan trọng: YOLOX nhận ảnh **BGR, không chuẩn hoá**. RTMPose nhận **RGB, chuẩn hoá mean/std** (theo `pipeline.json` của model; rtmlib gốc đưa BGR là sai).

## Không có trong git
`target/`, `models/`, `videos/` (video mẫu có bản quyền), `out/`, `research/*` (chỉ giữ `research/SOURCES.md`).

## Hiệu năng đo được
CPU i5-12500H 2.5 khung/s · GPU RTX 3050 (DirectML) 14.3 khung/s (video 960×544).
