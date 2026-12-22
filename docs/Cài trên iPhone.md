# Cài trên iPhone

← [[00 Trang chủ]]

## Cách 1: bản web (nên dùng — không cần laptop, không cần dây, không hết hạn)

1. Mở **https://vinh17491.github.io/badminton-ai/** bằng **Safari**.
2. Bấm nút **Chia sẻ** (ô vuông có mũi tên lên) → **Thêm vào MH chính** → **Thêm**.
3. Mở app từ **biểu tượng mới trên màn hình chính**, rồi mới đăng nhập hoặc tạo tài khoản. Dữ liệu ở tab Safari không chuyển sang app này.

Android dùng cùng link đó bằng Chrome (menu ⋮ → Thêm vào màn hình chính).

**Đồng bộ:** hai máy cùng WiFi, vào tab **Bạn bè**. Máy 1 bấm "Kết nối: hiện mã" → máy 2 bấm "Quét mã của bạn" → máy 1 bấm "Bước 2" và quét mã trả lời trên máy 2. Hiện "Đang kết nối" là xong; giữ app mở thì mọi thay đổi tự sang. Tắt màn hình hoặc rời app là mất kết nối, cần quét lại.

**Bản web chưa làm được:** thêm và phân tích video; đồng bộ với bản cài (Windows/APK/IPA) — cả nhóm nên cùng dùng bản web.

**Đừng xoá app khỏi màn hình chính** khi chưa đồng bộ: xoá là mất dữ liệu trên máy đó.

## Cách 2: bản IPA (cần laptop)

Tự ký bằng Apple ID của bạn.

1. Trên laptop Windows, cài **iTunes** (bản tải từ apple.com, không phải bản Microsoft Store) và **[Sideloadly](https://sideloadly.io)**.
2. Tải `BadmintonAI-unsigned.ipa` ở trang **Releases → latest-build** của repo.
3. Cắm iPhone vào laptop bằng cáp, bấm "Tin cậy máy tính này" trên iPhone.
4. Mở Sideloadly → kéo file `.ipa` vào → nhập Apple ID của bạn (Sideloadly gửi thẳng tới Apple để lấy chứng chỉ) → **Start**.
5. Trên iPhone: **Cài đặt → Cài đặt chung → VPN & Quản lý thiết bị** → chọn Apple ID của bạn → **Tin cậy**.
6. iOS 16 trở lên: **Cài đặt → Quyền riêng tư & Bảo mật → Chế độ nhà phát triển** → bật, khởi động lại.

**Lưu ý**
- Apple ID miễn phí: app hết hạn sau **7 ngày** → mở Sideloadly và cài lại (dữ liệu vẫn giữ nếu dùng cùng Apple ID).
- Lần đầu mở, iPhone hỏi quyền **Mạng cục bộ** → chọn Cho phép, nếu không sẽ không đồng bộ được với bạn bè.
- Nếu không tự thấy máy bạn bè: vào tab **Bạn bè → Kết nối bằng địa chỉ IP**, nhập địa chỉ hiển thị trên máy kia.
- Phân tích video chưa chạy trên điện thoại. Cách làm: chép file video sang laptop, mở app trên laptop bằng **cùng tài khoản** (khôi phục bằng 12 từ), mở trận → **Chọn file video trên máy này** (hoặc **Thêm video trận đấu** nếu chưa gắn) → **Phân tích**. File `.mov` của iPhone dùng được. Ảnh đã chọn sẽ đồng bộ về điện thoại và bạn bè. Video gốc không bao giờ được gửi qua mạng.
