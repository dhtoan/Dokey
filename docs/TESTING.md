# Dokey: đã kiểm thử đến đâu

Trang này ghi lại trung thực những gì đã và chưa được kiểm thử, kể cả các lỗi đã gặp và cách sửa.

## Bản 0.6 (viết lại bằng Rust)

### Cách chạy

```bash
cargo test -p dokey-core -p dokey-capi -p dokey-cli   # lõi gõ, API C, công cụ dòng lệnh
cargo test -p dokey-windows                            # ứng dụng Windows, gồm bộ mô phỏng bàn phím
cargo test -p dokey-macos                              # phần logic của ứng dụng macOS
apps/windows/tests/e2e.ps1 -Exe <Dokey.exe>            # gõ thật bằng SendInput (CI, hoặc máy không chạy Dokey khác)
```

### Các lớp kiểm thử

| Lớp | Ở đâu | Kiểm tra gì |
|---|---|---|
| Hồi quy | `crates/dokey-core/tests/engine.rs` | Ca viết tay (159), sửa chữ và Backspace (42), 1.171 từ tiếng Anh/lập trình phải giữ nguyên và 33 câu tiếng Việt gõ Telex (`tests/data`). 1.102 từ giữ nguyên; 69 từ là âm tiết tiếng Việt, liệt kê trong `english_known.txt` |
| Khứ hồi | `tests/engine.rs`, `tests/properties.rs` | Sinh toàn bộ 4.246 âm tiết với mọi thanh hợp lệ, gõ bằng Telex (19.274 phép kiểm) và VNI (19.490), kiểu dấu cũ (38.548), chữ hoa (77.096), phím dấu gõ trước phụ âm cuối (20.982). Âm tiết kết thúc bằng c, ch, p, t gõ thiếu dấu thanh phải trả lại đúng phím đã gõ khi hết từ, và giữ nguyên dấu mũ khi tắt kiểm tra chính tả (4.296) |
| Bộ chuẩn 0.5.4 | `tests/golden.rs`, `tests/data/golden_0.5.4.txt` | 4.000 chuỗi phím với đủ tổ hợp tuỳ chọn (kiểu gõ, bảng mã, kiểu dấu, chính tả, Quick Telex, tiếng Hàn, gõ tắt). Mỗi dòng lưu mã băm của toàn bộ câu trả lời từng phím do lõi C++ 0.5.4 đưa ra; lõi Rust phải cho đúng mã băm đó. Từ 0.6.1, 17 chuỗi được trả lời khác có chủ ý (quốc, `k` trong tên riêng, âm tiết tắc thiếu dấu); chúng nằm trong `tests/data/golden_changed.txt` kèm mã băm mới, và bài test báo lỗi nếu một chuỗi ngoài danh sách đó đổi. Các chuỗi rơi vào lỗi Backspace (mục dưới) không nằm trong bộ chuẩn |
| Fuzz đối chiếu | Chạy một lần khi viết lại, không nằm trong repo | Lõi C++ 0.5.4 (biên dịch bằng clang++) và lõi Rust nhận cùng 5,5 triệu chuỗi phím ngẫu nhiên gồm phím thường, Backspace, hoàn tác, đặt lại. 7.574 chuỗi cho kết quả khác; tất cả cùng một dạng: lõi C++ trả về phép sửa cho Backspace làm đổi chữ, lõi Rust để phím đi qua. Không có khác biệt nào khác. Bộ sinh chỉ dùng ký tự trong BMP |
| Bất biến | `tests/properties.rs` | 20.000 phiên gõ ngẫu nhiên: áp dụng từng phép sửa lên một "màn hình" giả, chữ trên màn hình phải luôn trùng với chữ lõi đang nhớ. Backspace chỉ bỏ ký tự cuối. Chữ viết khác và emoji đi qua nguyên vẹn. Chuỗi dài không làm lõi sai |
| Tiếng Hàn | `tests/hangul.rs` | Ghép âm tiết 2-beolsik (33.117 phép kiểm), 20.000 phép kiểm bất biến, từ dài |
| API C | `crates/dokey-capi` | Gọi qua con trỏ như một chương trình C: con trỏ `NULL`, UTF-16, gõ tắt, phiên bản |
| Mô phỏng bàn phím Windows | `apps/windows/src/input_tests.rs` | Xem mục dưới |
| Bảng điều khiển Windows | `apps/windows/src/panel.rs` | Dựng cửa sổ ẩn, xử lý thông điệp, tách chữ. `Dokey.exe --render-panel` vẽ 10 trang ra ảnh để so với bản trước |
| Tự cập nhật Windows | `apps/windows/src/release.rs`, `updater.rs` | Đọc JSON bản phát hành (kể cả dữ liệu ngẫu nhiên và dữ liệu hỏng), so phiên bản, SHA-256, đọc phiên bản trong tệp `.exe` |
| Gõ thật trên macOS | `apps/macos/tests/typing-ci.sh`, `keys.swift` | Xem mục "Bài gõ thật trên macOS" |
| Gõ thật | `apps/windows/tests/e2e.ps1` | `SendInput` vào Notepad, ô nhập thường, ô có gợi ý, ô soạn thảo kiểu Gmail, thanh địa chỉ thật của Chrome và Edge; gõ thường và gõ hết tốc độ |

