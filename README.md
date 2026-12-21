# Badminton AI

Phân tích trận cầu lông từ video quay toàn sân. Viết bằng Rust, chạy model ONNX đã train sẵn.

Trạng thái: **Phase 1 — Movement MVP** (phân tích di chuyển người chơi trên PC). Xem [docs/PLAN.md](docs/PLAN.md).

## Cấu trúc

| Thư mục | Nội dung |
|---|---|
| `crates/court` | Kích thước sân BWF, hiệu chỉnh 4 góc → homography ảnh ↔ sân |
| `crates/vision` | Đọc/ghi video qua ffmpeg, YOLOX (tìm người), RTMPose (17 khớp) qua ONNX Runtime |
| `crates/tracking` | Giữ ID người chơi trên toạ độ sân, mỗi người gắn với một nửa sân |
| `crates/movement` | Quãng đường, tốc độ, heatmap, 9 vùng sân, chống rung và nhảy ID |
| `crates/rating` | ELO riêng đơn / đôi, provisional, hạng Beginner → Grandmaster |
| `apps/cli` | Lệnh `badminton`: `calibrate` (cửa sổ bấm 4 góc sân), `analyze`, `frame` |
| `models/` | Model ONNX (không commit) |
| `research/` | 3 repo tham khảo đã clone nông — xem `research/SOURCES.md` |

## Cần có

- Rust (rustup) + Visual Studio Build Tools (C++)
- ffmpeg trong PATH
- `models/yolox_m_humanart.onnx`, `models/rtmpose_m_body7_256x192.onnx` (OpenMMLab, Apache-2.0)

## Chạy

```powershell
cargo build --release -p badminton-cli --features directml
```

**Bước 1 — Hiệu chỉnh sân** (một lần cho mỗi vị trí đặt máy):

```powershell
.\target\release\badminton.exe calibrate videos\tran1.mp4 --at 10
```

Cửa sổ hiện khung hình ở giây thứ 10. Bấm 4 góc sân ĐÔI theo thứ tự **gần-trái → gần-phải → xa-phải → xa-trái** (tiêu đề cửa sổ báo góc nào cần bấm; chấm ở góc trái dưới cho biết màu).
- Kính lúp phóng to 4× quanh con trỏ để bấm chính xác.
- Đủ 4 góc thì vạch sân màu vàng hiện ra — phải khớp vạch thật. Cạnh đỏ = sai thứ tự.
- Kéo góc để chỉnh, phím mũi tên dịch 1px (Shift: 10px), Backspace xoá góc cuối, Enter lưu, Esc thoát.
- Lưu thành `videos\tran1.court.json`. Chạy lại lệnh sẽ mở file cũ để chỉnh tiếp.

**Bước 2 — Phân tích** (tự dùng `<video>.court.json` nếu có):

```powershell
.\target\release\badminton.exe analyze videos\tran1.mp4 --gpu --fps 30 --out out\tran1
```

Dùng file hiệu chỉnh khác: `--court file.court.json`. Nhập tay: `--corners "x,y;x,y;x,y;x,y"`.

Thêm `--doubles` cho đánh đôi, `--start`/`--duration` để cắt đoạn, `--no-video` để bỏ video overlay.

Kết quả trong thư mục `--out`:
- `overlay.mp4` — vạch sân hiệu chỉnh, khung người + khung xương, điểm chân, minimap nhìn từ trên xuống
- `movement.json` — chỉ số di chuyển từng người + chất lượng đo; không đủ dữ liệu thì `status: insufficient`
- `tracks.csv` — vị trí từng khung (giây, người, x/y mét trên sân, độ tin cậy)

## Hiệu năng đo được (2026-12-21, video 960×544)

| Thiết bị | Tốc độ |
|---|---|
| CPU i5-12500H | 2.5 khung/s |
| GPU RTX 3050 Laptop (DirectML) | 14.3 khung/s |
