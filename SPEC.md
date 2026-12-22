# Đặc tả bộ gõ Dokey Core

Tài liệu này mô tả **hành vi** của engine gõ tiếng Việt Dokey Core (`crates/dokey-core`, viết bằng Rust từ bản 0.6). Đặc tả được viết từ quy tắc chính tả tiếng Việt và quy ước Telex/VNI phổ biến (là kiến thức công khai). Đặc tả không dựa trên mã nguồn của bất kỳ bộ gõ nào khác.

## 1. Mô hình hoạt động

- Engine giữ **chuỗi phím thô** (`raw`) của từ đang gõ.
- Sau mỗi phím, engine **tính lại toàn bộ** từ hiển thị từ `raw`, theo cách thuần hàm: cùng một `raw` luôn cho cùng một kết quả.
- Kết quả trả cho nền tảng là một **phép sửa** gồm hai phần: số ký tự cần xoá, và đoạn văn bản cần chèn. Phép sửa được tính bằng phần đầu chung giữa từ đang hiển thị và từ mới.
- Nếu phép sửa chỉ là "chèn đúng phím vừa gõ", engine báo `handled = false`. Khi đó nền tảng để phím gốc đi qua, không gửi sự kiện tổng hợp. Cách này giảm số sự kiện phải gửi xuống mức tối thiểu.
- Các ký tự ngắt từ kết thúc từ hiện tại và đi qua nguyên vẹn. Ký tự ngắt gồm: khoảng trắng, dấu câu, Enter, Tab; ở chế độ Telex, chữ số cũng là ký tự ngắt.

## 2. Kiểu gõ

### Telex
| Phím | Tác dụng |
|---|---|
| `aa` `ee` `oo` | â ê ô (dấu mũ; phím sau có thể gõ cách xa nguyên âm, ví dụ `tienes` → tiến) |
| `aw` `ow` `uw` | ă ơ ư; `uow` → ươ |
| `w` đứng riêng | ư (ví dụ `nhw` → như) |
| `dd` | đ (chỉ áp dụng cho chữ d đứng đầu từ) |
| `s` `f` `r` `x` `j` | dấu sắc, huyền, hỏi, ngã, nặng |
| `z` | xoá dấu thanh |

### VNI
| Phím | Tác dụng |
|---|---|
| `1` `2` `3` `4` `5` | dấu sắc, huyền, hỏi, ngã, nặng |
| `6` | dấu mũ (â ê ô) |
| `7` | móc (ơ ư; `uo7` → ươ) |
| `8` | trăng (ă) |
| `9` | đ |
| `0` | xoá dấu thanh |

### Quy tắc chung
- **Gõ lặp để huỷ:** gõ lại đúng phím dấu vừa áp dụng sẽ bỏ dấu đó và in ra ký tự phím. Ví dụ: `aaa` → `aa`, `ass` → `as`, `ddd` → `dd`. Sau khi huỷ, phím đó được coi là chữ thường cho đến hết từ.
- **Đổi dấu thanh:** gõ phím thanh khác sẽ thay dấu thanh hiện có (`asf` → à).
- **Hoa thường:** giữ theo chữ cái gốc; phím dấu không ảnh hưởng hoa thường (`Aa` → Â, `DDuowngf` → Đường).

## 3. Kiểm tra chính tả và khôi phục

- Một âm tiết hợp lệ có dạng **phụ âm đầu + vần**. Danh sách phụ âm đầu và vần nằm ở `crates/dokey-core/src/vietnamese.rs`; tổng cộng 4.246 âm tiết chưa kể dấu thanh.
- Các ràng buộc chính tả được kiểm tra:
  - `gh`, `ngh` chỉ đứng trước e, ê, i;
  - `k` đứng trước e, ê, i, y; trong tên riêng còn đứng trước a, ă, â, o, ô, ơ (Bắc Kạn, Mê Kông, Kơ Tu). `k` không đứng trước u, ư, để `kW` không thành "kƯ";
  - `c`, `g`, `ng` không đứng trước e, ê, i;
  - `q` luôn đi cùng `u` (`qu`); sau `qu` chỉ có a, ă, â, e, ê, i, ơ, y và riêng vần `ôc` của chữ "quốc";
  - `gi` cộng vần bắt đầu bằng `i` thì bỏ bớt một chữ `i` (gì, gìn, giêng);
  - vần `iê` khi không có phụ âm đầu viết là `yê`.
