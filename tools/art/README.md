# Ảnh động của app

Dựng cảnh 3D bằng three.js rồi đóng thành WebP động trong `apps/app/assets/art/`. Hình tự làm, không vướng bản quyền. Chỉ cần chạy lại khi muốn đổi hình.

Chép thư mục này ra ngoài repo, rồi trong bản chép đó:

1. `npm i three@0.171.0`
2. `node render.mjs 9151 rally shuttle trophy tier:0` (cần Microsoft Edge; `tier:0` đến `tier:8`, số 8 là huy hiệu chưa phân hạng). Khung hình ra thư mục `out/`.
3. `python pack.py` (cần Pillow), rồi chép `out/*.webp` vào `apps/app/assets/art/`.

Tổng dung lượng nên giữ dưới 3 MB vì bản web tải sẵn tất cả để dùng khi mất mạng.
