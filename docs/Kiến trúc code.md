---
tags: [code]
cập_nhật: 2026-12-21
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
| `crates/rating` | ELO đơn/đôi, provisional, hạng. ⚠️ Còn dùng số thực, phải đổi (bước A0) | 5 |
| `apps/cli` | Lệnh `badminton`: `calibrate`, `analyze`, `frame` | 3 |

Sắp thêm (theo [[PLAN]]): `identity`, `sync`, `match`, app Dioxus (desktop → Android → iOS).

## Lệnh

```powershell
cargo test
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