- Vần kết thúc bằng phụ âm tắc (`c`, `ch`, `p`, `t`) chỉ nhận dấu sắc hoặc nặng.
- Khi hết từ mà âm tiết kết thúc bằng `c`, `ch`, `p`, `t` chưa có dấu thanh, engine hiển thị lại đúng các phím đã gõ: `data` không thành "dât", `root` không thành "rôt". Bấm Backspace ngay sau dấu cách thì từ được mở lại và vẫn thêm dấu được (`nuowc`, dấu cách, ⌫, `s` → "nước"). Phụ âm cuối `k` (Đăk) không theo quy tắc này.
- Một phím dấu chỉ được áp dụng nếu kết quả vẫn là **tiền tố của một âm tiết hợp lệ**. Nếu không, phím đó được in ra như chữ thường.
- Khi bật kiểm tra chính tả: nếu từ hiển thị không còn là tiền tố hợp lệ, engine hiển thị lại **đúng các phím đã gõ**. Nhờ vậy các từ tiếng Anh như `windows`, `master`, `chrome` được giữ nguyên.
- Khi kiểm tra chính tả bị tắt: phím dấu luôn được áp dụng nếu có nguyên âm đích.

## 4. Vị trí dấu thanh

Xét nhóm nguyên âm của âm tiết. Nhóm này không tính `u` trong `qu` và `i` trong `gi`, trừ khi sau `gi` không còn nguyên âm nào khác.

1. Nếu có nguyên âm mang dấu phụ (ă â ê ô ơ ư), dấu thanh đặt vào nguyên âm đó. Với `ươ`, dấu đặt vào `ơ`.
2. Nếu sau nhóm nguyên âm có phụ âm cuối, dấu đặt vào nguyên âm cuối của nhóm (toán, hoàn, huýt).
3. Nhóm có 3 nguyên âm: dấu đặt vào nguyên âm giữa (ngoài, xoáy).
4. Nhóm có 2 nguyên âm: dấu đặt vào nguyên âm đầu (mía, mùa, tay → táy). Riêng `oa`, `oe`, `uy` ở **kiểu mới** đặt vào nguyên âm sau (hoà, khoẻ, thuý); ở **kiểu cũ** đặt vào nguyên âm đầu (hòa, khỏe, thúy).
5. Nhóm có 1 nguyên âm: dấu đặt vào nguyên âm đó.

## 5. Phím xoá (Backspace)

- Backspace luôn chỉ bỏ **ký tự cuối** của từ đang hiển thị. Các chữ còn lại không bao giờ bị viết lại.
- Engine bỏ ký tự cuối khỏi từ đang hiển thị, rồi dựng lại `raw` từ phần còn lại theo cách gõ chuẩn của kiểu gõ đang dùng.
- Nếu từ dựng lại trùng với phần còn lại, nền tảng để phím Backspace đi qua.
- Nếu từ dựng lại chỉ khác phần còn lại ở **vị trí dấu thanh** (cùng số ký tự, bỏ dấu thanh đi thì giống nhau), engine trả về phép sửa để nền tảng thay chữ (`hoàn` ⌫ → hòa ở kiểu cũ). Xem mục 9.
- Mọi trường hợp khác (không dựng lại được, hoặc dựng lại ra chữ khác): phím Backspace đi qua và engine bắt đầu từ mới. Ví dụ: `twwo` hiển thị "two"; bấm ⌫ còn "tw", engine không biến nó thành "tư".

## 6. Bảng mã đầu ra

- **Unicode dựng sẵn (NFC):** mặc định.
- **Unicode tổ hợp:** chữ có dấu phụ dùng ký tự dựng sẵn; dấu thanh dùng ký tự kết hợp (U+0301, U+0300, U+0309, U+0303, U+0323).
- Các bảng mã cũ (TCVN3, VNI Windows, CP1258) được xử lý ở giai đoạn sau, theo bảng mã công bố của từng chuẩn.

## 7. Giao diện cho nền tảng (C API)

Khai báo đầy đủ ở `include/dokey/dokey.h`; phần cài đặt ở `crates/dokey-capi`. Chương trình Rust dùng thẳng `dokey_core::Engine`.

```c
dokey_engine* dokey_create(const dokey_options*);
void dokey_set_options(dokey_engine*, const dokey_options*);
void dokey_set_language(dokey_engine*, int language);          // tiếng Việt hoặc tiếng Hàn
int  dokey_key(dokey_engine*, uint32_t ch, dokey_edit* out);   // 1 = handled
void dokey_backspace(dokey_engine*);
int  dokey_backspace_edit(dokey_engine*, dokey_edit* out);     // mục 5 và 9
int  dokey_undo(dokey_engine*, dokey_edit* out);               // mục 9
void dokey_set_macros(dokey_engine*, const char* utf8_lines);  // mục 9
void dokey_reset(dokey_engine*);   // gọi khi click chuột, đổi ứng dụng, phím mũi tên…
void dokey_destroy(dokey_engine*);
const char* dokey_version(void);
```