### Bộ mô phỏng bàn phím Windows

Logic của hook (`src/input.rs`) không gọi Win32 mà đi qua một trait, nên bài test thay Windows bằng một mô hình:

- **Bàn phím ảo** theo bố cục US: phím nhấn, phím nhả, phím lặp do giữ, Shift trái/phải, Ctrl, Alt, Win, CapsLock.
- **Ô nhập** có con trỏ, vùng bôi đen và gợi ý tự hoàn thành (như thanh địa chỉ), ghi lại cả các lệnh nhận được (Ctrl+S, Shift+Enter, Ctrl+Backspace…).
- **Luồng gửi** thực hiện từng lần `SendInput` một, có thể bị làm chậm 0, vài hoặc rất nhiều bước so với người gõ.
- **Người gõ** sinh ngẫu nhiên: gõ chồng phím (phím sau nhấn khi phím trước chưa nhả), tổ hợp phím tắt, giữ phím, click chuột, ký tự do chương trình khác gửi tới.

Ba bài chạy số lượng lớn:

| Bài | Yêu cầu | Quy mô |
|---|---|---|
| `a_slow_sender_changes_nothing` | Với cùng một chuỗi phím, kết quả khi luồng gửi bị làm chậm phải trùng kết quả khi gửi tức thời: cùng chữ, cùng lệnh | 6.000 kịch bản × 3 mức chậm |
| `the_pipeline_matches_the_engine` | Chữ trong ô nhập phải trùng với chữ lõi gõ tính ra cho cùng chuỗi phím | 3.000 hạt giống × 2 |
| `random_key_events_never_break_the_hook` | Chuỗi sự kiện bất kỳ (kể cả vô lý) không làm hook kẹt, không để phím bị giữ | 3.000 hạt giống |

**Kiểm tra ngược:** tắt cơ chế xếp hàng phím bổ trợ (tức là quay về cách làm của 0.5.4) thì 6 bài mô phỏng báo lỗi, ví dụ Ctrl+V thành chữ "v". Điều này cho thấy bộ mô phỏng bắt được đúng loại lỗi nó sinh ra để bắt.

