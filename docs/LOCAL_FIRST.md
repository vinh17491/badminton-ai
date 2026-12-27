# Thiết kế v2 — Local-first, không server, đồng bộ ngang hàng

← [[00 Trang chủ]] · [[Quy tắc làm việc]]

Ngày: 2026-12-21 · Trạng thái: **đã chốt hướng, đã rà soát mâu thuẫn (2026-12-21)** — xem mục 9, 10, 11.

Tài liệu này **thay thế** mọi phần nói về server trong PLAN.md. Khi hai chỗ mâu thuẫn, mục 10–11 là bản đúng. **Mục 12 (2026-12-27) thay các phần nói về xác nhận kết quả và "chỉ trong WiFi" ở mục 2.2–2.4, 3, 9 (Q1, Q4), 10.3, 10.4, 10.6, 11.2.**

## 1. Nguyên tắc

1. **Không thuê server, không VPS, không chi phí phát sinh.** Mỗi máy (điện thoại, laptop) tự lưu dữ liệu của mình như Zalo.
2. **Đồng bộ ngang hàng (P2P) khi cùng WiFi.** Máy nào mở app thì tự tìm máy của **bạn bè** trong mạng và trao đổi dữ liệu mới mà mình được phép xem. Laptop của bạn là **một thiết bị thứ hai của tài khoản bạn** (xem 10.1), có thêm ổ đĩa lớn và GPU. Laptop tắt thì các điện thoại vẫn đồng bộ được với nhau.
3. **Không gì chạy ngầm gây nóng máy.** Không tự quay, không tự phân tích, không tự upload. Mọi việc nặng đều chờ người dùng bấm.
4. **Thông tin của ai người đó quản.** Chỉ người tạo mới sửa được trận đấu và video của mình. Người khác chỉ được xem và thả cảm xúc.
5. **Không lưu video lâu dài.** Phân tích xong thì người dùng chọn ảnh đáng giữ, rồi xoá video.

## 2. Đồng bộ dữ liệu không cần server

### 2.1 Nhật ký sự kiện (event log)
Dữ liệu không được "ghi đè" lên nhau. Mỗi thay đổi là một **sự kiện** được thêm vào nhật ký:

```
PlayerCreated · TeamFormed · MatchCreated · ScoreRecorded · MatchFinished
AccountCreated · DeviceAdded · FriendRequested · FriendAccepted · Unfriended
MatchCreated · InviteAccepted · TeamsSet · PointScored · MatchFinished
ResultConfirmed · ResultDisputed · VideoAttached · AnalysisCompleted
PhotosPublished · MediaDeleted · ReactionAdded · CommentAdded · MatchNoteEdited
```

- Mỗi sự kiện có **chữ ký số** của người tạo (khoá riêng nằm trong máy họ). Máy khác kiểm tra chữ ký. Sự kiện "sửa trận" không do chủ trận ký thì bị bỏ qua. Nhờ vậy luật **"của ai người đó quản"** được đảm bảo mà không cần server.
- Đồng bộ = hai máy so xem bên kia có sự kiện nào mình chưa có, rồi gửi qua lại. Không bao giờ xung đột vì chỉ có thêm, không có ghi đè.

### 2.2 ELO
Mỗi máy chỉ có dữ liệu của bạn bè, không có dữ liệu của cả thế giới, nên **không thể** tính lại ELO từ toàn bộ trận. ELO dùng **sổ ELO cá nhân dạng chuỗi**, chi tiết ở **mục 10.4**.

### 2.3 Chống gian lận khi không có server
Không ai có quyền quyết định kết quả thay người khác (kể cả tài khoản mang huy hiệu Admin, xem 10.1), nên một người có thể tự tạo trận giả "mình thắng" để leo rank. Quy tắc:
- Trận xếp hạng chỉ tính ELO khi **tất cả người chơi trong trận** ký `ResultConfirmed` trên máy của họ (mục 10.4).
- Trận chưa đủ xác nhận vẫn hiện trong lịch sử với nhãn **"Chờ xác nhận"**.
- Bất kỳ người chơi nào trong trận cũng có thể bấm **"Không đúng"** (`ResultDisputed`). Khi đó trận bị treo và không tính ELO cho tới khi chủ trận sửa kết quả và **mọi người xác nhận lại**.