- `ch` là một code point Unicode. Ký tự ngoài BMP (emoji) đi qua nguyên vẹn; `dokey_edit.text` là UTF-16.
- Mọi hàm nhận con trỏ engine `NULL` và khi đó không làm gì.

## 8. Lớp nền tảng macOS

Ứng dụng `apps/macos/` dùng API ở mục 7 theo các quy tắc sau.

- **Bắt phím:** một `CGEventTap` ở mức phiên (session), đặt ở đầu chuỗi, chạy trên run loop của một luồng riêng. Tap nhận: phím xuống, đổi phím bổ trợ, click chuột.
- **Ký tự gửi cho engine:** chuỗi Unicode của sự kiện phím theo bố cục bàn phím hiện tại, chỉ khi phím sinh đúng một ký tự in được và không có ⌘ ⌃ ⌥.
- **Kết quả `1`:** nuốt phím gốc; xoá `backspaces` ký tự rồi gửi `text`. Ứng dụng thường: xoá bằng phím Backspace. Trình duyệt và Electron/IDE: bôi đen bằng `backspaces` lần Shift+← rồi gõ `text` đè lên (trừ khi `text` rỗng hoặc dùng bảng mã tổ hợp). Gửi `text` bằng sự kiện phím mang chuỗi Unicode. Sự kiện được chèn bằng `CGEventTapPostEvent`, mang dấu `eventSourceUserData` riêng, và không mang cờ phím bổ trợ nào ngoài Shift của Shift+←.
- **Kết quả `0`:** để phím gốc đi qua.
- **Backspace:** gọi `dokey_backspace`, để phím đi qua.
- **Enter, Tab:** gửi cho engine như ký tự ngắt (`\r`, `\t`). Nếu engine sửa từ, gửi phép sửa (bỏ ký tự ngắt ở cuối), rồi gửi lại bản sao của phím gốc.
- **`dokey_reset`:** click chuột, phím mũi tên, Home, End, Page Up/Down, Esc, Forward Delete, phím tắt có ⌘ ⌃ ⌥, phím giữ (autorepeat), đổi ứng dụng, bật/tắt tiếng Việt.
- **Nhóm ứng dụng:** trình duyệt, Electron/IDE, thường (theo bundle id, và theo framework trong `Contents/Frameworks` với ứng dụng lạ). Hai nhóm đầu nhận mỗi sự kiện một ký tự UTF-16 (không tách cặp surrogate), có khoảng nghỉ sau mỗi phím và sau loạt Backspace. Nhóm thường nhận tối đa 20 ký tự mỗi sự kiện, không nghỉ.
- **Tap bị tắt** (`kCGEventTapDisabledByTimeout`, `kCGEventTapDisabledByUserInput`): bật lại ngay và bắt đầu từ mới. Bộ đếm giờ 2 giây kiểm tra lại.

## 9. Tính năng gõ bổ sung (0.4)

