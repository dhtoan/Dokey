# Dokey cho macOS

Ứng dụng bộ gõ tiếng Việt và tiếng Hàn trên thanh menu, viết bằng Rust + AppKit (qua các crate `objc2`), chạy trên lõi [Dokey Core](../../README.md).

- macOS 10.13 trở lên trên Intel; macOS 11 trở lên trên Apple Silicon (một tệp Universal).
- Giao diện dựng hoàn toàn bằng mã, không dùng storyboard hay xib.
- Gọi engine trực tiếp qua crate `dokey-core`, không qua API C.

> **Trạng thái bản 0.6.0.** Bản Rust là bản chuyển từng tệp từ mã Swift 0.5.4. Mã đã qua kiểm tra kiểu và Clippy cho cả hai kiến trúc và 109 bài test phần logic, và trên CI (macOS 15) đã liên kết được bản Universal, đóng gói `Dokey.app`, tạo `.dmg`, qua `Dokey --self-test` và vẽ được cả 5 trang bảng điều khiển ra ảnh. Phần **chưa chạy lần nào trên máy Mac thật** là biểu tượng thanh menu, event tap, quyền Trợ năng, gõ thật và tự cập nhật; vì vậy 0.6.0 đang phát hành ở dạng bản thử. Bảng đầy đủ: [README](../../README.md#đã-kiểm-chứng-đến-đâu).

## Build

Cần **Command Line Tools** (`xcode-select --install`) và **Rust** (cài bằng [rustup](https://rustup.rs)), không cần Xcode:

```bash
apps/macos/build.sh          # -> apps/macos/build/Dokey.app
apps/macos/build.sh --dmg    # thêm apps/macos/build/Dokey-<phiên bản>.dmg
```

Script chạy `cargo build --release -p dokey-macos` cho từng kiến trúc (`x86_64-apple-darwin` với `MACOSX_DEPLOYMENT_TARGET=10.13`, `aarch64-apple-darwin` với `11.0`; thiếu target nào thì tự `rustup target add`), gộp bằng `lipo`, dựng `Dokey.app`, vẽ biểu tượng (`Dokey --make-iconset`), ký ad-hoc, rồi chạy `Dokey --self-test`.

Biến môi trường: `VERSION` (mặc định là `version` trong `Cargo.toml` ở gốc repo), `BUILD` (mặc định là số commit), `ARCHS` (mặc định `"x86_64 arm64"`), `CARGO_TARGET_DIR`.

Trên máy không phải Mac vẫn kiểm tra được phần lớn mã:

```bash
cargo test -p dokey-macos                                   # phần không phụ thuộc AppKit, chạy trên mọi hệ điều hành
rustup target add aarch64-apple-darwin
cargo check -p dokey-macos --target aarch64-apple-darwin    # kiểm tra kiểu cho phần AppKit, không cần SDK của Apple
```

## Cài đặt và cấp quyền

1. Cài bằng script, macOS sẽ không hiện cảnh báo:
   ```bash
   bash install-macos.sh                                  # bản mới nhất (cần gh auth login)
   bash install-macos.sh ~/Downloads/Dokey-0.4.0.dmg      # file .dmg đã tải
   ```
   Script (`apps/macos/install.sh`, phát hành với tên `install-macos.sh`) cài vào `/Applications`, gỡ cờ cách ly rồi mở Dokey.
   Nếu kéo thả từ `.dmg` bằng tay: Dokey ký ad-hoc, chưa được Apple công chứng (notarize), nên lần đầu phải chuột phải vào Dokey.app, chọn **Open**. Hoặc chạy `xattr -dr com.apple.quarantine /Applications/Dokey.app`.
2. Dokey mở cửa sổ hướng dẫn cấp quyền **Trợ năng** (System Settings › Privacy & Security › Accessibility). Bật Dokey trong danh sách; Dokey tự nhận quyền, không cần mở lại.
3. Sau khi cập nhật bản mới mà không gõ được dấu: xoá Dokey khỏi danh sách Trợ năng rồi thêm lại. Mỗi bản ký ad-hoc có chữ ký khác nhau nên macOS coi là ứng dụng mới.

## Gõ nhanh (0.4)

| Tính năng | Cách dùng |
|---|---|
| Gõ tắt | Bảng điều khiển › **Gõ nhanh** › **Sửa danh sách…**: mỗi dòng `từ tắt = nội dung`. Gõ từ tắt rồi dấu cách. |
| Quick Telex | Bật trong trang **Gõ nhanh**: `cc` → ch, `gg` → gi, `kk` → kh, `nn` → ng, `pp` → ph, `qq` → qu, `tt` → th (đầu từ) |
| Hoàn tác bằng Esc | Bật trong trang **Gõ nhanh**: Esc trả từ đang gõ về đúng phím đã gõ |
| Mở lại từ | Gõ xong từ và dấu cách, bấm Backspace rồi gõ tiếp dấu (luôn bật) |
| Ứng dụng loại trừ | Thanh menu › **Không gõ tiếng Việt trong …**; bỏ hết trong trang **Ứng dụng** |
| Kiểm tra cập nhật | Thanh menu › **Kiểm tra cập nhật…**, nút trong trang Giới thiệu, hoặc tự kiểm tra mỗi ngày |

Spotlight, Raycast, Alfred và Google Docs/Sheets/Slides có cách gửi phím riêng (xem [SPEC.md](../../SPEC.md) mục 9).

## Chỉnh cách gửi phím và nhật ký gỡ lỗi

Không cần build lại; Dokey đọc các thông số này mỗi 2 giây:

```bash
# Ví dụ: chờ 5 ms trước chữ mới đầu tiên trong ứng dụng Electron
defaults write com.dhtoan.dokey.mac tuning -dict electron.settle -int 5000
defaults delete com.dhtoan.dokey.mac tuning            # về mặc định
defaults write com.dhtoan.dokey.mac debugLog -bool true   # ghi ~/Library/Logs/Dokey.log
```

Khoá có dạng `<nhóm>.<thông số>`, nhóm là `browser`, `electron` hoặc `normal`:
- `step`, `settle`, `tail`: thời gian chờ (micro giây) sau mỗi phím, trước chữ mới đầu tiên, sau chữ cuối;
- `units`: số ký tự tối đa mỗi sự kiện;
- `select`: 1 = bôi đen rồi gõ đè, 0 = Backspace;
- `textKey`: mã phím gắn vào chữ gửi đi, -1 = phím vừa gõ;
- `textUp`: 0 = chỉ gửi phím xuống.

Nhật ký có chứa các từ bạn gõ, chỉ nằm trên máy, mặc định tắt.

## Bảng điều khiển

Bấm vào Dokey.app (Finder, Launchpad, Spotlight), hoặc chọn **Mở bảng điều khiển…** trên thanh menu.

Thiết kế theo phong cách các tiện ích Mac hiện đại: nền tím violet, thẻ kính mờ, biểu tượng 3D bóng loáng vẽ bằng mã, nút tròn phát sáng ở đáy cửa sổ.

| Trang | Nội dung |
|---|---|
| Bảng điều khiển | Thẻ gọn: chế độ gõ (bấm để chuyển Anh/Việt), quyền Trợ năng, kiểu gõ, ứng dụng đang dùng (kèm biểu tượng), số từ đã thêm dấu; ô **Gõ thử**; nút tròn **Tắt/Bật** |
| Kiểu gõ | Telex/VNI, bảng mã, kiểm tra chính tả, kiểu đặt dấu, phím chuyển, ví dụ |
| Ứng dụng | Nhớ chế độ theo ứng dụng, tương thích máy chậm, khởi động cùng macOS |
| Giới thiệu | Phiên bản, bản quyền |

Khi Dokey tự chạy lúc đăng nhập, bảng điều khiển không hiện ra; Dokey chỉ nằm trên thanh menu. Khi cửa sổ đang mở, Dokey có biểu tượng trên Dock và trong ⌘-Tab.

`Dokey --render-panel <tiền tố>` vẽ năm trang ra `<tiền tố>-1.png` … `-5.png` để xem thiết kế mà không cần mở cửa sổ.

`Dokey --render-marketing docs/images` vẽ banner và ảnh chụp cửa sổ (có khung, bóng đổ, dữ liệu mẫu) dùng trong README.

## Menu

| Mục | Tác dụng |
|---|---|
| Gõ tiếng Việt | Bật/tắt. Biểu tượng: **V** (nền đặc) = tiếng Việt, **E** (viền) = tiếng Anh |
| Kiểu gõ | Telex hoặc VNI |
| Bảng mã | Unicode dựng sẵn hoặc Unicode tổ hợp |
| Kiểm tra chính tả | Giữ nguyên từ không phải tiếng Việt (`windows`, `chrome`) |
| Đặt dấu kiểu mới | hoà, khoẻ, thuý (tắt: hòa, khỏe, thúy) |
| Phím chuyển Anh/Việt | ⌃⇧ (bấm rồi thả, mặc định), ⌥Z, ⌃Space, ⌘⇧Space |
| Nhớ chế độ theo ứng dụng | Mỗi ứng dụng giữ chế độ Anh/Việt riêng |
| Tương thích máy chậm | Tăng khoảng nghỉ giữa các phím gửi đi |
| Khởi động cùng macOS | SMAppService trên macOS 13+, LaunchAgent trên bản cũ hơn |

## Cách hoạt động

```
phím ─▶ CGEventTap (session, luồng riêng) ─▶ Dokey::key()
                                         ├─ không đổi gì: để phím gốc đi qua
                                         └─ có sửa: nuốt phím gốc, gửi N Backspace + chữ mới (UTF-16)
```

- **Luồng riêng cho event tap.** Tap chạy trên run loop của một luồng riêng, nên menu hay cửa sổ đang mở không làm chậm việc gõ.
- **Thứ tự sự kiện.** Phím tổng hợp được chèn bằng `CGEventTapPostEvent` ngay sau tap. Chúng luôn đến ứng dụng trước phím tiếp theo của người dùng.
- **Bôi đen rồi gõ đè** (trình duyệt và Electron/IDE). Thay vì N lần Backspace, Dokey gửi N lần Shift+← rồi gõ chữ mới đè lên. Trình soạn thảo ProseMirror/Tiptap (ô chat của Claude, Notion…) bỏ qua Backspace tổng hợp, và thanh địa chỉ trình duyệt dùng mất một Backspace để xoá phần gợi ý. Bôi đen rồi gõ đè đúng trong cả hai trường hợp. Ứng dụng thường vẫn dùng Backspace (trong Terminal, Shift+← không bôi đen chữ).
- **Đánh dấu sự kiện của chính mình.** Mọi phím Dokey gửi đi mang giá trị `eventSourceUserData` riêng, nên tap không xử lý lại. Nguồn sự kiện ở trạng thái riêng (`privateState`) và cờ phím bị xoá, nên phím Shift đang giữ không biến Backspace thành Shift-Backspace.
- **Ba nhóm ứng dụng.** Dokey nhớ ứng dụng đang ở trước mỗi khi đổi ứng dụng, rồi phân loại theo bundle id. Với ứng dụng lạ, Dokey xem thư mục `Contents/Frameworks` có `Electron Framework.framework` hay framework Chromium không.

  | Nhóm | Ví dụ | Cách gửi phím |
  |---|---|---|
  | Trình duyệt | Chrome, Edge, Brave, Cốc Cốc, Arc, Firefox | Bôi đen rồi gõ đè, 1 ký tự mỗi sự kiện, nghỉ 1,5 ms mỗi phím và 4 ms trước khi gõ |
  | Electron/IDE | Claude, VS Code, Cursor, Slack, Zalo, JetBrains | Bôi đen rồi gõ đè, 1 ký tự mỗi sự kiện, nghỉ 1 ms và 3 ms |
  | Thường | TextEdit, Notes, Pages… | tối đa 20 ký tự mỗi sự kiện, không nghỉ |

  Bật **Tương thích máy chậm** để nhân đôi các khoảng nghỉ.
- **Từ mới.** Dokey gọi `Dokey::reset` khi: click chuột, phím mũi tên/Home/End/Page, Esc, Forward Delete, phím tắt có ⌘ ⌃ ⌥, đổi ứng dụng, và khi giữ phím (autorepeat).
- **Backspace** thường đi qua nguyên vẹn; engine cập nhật từ đang gõ (`Dokey::backspace_edit`). Khi dấu phải dời chỗ, Dokey nuốt phím và gửi lại phần chữ đã đổi.
- **Enter và Tab** kết thúc từ: nếu engine cần sửa từ (ví dụ `thuowr` → thuở), Dokey sửa trước rồi mới gửi lại phím Enter/Tab.
- **Watchdog.** Khi macOS tắt tap (`kCGEventTapDisabledByTimeout`), Dokey bật lại ngay trong callback. Một bộ đếm giờ 2 giây kiểm tra thêm, và tự tạo tap ngay khi người dùng vừa cấp quyền.

## Mã nguồn

Phần không phụ thuộc AppKit nằm ngay trong `src/` và có unit test chạy trên mọi hệ điều hành. Phần gọi AppKit nằm trong `src/mac/` và chỉ được biên dịch cho macOS.

| Tệp | Nội dung |
|---|---|
| `src/main.rs` | Điểm vào; trên hệ điều hành khác chỉ in thông báo rồi thoát |
| `src/engine.rs` | Lớp bọc Dokey Core, an toàn khi dùng từ nhiều luồng |
| `src/tap_logic.rs` | Quyết định cho từng phím: để đi qua, nuốt, hay thay bằng chữ mới |
| `src/delivery.rs` | Lập kế hoạch gửi phím tổng hợp: Backspace hay bôi đen, chia chữ theo sự kiện, khoảng nghỉ |
| `src/apps.rs` | Phân loại trình duyệt / Electron / thường, khoảng nghỉ, quy tắc theo trang web |
| `src/keys.rs` | Mã phím, phím chuyển |
| `src/prefs.rs` | Tên khoá tuỳ chọn và giá trị mặc định |
| `src/release.rs`, `src/json.rs` | Đọc thông tin bản phát hành từ GitHub, so sánh phiên bản |
| `src/launch_agent.rs` | Tệp LaunchAgent cho macOS trước 13 |
| `src/l10n.rs` | Chuỗi giao diện tiếng Việt / tiếng Hàn |
| `src/self_checks.rs`, `src/text_box.rs` | Các phép thử của `--self-test` không cần hệ thống |
| `src/mac/tap.rs` | Event tap, gửi phím tổng hợp |
| `src/mac/app_delegate.rs` | Thanh menu, chế độ theo ứng dụng, watchdog |
| `src/mac/control_panel.rs` | Cửa sổ bảng điều khiển |
| `src/mac/controls.rs` | Nút gạt, nút tròn, thanh bên… vẽ bằng mã |
| `src/mac/macro_editor.rs` | Cửa sổ sửa danh sách gõ tắt |
| `src/mac/updater.rs` | Kiểm tra và cài bản mới từ GitHub Releases |
| `src/mac/marketing.rs` | Vẽ banner và ảnh chụp cho README |
| `src/mac/settings.rs` | Tuỳ chọn người dùng (UserDefaults) |
| `src/mac/permission.rs` | Cửa sổ hướng dẫn cấp quyền Trợ năng |
| `src/mac/login_item.rs` | Khởi động cùng macOS |
| `src/mac/status_icon.rs` | Biểu tượng V/E trên thanh menu, vẽ bằng mã |
| `src/mac/self_test.rs` | `Dokey --self-test`, chạy trong CI; `Dokey --render-panel` |
| `src/mac/app_icon.rs` | Vẽ biểu tượng ứng dụng (`Dokey --make-iconset`) |
| `src/mac/bitmap.rs`, `src/mac/ax.rs`, `src/mac/util.rs` | Hàm dùng chung: vẽ ra PNG, đọc Accessibility, tiện ích AppKit |

© 2026 Do Huy Toan. All rights reserved.