### 2.4 Tìm máy và truyền dữ liệu
- **Tìm nhau trong WiFi:** mDNS (giống cách máy in, AirPlay tự hiện trong mạng).
- **Truyền:** QUIC có mã hoá. Ứng viên là thư viện **iroh** (Rust, MIT/Apache), chuyên kết nối P2P. Chỉ bật chế độ mạng nội bộ, không dùng relay qua internet.
- **Không có "nhóm" hay "QR nhóm".** Quan hệ duy nhất là **bạn bè** (mục 10.2). Khi kết nối, hai máy xác thực danh tính bằng khoá. Máy chỉ gửi những gì máy kia được phép xem (mục 10.5). Máy lạ cùng WiFi không nhận được gì.
- **Bản web (D19):** trình duyệt không có UDP/TCP nên không tự dò được máy. Hai máy ghép đôi bằng QR (mã mời → mã trả lời) rồi nối thẳng bằng WebRTC, chạy cùng giao thức mã hoá + lọc quyền xem ở trên. Phiên được giữ mở, có thay đổi là đồng bộ ngay. Đánh đôi: một máy nối lần lượt với 3 máy còn lại.
- Android cần bật "multicast lock" để mDNS hoạt động. iOS cần quyền "Mạng cục bộ".
- **Giới hạn iPhone:** iOS không cho app chạy ngầm liên tục, nên đồng bộ diễn ra **khi mở app**. Lần đầu iOS sẽ hỏi quyền "Mạng cục bộ".

### 2.5 Tài khoản không cần server
Chi tiết ở **mục 10.1**: khoá gốc tài khoản, khoá theo thiết bị, mã khôi phục 12 từ.

## 3. Hai chế độ thi đấu

Cả hai chế độ đều bắt đầu từ **phòng chờ** (mục 10.3): chủ trận mời bạn bè → mọi người bấm Tham gia → xếp đội → chọn chế độ → vào trận.

### 3.1 Chế độ Quay tự động
1. Vào trận thì mở camera, bấm **Bắt đầu quay**.
2. Lúc quay **chỉ quay**: dùng bộ mã hoá phần cứng, không AI. Có thể bấm điểm tay nếu muốn.
3. Hết ván bấm **Dừng**. Video lưu trong máy, gắn với trận.
4. Nhập **tỷ số + bên thắng** (AI chưa đủ tin cậy để tự tính điểm, việc này để sau). Gửi tới **mọi người chơi** để xác nhận.
   - Máy quay đặt trên tripod ở xa nên bấm điểm trong lúc quay sẽ làm trên **máy khác của người trong trận** (đã vào phòng chờ). Điểm được gửi vào cùng trận qua WiFi.
   - Video do **máy của chủ trận** quay. Nếu dùng máy khác quay, xem mục 11.6.
5. Trạng thái trận: **"Có video · Chưa phân tích"**. **Không tự phân tích.**

### 3.2 Chế độ Tự bấm điểm (trọng tài)
1. Một người làm trọng tài, bấm điểm từng rally, có nút hoàn tác. Luật BWF tính game, giao cầu, đổi sân.
2. Hết trận thì lưu, gửi tới **mọi người chơi** xác nhận. **Không có video**, nên nhẹ và nhanh nhất.
   - Trọng tài có thể là **người không chơi**. Khi đó trọng tài là chủ trận, không có ELO trong trận này.
3. Sau trận, **chủ trận** có thể kéo xuống cuối trang trận, bấm **"Thêm video trận đấu"**, chọn video quay bằng máy khác có camera tốt hơn. Trận khi đó giống trận quay tự động.

## 4. Phân tích ngay trên máy

- Nằm ở **màn hình riêng "Phân tích"**. Chỉ chạy khi người dùng chọn trận và bấm **"Phân tích video này"**.
- Chạy trên phần cứng của máy đó, model nhẹ:

