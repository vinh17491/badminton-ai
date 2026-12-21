# REPOSITORY_RESEARCH.md — bản nháp v0

← [[00 Trang chủ]] · [[Quy tắc làm việc]]

Ngày khảo sát: 2026-12-21. Số liệu lấy từ GitHub API (stars/forks/license/ngày push/commit SHA).
Chưa clone, chưa chạy thử, chưa kiểm license của từng file trọng số. Đây là bản lọc ban đầu, cần xác minh sâu ở Phase 0.

## 1. Repo cầu lông (thuật toán + model)

| Repo | ⭐ | License | Commit (SHA, ngày) | Làm được gì | Đánh giá |
|---|---|---|---|---|---|
| [qaz812345/TrackNetV3](https://github.com/qaz812345/TrackNetV3) | 347 | MIT (file LICENSE ghi rõ cả checkpoint) | `6eda442ada17` 2026-09-03 | Tracking cầu: TrackNet (heatmap) + InpaintNet bù quỹ đạo khi bị che | **Lõi tracking cầu.** Kiến trúc U-Net thuần conv → export ONNX khả thi, chạy bằng `ort` trong Rust. Cần tự viết lại tiền/hậu xử lý (background median, heatmap→toạ độ, ensemble) bằng Rust. |
| [ZSHYC/BadmintonTrackNet](https://github.com/ZSHYC/BadmintonTrackNet) | 47 | MIT | 2026-08-09 | Fork mở rộng TrackNetV3: điểm rơi, sự kiện chạm/rơi, BounceNet, tool gán nhãn bán tự động | **Tham khảo mạnh** cho landing point + event detection. Logic hậu xử lý → port sang Rust. |
| [yo-WASSUP/Good-Badminton](https://github.com/yo-WASSUP/Good-Badminton) | 1226 | Apache-2.0 | `24f2208929f8` 2026-07-03 | Sân, người chơi, pose, heatmap, thống kê di chuyển | Stars cao nhưng **1 contributor**. Dùng `ultralytics` (YOLOv8 — **AGPL-3.0**) + `rtmlib` (RTMPose, Apache). Chỉ **tham khảo luồng xử lý**, không lấy phần YOLO nếu muốn thương mại. |
| [MaxLinCode/BaddieVision](https://github.com/MaxLinCode/BaddieVision) | 3 | MIT | `9db5d831ca23` 2026-11-22 | Rally segmentation từ pose + court (không cần cầu), court projection, shot classification | Ít sao nhưng **làm nghiêm túc**: có protocol đánh giá, tự nhận số liệu từ dataset nhỏ riêng (frame F1 0.718). Đúng tinh thần "không đủ bằng chứng thì không kết luận". **Tham khảo thiết kế rally segmenter.** Có thư mục `yolov8` → kiểm license. |
| [raneeng/Adapted-HitNet](https://github.com/raneeng/Adapted-HitNet) | 0 | **Không có license** | `936c2f84c5f2` 2026-11-19 | HitNet (không chạm / người dưới chạm / người trên chạm) + LightGBM phân loại 8 kiểu cú | **Không được dùng code** (không license = mặc định giữ bản quyền). Chỉ đọc ý tưởng: đặc trưng đầu vào = cửa sổ (shuttle + pose + court). |
| [wywyWang/CoachAI-Projects](https://github.com/wywyWang/CoachAI-Projects) (ShuttleSet) | 299 | MIT (code) | `45517f7d4cb9` 2026-07-17 | ShuttleSet: 44 trận, 3.685 rally, 36.492 cú đánh có nhãn; dự báo cú đánh, chiến thuật | **Nguồn nhãn kiểu cú + chiến thuật.** Video là trận chuyên nghiệp quay TV → khác xa video điện thoại sân phong trào. License dataset cần kiểm riêng. |
| [arthur900530/Automated-Hit-frame-Detection…](https://github.com/arthur900530/Automated-Hit-frame-Detection-for-Badminton-Match-Analysis) | 34 | MIT | 2026-06-26 | Hit-frame detection bằng transformer trên chuỗi keypoint; Court Keypoint-RCNN | Có paper (arXiv 2307.16000). **Tham khảo** hit detection dựa pose. |
| [adithyanraj03/CourtKeyNet](https://github.com/adithyanraj03/CourtKeyNet) | 12 | MIT | 2026-09-12 | Phát hiện 4 góc sân (keypoint), có paper + weights + dataset | **Ứng viên court detection tự động.** Cần thử trên video điện thoại. |
| [ychenfen/badminton-pipeline-repro](https://github.com/ychenfen/badminton-pipeline-repro) | 44 | MIT | 2026-11-08 | Pipeline đầy đủ: TrackNet + Kalman + RallyDetector + YOLOv8-pose + ByteTrack + homography + heatmap | **Bản đồ tham chiếu end-to-end** rất sát nhu cầu. Phần YOLOv8-pose là AGPL → thay bằng RTMPose. |
| [wish44165/A-New-Perspective…Hitting-Event-Detection](https://github.com/wish44165/A-New-Perspective-for-Shuttlecock-Hitting-Event-Detection) | 33 | Không có | 2026-10-01 | Hitting event detection | Chỉ đọc ý tưởng. |

## 2. Model nền (detector / pose / tracker) — chọn theo license

| Repo | ⭐ | License | Dùng cho | Ghi chú |
|---|---|---|---|---|
| ultralytics/ultralytics | 64k | **AGPL-3.0** | YOLO detect/pose | Tốt nhưng AGPL lan cả sang dịch vụ server. **Tránh** nếu sau này thu phí, hoặc mua license Enterprise. |
| [Tau-J/rtmlib](https://github.com/Tau-J/rtmlib) / open-mmlab/mmpose | 719 / 8k | Apache-2.0 | RTMPose / RTMDet / RTMO (ONNX sẵn) | **Lựa chọn chính cho pose + phát hiện người.** Đã có ONNX → nạp thẳng bằng `ort`. |
| lyuwenyu/RT-DETR, Peterande/D-FINE | 5.7k / 3.4k | Apache-2.0 | Phát hiện người / vật | Thay YOLO hợp pháp cho thương mại. |
| Megvii-BaseDetection/YOLOX | 10.7k | Apache-2.0 | Detector | Phương án dự phòng. |
| FoundationVision/ByteTrack | 6.8k | MIT | Giữ ID người chơi | Thuật toán đơn giản (Kalman + Hungarian) → **viết lại bằng Rust**, không cần model. |

## 3. Hệ sinh thái Rust

| Crate/Repo | ⭐ | License | Vai trò |
|---|---|---|---|
| [pykeio/ort](https://github.com/pykeio/ort) | 2.6k | Apache-2.0 | Chạy ONNX (CUDA/TensorRT trên server) — **lõi inference** |
| [twistedfall/opencv-rust](https://github.com/twistedfall/opencv-rust) | 2.5k | MIT | Đọc video, homography, vẽ overlay |
| huggingface/candle, tracel-ai/burn | 21k / 16k | Apache-2.0 | Huấn luyện/inference thuần Rust (Phase 7) |
| [DioxusLabs/dioxus](https://github.com/DioxusLabs/dioxus) | 40k | Apache-2.0 | UI mobile bằng Rust |
| DioxusLabs/sdk | 309 | Apache-2.0 | API thiết bị — **chưa có camera recording**, cần native bridge |
| mozilla/uniffi-rs | 5.2k | MPL-2.0 | Bridge Rust ↔ Kotlin/Swift |

## 4. Kết luận sơ bộ

- **Dùng trực tiếp (export ONNX + Rust wrapper):** TrackNetV3 (cầu), RTMPose/RTMDet (người + pose), CourtKeyNet (sân, cần thử).
- **Viết lại bằng Rust từ thuật toán:** ByteTrack, homography 4 điểm, Kalman cho cầu, rally segmentation (theo BaddieVision), landing/hit event (theo BadmintonTrackNet), luật BWF, ELO/Glicko-2.
- **Chỉ tham khảo:** Good-Badminton, badminton-pipeline-repro, Hit-frame Detection.
- **Không dùng code:** Adapted-HitNet, wish44165 (không license); YOLO/ultralytics (AGPL) trừ khi chấp nhận AGPL.
- **Phải tự xây:** dataset video điện thoại sân phong trào Việt Nam + tool gán nhãn. Không repo nào có sẵn dữ liệu kiểu này; mọi model public đều train trên video TV chuyên nghiệp.