- **Mở lại từ vừa gõ:** gõ xong một từ và đúng một dấu cách, bấm Backspace thì từ đó được mở lại để thêm hoặc sửa dấu (`xin` ␣ ⌫ `f` → xìn). Gõ hai dấu cách, click chuột, bấm phím mũi tên hay đổi ứng dụng thì không mở lại.
- **Backspace đặt lại dấu thanh:** khi xoá một ký tự làm vị trí dấu thanh thay đổi, engine trả về phép sửa để nền tảng thay chữ, thay vì để Backspace đi qua (`hoàn` ⌫ → hòa ở kiểu cũ). Phép sửa này chỉ đổi chỗ dấu thanh, không đổi chữ nào khác (mục 5). API: `dokey_backspace_edit`.
- **ư + o → ươ:** "ư" đứng trước "o" và một phụ âm cuối (n, c, i, m, p, t) thì tự thành "ươ" (`uwon` → ươn, `dduwocj` → được).
- **Địa danh Tây Nguyên:** phụ âm đầu `kr` và vần `ăk`, `uk` (Đắk Lắk, Krông Búk). Như c/ch/p/t, phụ âm cuối `k` chỉ đi với dấu sắc và nặng.
- **Từ tiếng Anh có hai chữ cái liền nhau:** từ từ 4 phím trở lên, đã huỷ dấu thanh bằng phím lặp (`ss`, `rr`, `ff`) mà vẫn không phải tiếng Việt: nếu cặp phím lặp ở cuối từ hoặc đứng trước nguyên âm (hay `w`, `y`) thì khi kết thúc từ hiện lại đủ các phím đã gõ (`pass`, `message`, `different`, `password`). Nếu cặp phím lặp đứng trước phụ âm thì theo quy ước Telex, chỉ giữ một chữ (`tesst` → test, `marrketing` → marketing); muốn giữ hai chữ thì gõ ba lần (`offfline` → offline). Từ ngắn giữ quy ước Telex (`ass` → as).
- **Hoàn tác (Esc):** `dokey_undo` trả từ đang gõ về đúng các phím đã gõ (`tiếng` → tieesng) nếu từ có dấu; phần còn lại của từ được gõ nguyên văn.
- **Quick Telex** (tuỳ chọn `quick_telex`): ở đầu từ, `cc gg kk nn pp qq tt` → `ch gi kh ng ph qu th`.
- **Gõ tắt:** `dokey_set_macros` nhận các dòng `từ tắt = nội dung`. Khi gõ từ tắt rồi một ký tự ngắt từ, engine thay bằng nội dung và giữ ký tự ngắt. Viết hoa chữ đầu của từ tắt thì viết hoa chữ đầu nội dung; viết hoa cả từ tắt thì viết hoa toàn bộ.

### Lớp nền tảng macOS (bổ sung)

- Backspace không kèm phím bổ trợ gọi `dokey_backspace_edit`. Nếu có phép sửa, Dokey nuốt Backspace và gửi phép sửa.
- Esc gọi `dokey_undo` khi bật tuỳ chọn **Hoàn tác bằng Esc**; không có gì để hoàn tác thì Esc đi qua.
- Ô tìm kiếm Spotlight (nhận ra qua ứng dụng đang có focus theo Accessibility), Raycast và Alfred dùng cách gửi phím của trình duyệt.
- Cửa sổ trình duyệt có tiêu đề Google Docs/Sheets/Slides (tiếng Anh hoặc tiếng Việt) dùng: bôi đen rồi gõ đè, mỗi sự kiện một ký tự, nghỉ 2 ms mỗi phím và 6 ms trước chữ mới (gấp đôi khi bật chế độ máy chậm).
- Ứng dụng trong danh sách loại trừ luôn ở chế độ tiếng Anh. Bấm phím chuyển trong ứng dụng đó thì bỏ loại trừ.

## 10. Lớp nền tảng Windows: thứ tự phím

Ứng dụng `apps/windows/` bắt phím bằng `WH_KEYBOARD_LL` và gửi chữ bằng `SendInput` trên một luồng riêng. Phần quyết định thứ tự (`src/input.rs`) tuân theo các quy tắc sau.

- **Một việc đang chờ** tính từ lúc hook xếp phép sửa vào hàng đợi đến lúc sự kiện cuối của nó (mang dấu `dwExtraInfo` riêng) quay lại hook.
- **Trong lúc có việc đang chờ**, mọi phím người dùng bấm đều được xếp sau nó theo đúng thứ tự bấm: phím thường được phát lại, ký tự Unicode của chương trình khác (`VK_PACKET`) được phát lại dưới dạng Unicode, và Shift, Ctrl, Alt, Win được phát lại thành sự kiện nhấn/nhả riêng. Nhờ đó một phím tắt bấm ngay sau một từ vẫn là phím tắt, và phím xoá của Dokey không bị ghép với Ctrl vừa bấm.
- **Phím bổ trợ đã nhả trước khi được phát lại:** nếu phím nhả đi thẳng tới hệ thống (lúc không còn việc chờ), lần nhấn tương ứng đang nằm trong hàng đợi bị huỷ theo số thứ tự của việc, không theo thời gian.
- **Phím nhả** chỉ bị nuốt khi lần nhấn của nó bị nuốt và không có lần nhấn nào (kể cả phím lặp do giữ) đã đi qua; nếu không, hệ thống sẽ coi phím vẫn đang được giữ.
- **Hết giờ:** nếu sự kiện cuối không quay lại trong 400 ms, hook thôi chờ để bàn phím không bị giữ lại.
- **Chặn gợi ý tự hoàn thành:** trước các phím xoá, Dokey gõ một ký tự `·` rồi xoá thêm một lần. Khi cấu hình dùng phím Delete mà Shift đang được giữ, Dokey dùng `·` để không tạo ra Shift+Delete.