| | Laptop (hiện tại) | Điện thoại (dự kiến, **chưa đo**) |
|---|---|---|
| Model tìm người | YOLOX-m 640 | YOLOX-tiny 416 |
| Model tư thế | RTMPose-m | RTMPose-s |
| Khung/giây phân tích | 15–30 | **5–10** (đủ cho phân tích di chuyển) |
| Chip | GPU DirectML | Neural Engine (CoreML) / NNAPI |

- **Chống nóng máy:** có thanh tiến độ, nút **Tạm dừng / Tiếp tục** (lưu điểm dừng, tắt app vẫn làm tiếp được). Tự tạm dừng khi máy quá nóng hoặc pin < 20%. Gợi ý cắm sạc trước khi phân tích.
- **Tuỳ chọn:** nếu có một **trạm phân tích** (laptop có GPU, xem 11.5) đang bật và cùng WiFi, cho chọn **"Gửi sang laptop phân tích"** để nhanh hơn và không nóng điện thoại.
- Video và dữ liệu tạm dùng cho phân tích nằm trong **bộ nhớ tạm**. Phân tích xong thì dọn.

## 5. Ảnh thay cho video

Sau khi phân tích:
1. App **tự gợi ý các khoảnh khắc đáng giữ**, xếp theo độ "đáng xem". Số ảnh gợi ý phụ thuộc vào lượng sự kiện phân tích được trong video:
   - Lúc này (đã có phân tích di chuyển): pha bứt tốc nhanh nhất, pha với cầu xa nhất (lunge), rally dài nhất, vị trí bị đẩy ra khỏi trung tâm, ảnh heatmap/minimap của cả trận.
   - Sau khi có quỹ đạo cầu và nhận diện cú đánh: khoảnh khắc smash, cú kết thúc rally, điểm quyết định.
2. Người dùng tick chọn ảnh. Mỗi ảnh có **overlay phân tích** (khung xương, vị trí trên sân, chú thích số liệu).
3. Chọn xong, app hỏi:
   **"Đã chọn N ảnh. Xoá video gốc (giải phóng X GB) hay tiếp tục chọn ảnh?"**
   Video gốc chỉ bị xoá khi người dùng bấm xác nhận.
4. Ảnh thành **Bộ sưu tập của trận đó**, giống lịch sử đấu trong game. **Mỗi trận một bộ riêng, không trộn với trận khác.** Bộ sưu tập được đồng bộ cho những người **được xem trận** (mục 10.5). Máy người xem chỉ tải **ảnh thu nhỏ** trước, ảnh gốc chỉ tải khi mở xem, để không đầy bộ nhớ.
5. Dung lượng ước tính: ảnh JPEG ~150–300KB × 10–30 ảnh = **~3–9MB mỗi trận**, so với 2–4GB cho một video 1080p60 dài 30 phút.

## 6. Sảnh và lịch sử đấu (bảng tin kiểu mạng xã hội)

Mỗi trận là một thẻ trên bảng tin:

```
┌──────────────────────────────────────────────┐
│ 🏸 Đôi · Xếp hạng · 21/12 19:30               │
│ Minh + An   21-18 · 21-15   Bình + Cường      │
│ ✅ Đã xác nhận   ELO: +12 / -12                │
│ 🎥 Có video · 🔍 Chưa phân tích                │
│ ─────────────────────────────────────────────│
│ 👍 Thích   💬 Bình luận   🖼 Ảnh (0)   ⋯ Thêm │
│ 🔥 3  👏 2                                     │
└──────────────────────────────────────────────┘
```

- **Nhãn trạng thái luôn hiện** để ai nhìn cũng biết: `Chưa có video` · `Có video, chưa phân tích` · `Đang phân tích x%` · `Đã phân tích` · `Đã lưu ảnh, video đã xoá` · `Chờ xác nhận` · `Đang tranh chấp`.
- **Hàng nút icon cố định** dưới mỗi thẻ, nhìn là hiểu, không cần biết thao tác ẩn.
- **Nhấn giữ** nút cảm xúc thì bung bảng cảm xúc (🔥 👏 😮 😂 💪 🏸), giống Facebook/Discord.
- Chạm vào thẻ thì mở **chi tiết trận**: người chơi, đội, tỷ số từng ván, diễn biến điểm, ELO trước/sau, bộ sưu tập ảnh, báo cáo di chuyển. Cuối trang có **"Thêm video trận đấu"**, nút này chỉ hiện với chủ trận.