Các lỗi bộ mô phỏng tìm ra được liệt kê ở [README](../README.md#lỗi-tìm-thấy-và-đã-sửa). Bộ mô phỏng là một mô hình, không phải Windows: nó không thay được bài gõ thật trên CI và việc gõ tay hằng ngày.

### Kết quả với mã 0.6.0

Bảng trạng thái nằm ở [README](../README.md#đã-kiểm-chứng-đến-đâu). Tóm tắt: lõi gõ và ứng dụng Windows đã qua toàn bộ test trên một máy Windows 11 x64 và trên GitHub Actions; ở đó các bản build MSVC, bài gõ thật bằng `SendInput` và bộ cài cũng đã qua. Bản macOS đã build, đóng gói, qua `--self-test` và vẽ được bảng điều khiển ra ảnh trên GitHub Actions (macOS 15), nhưng với mã 0.6.0 chưa có bài gõ thật nào trên macOS. Từ 0.6.1, event tap và việc gõ được kiểm bằng bài `typing-ci.sh` (mục "Bài gõ thật trên macOS" bên dưới); biểu tượng thanh menu, hộp thoại xin quyền Trợ năng và bước tự cập nhật vẫn chưa có người kiểm trên máy Mac thật.

### Bài gõ thật mọi kiểu gõ (`typing-matrix.ps1`)

`apps/windows/tests/typing-matrix.ps1` mở một ô nhập riêng, chạy `Dokey.exe` với một khoá registry tạm (thiết lập của người dùng không bị đụng tới) rồi gõ bằng `SendInput` qua 12 nhóm: chế độ tiếng Anh (đối chứng), Telex, Telex kiểu dấu cũ, Telex tắt kiểm tra chính tả, Quick Telex, hoàn tác bằng Esc, gõ tắt, VNI, VNI kiểu dấu cũ, tiếng Hàn, đổi chế độ bằng Ctrl+Shift, và 33 câu của `vietnamese_telex.txt`. Mỗi ca được gõ ở 20 ms và 0 ms mỗi phím; ca chỉ gồm chữ thường còn được gõ chồng phím. Kết quả mong đợi được viết tay và đối chiếu với `dokey-cli`.

```powershell
cargo build --release -p dokey-windows -p dokey-cli
.\apps\windows\tests\typing-matrix.ps1 -Exe .\target\release\Dokey.exe -Cli .\target\release\dokey-cli.exe -Corpus .\crates\dokey-core\tests\data\vietnamese_telex.txt -CloseRunning
```

Trong lúc bài chạy không được chạm bàn phím và chuột. `-CloseRunning` đóng Dokey đang chạy và mở lại khi xong. Kết quả với mã 0.6.1 trên một máy Windows 11 x64: 338 ca, 0 lỗi. Lần chạy đầu với bản 0.6.0 báo 8 lượt gõ sai ở 3 ca; cả 3 là lỗi của chính bài test (kỳ vọng viết sai, hoặc thiếu dấu cách kết thúc từ), không phải của Dokey. Bài này chưa nằm trong CI.

### Bài gõ thật trên macOS (`typing-ci.sh`)

`apps/macos/tests/typing-ci.sh` biên dịch một trình gửi phím nhỏ (`keys.swift`), mở TextEdit, chạy `Dokey.app` rồi gõ 20 ca qua ba vòng: Telex (15 ca: chữ thường, chữ hoa, Backspace giữa từ, từ tiếng Anh phải giữ nguyên, "quốc", "Bắc Kạn"), VNI (4 ca) và chế độ tiếng Anh (1 ca). Phím được gửi ở tầng HID (`CGEventPost`), nên đi qua event tap của Dokey như phím gõ tay; chữ được đọc lại qua Accessibility (`AXValue` của ô đang nhận phím), hoặc qua clipboard nếu cách đó không được. Trước khi chạy Dokey, bài gõ một lần đối chứng: không có Dokey thì phím phải hiện nguyên.

```bash
apps/macos/build.sh
bash apps/macos/tests/typing-ci.sh apps/macos/build/Dokey.app
```

Tiến trình chạy bài cần quyền Trợ năng; máy macOS của GitHub Actions cấp sẵn. Mã thoát: 0 là qua, 1 là Dokey gõ sai, 3 là máy không chạy được bài (không có quyền, hoặc phím không tới TextEdit). Trong CI, mã 3 chỉ ghi cảnh báo.

Kết quả với mã 0.6.1 trên máy của GitHub (macOS 15 (máy Intel)): 20/20, cả với ứng dụng build từ mã nguồn lẫn `Dokey.app` lấy từ tệp `Dokey-0.6.1.dmg` đã phát hành. Trên máy Apple Silicon (macOS 15) mới có một lượt, với phiên bản đầu của bài test và ứng dụng build từ mã nguồn: 12/13 ca, ca chữ hoa sai vì lý do nêu ngay dưới đây (máy Intel sai y hệt với phiên bản đó). Bài đã sửa chưa chạy lại được trên Apple Silicon vì GitHub thiếu máy arm64 vào ngày phát hành; trên macOS 26 bài cũng chưa chạy trọn lần nào.

Hai điều rút ra khi dựng bài này, đều là của bài test chứ không phải của Dokey: chữ hoa phải được gửi kèm phím Shift thật (một phím chỉ mang cờ Shift tới event tap với kiểu hoa/thường của phím trước nó), và trên macOS 26 không đọc được clipboard từ tiến trình chạy nền.

Bài này không thay được người dùng thật: nó không bấm vào biểu tượng trên thanh menu, không dùng bảng điều khiển bằng chuột, không đi qua hộp thoại xin quyền Trợ năng và không chạy bước tự cập nhật.

### Hạn chế đã biết

- Bấm CapsLock đúng lúc Dokey đang sửa chữ (trong vài mili giây) chưa được xếp hàng như Shift/Ctrl/Alt; các bài ngẫu nhiên có luồng gửi chậm không sinh trường hợp này.
- Không gõ được vào cửa sổ chạy quyền Administrator khi Dokey chạy quyền thường (Windows chặn, UIPI).

## macOS (các bản 0.3 – 0.5, viết bằng Swift)

Bảng dưới đây là kết quả gõ thật của các bản trước 0.6. Cách gửi phím không đổi trong bản Rust, nhưng các mục này chưa được chạy lại với mã 0.6.0.

| Hạng mục | Trạng thái |
|---|---|
| `build.sh` tạo `Dokey.app` Universal (x86_64 + arm64) và `.dmg` trên MacBook Intel, macOS 14, chỉ có Command Line Tools | ✅ Đã chạy |
| `Dokey --self-test`: gọi engine qua API C từ Swift (Telex, VNI, giữ từ tiếng Anh, tự sửa cuối từ, kiểu dấu cũ), phân loại ứng dụng, vẽ biểu tượng | ✅ Chạy trong mỗi lần build và trên CI (macOS 15, Apple Silicon) |
| Ứng dụng khởi động và chạy không lỗi khi chưa có quyền Trợ năng; các trang của bảng điều khiển được vẽ ra ảnh để xem lại (`Dokey --render-panel`) | ✅ Máy Intel, macOS 14 |
| Gõ bằng bản 0.3.0 (có quyền Trợ năng), phím giả lập ở mức HID, 8–120 ms/phím, đọc lại chữ: TextEdit, Terminal, textarea và contenteditable trong Edge | ✅ Đúng hết (`Hãy Việt tiếng đường người`) |
| Bản 0.3.0 trong trình soạn thảo ProseMirror (trên Edge) và thanh địa chỉ Edge | ❌ Lỗi: ProseMirror bỏ qua Backspace tổng hợp (`Hayãy`); thanh địa chỉ đôi khi ra `Haãy` |
| Cách gửi phím của 0.3.1 (bôi đen rồi gõ đè), thử bằng chuỗi sự kiện y hệt: ProseMirror, textarea, contenteditable, thanh địa chỉ Edge | ✅ Đúng hết (`Hãy`) |
| Bản 0.3.1 cài vào `/Applications`, có quyền Trợ năng, gõ giả lập 8–80 ms/phím: TextEdit, textarea và contenteditable trên Edge | ✅ Đúng hết (`Hãy Việt tiếng đường người thuở windows`) |
| Bản 0.3.1 trong ProseMirror trên Edge | ✅ 6/7 lượt đúng hết. Lượt sai: từ đầu tiên ngay sau khi trang vừa tải (lúc đó trình duyệt chưa phát `beforeinput` cho cả chữ thường); từ thứ hai trở đi luôn đúng |
| Bản 0.3.1 ở thanh địa chỉ Edge | ⚠️ Mới đọc lại được một lần (`Việt Nam`, đúng); cách đọc tự động chưa tin cậy |
| Bản 0.3.1 (không chờ giữa các phím) gõ thật trong ô chat Claude Desktop | ✅ Câu dài có `chữ thì còn mỗi Hãy khảo cách của` ra đúng hết, đối chiếu với nhật ký Dokey |
| `install-macos.sh` với `.dmg` mang cờ cách ly như tải từ trình duyệt | ✅ Cài xong không còn cờ cách ly, không cảnh báo |
| Gõ nhanh, phím nguyên âm chưa nhả khi bấm phím dấu (`Haxy`, `maf`) trong ô chat Claude Desktop | ✅ Sau khi đổi mã phím: `Hãy hãy mà và hãy mà ô kìa…` đúng hết (trước đó `Hy`, `m`) |
| Chrome | ❌ Chưa thử trực tiếp |
| Tiếng Hàn (두벌식) trong VS Code 1.144 (Electron), gõ giả lập ở mức HID | ✅ Trình soạn thảo: đúng hết ở 90, 25 và 10 ms/phím. Ô chat: đúng hết ở 90 và 25 ms/phím. Terminal tích hợp (zsh): đúng ở 25, 40 và 90 ms/phím; ⚠️ lỗi ở 10–15 ms/phím (nhanh hơn người gõ thật) |
| Chống nhảy chữ trên máy chậm (MacBook Pro 2015, 8 GB RAM) | ❌ Chưa kiểm thử. Khoảng nghỉ hiện tại là ước lượng ban đầu, sẽ chỉnh theo kết quả gõ thật |
| Chạy trên macOS 10.13 – 10.15 và trên máy Apple Silicon thật | ❌ Chưa kiểm thử. Bản build có thư viện Swift cho macOS cũ, nhưng chưa thử trên máy thật |
| Khởi động cùng macOS, nhớ chế độ theo ứng dụng, các phím chuyển | ❌ Chưa kiểm thử bằng tay |

Hạn chế đã biết: trong ứng dụng Electron có cửa sổ dòng lệnh (terminal của VS Code), Shift+← không bôi đen chữ, nên có thể gõ sai dấu ở đó. Với bảng mã Unicode tổ hợp, Dokey vẫn dùng Backspace.
| Bảng điều khiển 0.3.3 / 0.3.4 | ✅ Vẽ ra ảnh bằng `Dokey --render-marketing` (ảnh trong `docs/images/`); chưa thử trên macOS 10.13–10.15 |
| 0.4: mở lại từ, Backspace đặt lại dấu, ư+o → ươ, Đắk Lắk, gõ tắt, Quick Telex, hoàn tác (lõi) | ✅ Bài kiểm thử tự động `editing_features` trong `crates/dokey-core/tests/engine.rs` và các bài của `crates/dokey-capi` |
| 0.4: bộ hồi quy 1.171 từ tiếng Anh/lập trình + 30 câu tiếng Việt | ✅ `corpus`; 1.102 từ giữ nguyên, 69 từ là âm tiết tiếng Việt (liệt kê trong `crates/dokey-core/tests/data/english_known.txt`) |
| Phím dấu gõ đôi giữa từ theo quy ước Telex (`tesst` → test, `marrketing` → marketing), đồng thời giữ chữ đôi tiếng Anh trước nguyên âm và ở cuối từ (`message`, `pass`) | ✅ `editing_features` và `corpus`; quét 12.518 từ có `ss/ff/rr` trong từ điển macOS: chữ đôi trước phụ âm (`offline`, `passport`) cần gõ ba lần (`offfline`) |
| Tự cập nhật (0.5.1): bản thử 0.4.9 chạy `--check-updates`, đọc bản v0.5.0 thật trên GitHub, hiện ghi chú phát hành, tải `.dmg`, kiểm tra SHA-256 và chữ ký, thay ứng dụng rồi tự mở lại | ✅ Máy Intel, macOS 14. Thông báo nền (UNUserNotificationCenter) chưa thử bằng tay |
| 0.4 trên macOS: Backspace và Esc qua event tap, Spotlight, Google Docs, kiểm tra cập nhật | ❌ Chưa gõ thử thật (cần cài bản mới và cấp lại quyền Trợ năng) |