## 7. Thứ tự xây dựng đề xuất

| Bước | Nội dung | Chạy được trên |
|---|---|---|
| A0 | Sửa crate `rating` sang **ELO số nguyên + phép tính tất định** (mục 11.1) | PC |
| A | Crate `identity` + `sync`: tài khoản (khoá gốc + khoá thiết bị, Tên#TAG), kết bạn, nhật ký sự kiện có chữ ký, phòng chờ, xác nhận/tranh chấp, sổ ELO dạng chuỗi, quyền xem, đồng bộ LAN giữa 2–4 "máy" giả lập trên laptop | PC (test tự động) |
| B | Crate `match`: luật BWF đơn/đôi (giao cầu, đổi sân, 21 điểm, cách 2, tối đa 30), bấm điểm, hoàn tác | PC |
| C | Ảnh gợi ý từ kết quả phân tích + bộ sưu tập | PC (lệnh `badminton highlights`) |
| C2 | Cách ly AI khi quay (mục 11.4) — test tự động | PC + Android |
| D | App **desktop** Dioxus trên laptop: bảng tin, trận, bấm điểm, rank, phân tích, chọn ảnh | Windows |
| E | App **Android** (Dioxus + camera bridge Kotlin), đồng bộ với laptop qua WiFi | Android của bạn |
| F | Model nhẹ trên điện thoại, đo nhiệt độ và thời gian thật | Android |
| G | iOS (cần Mac để build) | iPhone |

Bước A–D làm hết được trên laptop hiện tại, test trước toàn bộ logic. Cùng một code Rust sau đó chạy lên điện thoại.

## 8. Thay đổi so với PLAN v0

- **Bỏ:** server Axum, PostgreSQL, VPS, upload lên cloud, hàng đợi GPU server.
- **Thêm:** nhật ký sự kiện có chữ ký, đồng bộ P2P qua LAN, phân tích trên máy, ảnh thay video, bảng tin + cảm xúc.
- **Giữ nguyên:** quay không chạy AI, phân tích chỉ khi người dùng bấm, ELO đơn/đôi riêng, mọi kết luận AI có độ tin cậy.
- **Đổi:** điện thoại **có** chứa model AI (để phân tích trên máy), nên cách chứng minh "quay không chạy AI" đổi từ "không biên dịch AI vào app" sang **cách ly lúc chạy + test** (mục 11.4).
- **Để sau, không mất:** EXP, huy hiệu, thử thách, giải đấu, mùa giải, AI gợi ý tỷ số, phân loại cú đánh, kế hoạch tập luyện (theo prompt gốc). Tất cả đều làm được trên nhật ký sự kiện này.
- Database trên máy: **SQLite** (một file, không cần cài gì).

## 9. Quyết định đã chốt (2026-12-21)

| # | Câu hỏi | Chốt |
|---|---|---|
| Q1 | Điều kiện tính ELO | Trận xếp hạng chỉ tính ELO khi **tất cả người chơi trong trận** xác nhận (xem 10.4). Quá 7 ngày chưa đủ thì không tính. |
| Q2 | Thả cảm xúc | Nhấn giữ **0.5 giây** bung bảng cảm xúc, kèm hàng nút icon cố định. Menu quản lý của chủ trận mở bằng nhấn giữ ~1 giây (có rung). |
| Q3 | Phân tích | Gợi ý **"Phân tích trên laptop"** khi có trạm phân tích bật và cùng WiFi (11.5). Video gửi sang chỉ là bản tạm, xong thì xoá. Không có trạm thì phân tích trên điện thoại. |
| Q4 | Phạm vi đồng bộ | **Chỉ trong cùng WiFi.** Thiết kế sẵn để sau này bật đồng bộ qua internet. |
| Q5 | Ai được xem | **Mô hình game (Liên Minh / Liên Quân):** tài khoản cố định, kết bạn, chủ trận chỉ mời được bạn bè, chỉ bạn bè mới xem được lịch sử đấu (mục 10). |

## 10. Tài khoản, bạn bè, quyền xem — mô hình game

### 10.1 Tài khoản cố định, tạo trước khi chơi
- Mở app lần đầu **bắt buộc tạo tài khoản**: tên hiển thị + ảnh đại diện. App sinh **khoá gốc** của tài khoản. **ID người chơi = khoá công khai gốc**, không đổi suốt đời tài khoản.
- Khoá gốc sinh ra từ **mã khôi phục 12 từ** (người dùng ghi giấy giữ). Mỗi thiết bị có **khoá thiết bị** riêng, được khoá gốc ký cho phép (`DeviceAdded`). Nhờ vậy **một tài khoản dùng được trên nhiều máy** (điện thoại + laptop), và mất điện thoại thì vẫn khôi phục được bằng 12 từ. Máy bị mất có thể bị thu hồi bằng `DeviceRevoked`.
- Tên hiển thị dạng **`Tên#TAG`** (giống Riot ID). TAG gồm 4–5 ký tự sinh từ khoá công khai, ví dụ `Minh#7KQ2`. Hai người cùng tên "Minh" vẫn có TAG khác nhau, nên không cần server kiểm tra trùng tên.
- Đổi tên hiển thị thì ID **không đổi**. Mọi lịch sử, ELO, bạn bè vẫn gắn theo ID, không bị lệch.
- **Không có tên gõ tự do trong trận.** Mọi người chơi trong trận đều là một tài khoản thật.
- Khôi phục: nhập 12 từ trên máy mới → khoá gốc được tạo lại → máy mới tự đồng bộ lại lịch sử từ **máy bạn bè** (họ có bản sao những trận được phép xem) và từ thiết bị khác của chính mình.
- **Nhóm tạo sẵn (D18):** app đóng kèm `apps/app/src/group.json`, là gói **đã mã hoá** chứa hồ sơ, quan hệ bạn bè ký sẵn và danh sách admin. Tab "Đăng nhập" nhận tên (có dấu hay không đều được) + mật khẩu, ra cùng tài khoản trên mọi máy. Sai mật khẩu thì không mở được gói, nên không sinh tài khoản lạ.
  - Tên thành viên và mật khẩu chỉ nằm ở `test-accounts.local.json` trên máy chủ dự án (không vào git). Tạo lại gói: `cargo run --release -p badminton-core --example make_group -- test-accounts.local.json apps/app/src/group.json`.
  - **Thêm người vào gói (D21):** chạy lại lệnh trên với cùng mật khẩu thì gói được *mở rộng*: người cũ giữ nguyên ID và ELO, người mới tự là bạn của mọi người. Máy đã đăng nhập tự nhận người mới khi mở bản app mới, không phải đăng nhập lại.
  - **Thẻ người chơi (D21):** sự kiện đổi hồ sơ mang thêm ảnh nền, câu nói, lối đánh, tay thuận, sáu điểm tự chấm. Không đổi thì không ghi trường này, để chữ ký của sự kiện cũ vẫn đúng. Bản app cũ hơn D21 không đọc được sự kiện có thẻ → cả nhóm cần mở lại app để cập nhật.
  - **Đổi tên hoặc mật khẩu rồi tạo lại gói = tài khoản mới** (ID khác), không giữ ELO cũ.
  - Mật khẩu chung nghĩa là ai trong nhóm cũng vào được tài khoản của nhau. Chỉ dùng để test.
  - Admin: huy hiệu "👑 Admin" ở màn hình Tôi. Không có quyền sửa trận hay ELO của người khác.

### 10.2 Kết bạn
- Lần đầu kết bạn phải **ở gần nhau**: quét QR trên máy người kia, hoặc chọn từ danh sách "người chơi quanh đây" cùng WiFi.
- Bên kia nhận được **lời mời kết bạn** → Đồng ý / Từ chối. Chỉ khi đồng ý mới thành bạn (hai sự kiện có chữ ký của cả hai bên).
- Huỷ kết bạn: một bên ký sự kiện `Unfriend`, quyền xem mất từ thời điểm đó.

### 10.3 Tạo trận như phòng chờ (lobby)
1. Chủ trận chọn **Đơn / Đôi**, **Xếp hạng / Giao hữu**, chế độ **Quay tự động / Tự bấm điểm**.
2. Chủ trận **mời người chơi từ danh sách bạn bè**, không thêm được người lạ hay tên tự gõ. Chủ trận có thể **cùng chơi** (mời 1 người cho đơn, 3 người cho đôi) hoặc **chỉ làm trọng tài** (mời 2 hoặc 4 người). Người chơi trong trận không bắt buộc phải là bạn của nhau, chỉ cần là bạn của chủ trận.
3. Người được mời bấm **Tham gia** trên máy của họ, giống chấp nhận lời mời vào phòng.
4. Đủ người thì bắt đầu. Trận gắn chặt với các ID đã tham gia.

### 10.4 Kết thúc trận và ELO
- Hết trận: tỷ số + bên thắng được gửi tới máy mọi người trong trận. **Mỗi người bấm xác nhận** (hoặc Tranh chấp).
- Mỗi lời xác nhận kèm **ELO hiện tại của người đó** (có chữ ký). Đủ xác nhận của tất cả thì ELO của **từng ID trong trận** được cộng hoặc trừ theo công thức. Ai không có trong trận thì không bị ảnh hưởng.
- **Sổ ELO cá nhân dạng chuỗi:** mỗi người giữ chuỗi "ELO trước → trận → ELO sau", mắt xích sau nối với mắt xích trước. Bạn bè xem được thì kiểm tra lại được từng bước bằng công thức, nên không ai tự sửa ELO được. Cũng nhờ vậy không cần ai có toàn bộ dữ liệu cả thế giới để tính ELO.
- Một người không thể dùng cùng một mắt xích ELO để xác nhận hai trận khác nhau. Nếu xảy ra (ví dụ hai thiết bị của cùng tài khoản offline), trận sau phải xác nhận lại. Thứ tự ELO là thứ tự của chuỗi, **không dựa vào đồng hồ máy** (đồng hồ có thể sai).
- ELO đơn và ELO đôi là **hai chuỗi riêng**.
- Trận **Giao hữu**: vẫn lưu lịch sử, không tính ELO.

### 10.5 Ai xem được gì
| Dữ liệu | Ai xem được |
|---|---|
| Hồ sơ cơ bản (`Tên#TAG`, ảnh, hạng) | Bạn bè; người chơi chung trận; người đang xem được một trận có người đó (chỉ tên + ảnh) |
| Lịch sử đấu, chi tiết trận, bộ sưu tập ảnh, báo cáo | **Người chơi trong trận** + **bạn bè của bất kỳ người chơi nào trong trận** |
| Video gốc (khi chưa xoá) | Chỉ chủ trận (người khác chỉ thấy nhãn "Có video") |
| Sửa trận, thêm video, phân tích, xoá | **Chỉ chủ trận** |
| Thả cảm xúc, bình luận | Ai đang xem được trận |

- Máy chỉ **gửi dữ liệu cho máy có quyền xem**. Danh tính mỗi máy được xác thực bằng khoá khi kết nối, và kiểm tra theo danh sách bạn bè. Máy không có quyền thì không nhận được dữ liệu.
- Bảng xếp hạng = **bạn bè và bạn chung trận** (giống bảng xếp hạng bạn bè trong game). Bảng xếp hạng toàn cầu cần server nên không làm.

### 10.6 Giới hạn của mô hình không server (ghi nhận)
- Máy một người cần mở app **cùng WiFi** với bạn thì mới nhận được trận và ELO mới.
- Một ứng dụng bị sửa đổi có thể chuyển tiếp dữ liệu nó đã được xem cho người khác. Đây là giới hạn chung của mọi app (giống chụp màn hình), không phá được ELO hay quyền sửa vì có chữ ký.
- Huỷ kết bạn hoặc xoá ảnh: máy người kia **không nhận thêm** dữ liệu mới, và app trên máy họ sẽ xoá bản sao khi nhận sự kiện xoá. Nhưng không thể cưỡng chế xoá trên một máy không bao giờ mở lại app.
- Bảng xếp hạng bạn bè có thể **chậm cập nhật** với người chưa gặp cùng WiFi. Mỗi người trên bảng hiện "cập nhật lần cuối".

## 11. Quy tắc bổ sung sau rà soát (2026-12-21)

### 11.1 ELO phải ra **giống hệt nhau trên mọi máy**
- Bạn bè tự kiểm tra lại sổ ELO của nhau. Chỉ cần lệch 1 chữ số thập phân là báo "sai".
- Phép tính số thực (`powf`) có thể lệch ở chữ số cuối giữa chip ARM (điện thoại) và x86 (laptop). → **ELO lưu bằng số nguyên**, xác suất kỳ vọng tính bằng **bảng tra số nguyên cố định** (theo chênh lệch điểm), không dùng số thực.
- Mọi tham số (điểm khởi đầu, K, số trận xếp hạng ban đầu, ngưỡng hạng) nằm trong **bộ luật có số phiên bản** (`ruleset v1`). Mỗi trận ghi rõ dùng phiên bản nào. Đổi luật = phiên bản mới, không làm sai các trận cũ.
- Ngưỡng hạng (Bronze, Silver…) cố định theo phiên bản luật, giống nhau trên mọi máy.

### 11.2 Khoá kết quả sau khi xác nhận
- Khi đã đủ xác nhận và ELO đã tính, **tỷ số và người chơi bị khoá**. Chủ trận chỉ còn sửa được: ghi chú, video, ảnh, phân tích.
- Muốn đổi kết quả → chủ trận tạo **bản sửa kết quả**, mọi người xác nhận lại. ELO chỉ điều chỉnh bằng **mắt xích mới** trong chuỗi, không viết lại lịch sử.
- **Không xoá được trận xếp hạng đã tính ELO** (sẽ làm đứt chuỗi của người khác). Chỉ ẩn khỏi bảng tin của mình và xoá được ảnh/video.

### 11.3 Xoá dữ liệu
- Xoá ảnh/video = sự kiện `MediaDeleted` của chủ trận. Máy khác nhận được thì xoá file.
- Nhật ký chỉ thêm, không sửa, nên "xoá" là đánh dấu. Ảnh và video (nặng) thì xoá file thật.

### 11.4 Chứng minh "lúc quay không chạy AI" (thay cho cách cũ trong PLAN.md)
Vì app điện thoại giờ chứa model để phân tích trên máy:
- **Máy trạng thái của app:** khi đang `Recording`, lệnh bắt đầu phân tích bị **từ chối ở tầng logic**, không chỉ ẩn nút. Model **không được nạp vào bộ nhớ** cho tới khi người dùng bấm phân tích, và được giải phóng khi phân tích xong.
- Android: phân tích chạy trong **tiến trình riêng** (service process). iOS: chạy trong luồng riêng, chỉ khởi tạo khi được gọi.
- **Test tự động:** quay N phút → kiểm tra `INFERENCE_COUNT = 0`, model chưa từng nạp, không có tác vụ phân tích nào được tạo.
- Đang phân tích mà bấm quay trận mới → phân tích **tạm dừng**, lưu điểm dừng.

### 11.5 Trạm phân tích (laptop)
- Laptop là **thiết bị thứ hai của một tài khoản** (ví dụ tài khoản của bạn) và bật chế độ **"Trạm phân tích"**.
- Chỉ nhận phân tích cho trận mà **chủ trận chọn gửi** (có nút xác nhận), và chủ trận phải là **bạn bè** của chủ trạm.
- Video tạm bị xoá ngay sau khi phân tích. Trạm **không giữ** video hay ảnh gốc của người khác, chỉ trả kết quả về máy chủ trận.

### 11.6 Video quay bằng máy khác
- Chỉ chủ trận thêm được video vào trận. Nếu quay bằng máy của người khác (camera tốt hơn), người đó chuyển file cho chủ trận (qua app khi cùng WiFi, hoặc AirDrop/Zalo), rồi chủ trận bấm "Thêm video".
- Sau này có thể thêm quyền **"Cho phép người chơi X thêm video"** do chủ trận cấp, nếu cần.

### 11.7 Dung lượng trên điện thoại
- Nhật ký sự kiện (chữ) rất nhẹ: khoảng vài KB mỗi trận.
- Ảnh của bạn bè: chỉ tự tải ảnh thu nhỏ (~20KB/ảnh). Có cài đặt "Giới hạn bộ nhớ cho ảnh của bạn bè"; vượt giới hạn thì tự dọn ảnh gốc cũ (vẫn giữ ảnh thu nhỏ).

## 12. Một máy lo hết trận, tự đồng bộ qua Internet (2026-12-27, D23 + D24)

### 12.1 Trận đấu
- Chủ trận (người cầm máy, chơi hoặc làm trọng tài) chọn người → xếp đội → bấm điểm → **Lưu kết quả**. Máy khác không phải mở.
- Lưu là tính ELO. Bỏ các bước mời, tham gia, xác nhận, báo sai. Sự kiện loại đó trong dữ liệu cũ vẫn đọc được nhưng không còn tác dụng, trừ lời báo sai cũ: trận đó chưa tính ELO tới khi chủ trận sửa.
- Chủ trận sửa tỷ số hoặc xoá trận trong **24 giờ** kể từ lúc lưu (so theo giờ ghi trong sự kiện). Sau đó khoá. Người khác không sửa được (A6).
- Chỉ **bạn bè** mới ghi được tên nhau vào trận. Máy nhận bỏ trận do người lạ tự ghi tên mình vào (`State::may_enlist`, `sync::accept`).
- **Thứ tự ELO:** mọi trận xếp hạng có kết quả, xếp theo (giờ lưu, id). Hai máy cùng lưu lúc mất mạng thì khi đủ dữ liệu, máy nào cũng ra cùng số. Hệ quả: ELO đang hiện có thể đổi nhẹ khi một trận cũ về muộn.
- **Đánh đổi đã chấp nhận:** một người bạn có thể lưu trận không có thật. Mọi người nhìn thấy ai là chủ trận.

### 12.2 Tự đồng bộ
- 4 trạm Nostr công cộng (`sync::relay::RELAYS`), nối cùng lúc bằng WebSocket của trình duyệt/webview (`relay.js`), nên web, Android, iPhone, Windows chạy cùng một đường. Chỉ chạy khi app đang mở.
- **Khoá kênh** 32 byte nằm trong gói tài khoản đã mã hoá (`group.json`), giữ nguyên khi mở rộng gói. Từ đó suy ra khoá mã hoá (ChaCha20-Poly1305) và khoá ký (BIP340) chung của nhóm.
- Trạm thấy: địa chỉ IP, giờ gửi, cỡ khối. Trạm không thấy: tên, tỷ số, ai chơi với ai.
- Gói tin là loại 30078, tối đa khoảng 50 KB, gồm nhiều sự kiện đã ký. Máy nhận vẫn kiểm chữ ký từng sự kiện như khi nối thẳng.
- Mỗi máy nhớ trạm nào đã giữ sự kiện nào; 3 ngày đọc lại toàn bộ một lần để phát hiện trạm đã xoá gì rồi gửi bù. Sự kiện của người khác chờ 15–60 giây mới gửi hộ, để cả nhóm không cùng gửi trùng. Mỗi trạm tối đa 6 gói mỗi phút; kết quả trận gửi ngay, việc khác gom vài giây; trạm cấm thì nghỉ 10 phút rồi dài dần.
- **Không gửi:** ảnh, video, và việc riêng với người ngoài nhóm.
- **Giới hạn:** ai mở được gói (tức đoán ra mật khẩu nhóm) thì đọc và ghi được kênh này. Mật khẩu yếu = kênh yếu. Huỷ kết bạn trong nhóm chỉ ẩn dữ liệu trên giao diện, không thu hồi được khoá kênh.
- Tài khoản ngoài nhóm chưa có tự đồng bộ, dùng nối thẳng (WiFi/QR).
