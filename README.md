<div align="center">

<img src="docs/images/hero.webp" alt="Dokey: bộ gõ tiếng Việt cho macOS và Windows. Gõ đúng ngay lần đầu, không nhảy chữ, không mất chữ" width="100%">

<br>

[![CI](https://github.com/dhtoan/Dokey/actions/workflows/ci.yml/badge.svg)](https://github.com/dhtoan/Dokey/actions/workflows/ci.yml)
[![Bản phát hành](https://img.shields.io/github/v/release/dhtoan/Dokey?label=b%E1%BA%A3n%20ph%C3%A1t%20h%C3%A0nh&color=A855F7)](https://github.com/dhtoan/Dokey/releases/latest)
![macOS](https://img.shields.io/badge/macOS-10.13%2B-111111?logo=apple&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-1.85%2B-000000?logo=rust&logoColor=white)
![Lõi gõ](https://img.shields.io/badge/l%C3%B5i%20g%C3%B5-0%20th%C6%B0%20vi%E1%BB%87n%20ngo%C3%A0i%20%C2%B7%20kh%C3%B4ng%20unsafe-2EA44F)
[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.23888629.svg)](https://doi.org/10.5281/zenodo.23888629)
[![Giấy phép](https://img.shields.io/badge/gi%E1%BA%A5y%20ph%C3%A9p-%C4%91%E1%BB%99c%20quy%E1%BB%81n-B91C1C)](LICENSE)

# Dokey

### Bộ gõ tiếng Việt cho macOS và Windows. Gõ đúng ngay lần đầu, ở mọi ứng dụng.

[![Tiếng Việt](https://img.shields.io/badge/Ng%C3%B4n_ng%E1%BB%AF-Ti%E1%BA%BFng_Vi%E1%BB%87t-DA251D)](README.md)
[![English](https://img.shields.io/badge/Language-English-1F6FEB)](README.en.md)
[![한국어](https://img.shields.io/badge/%EC%96%B8%EC%96%B4-%ED%95%9C%EA%B5%AD%EC%96%B4-0F766E)](README.ko.md)

[**Tải về**](#tải-về) &nbsp;·&nbsp; [Tính năng](#tính-năng) &nbsp;·&nbsp; [Có gì mới ở 0.6](#dokey-06-viết-lại-bằng-rust) &nbsp;·&nbsp; [Kiểm thử](#chất-lượng-và-kiểm-thử) &nbsp;·&nbsp; [Nhà phát triển](#dành-cho-nhà-phát-triển) &nbsp;·&nbsp; [Ủng hộ](#đồng-hành-cùng-dokey)

</div>

---

**Dokey** là bộ gõ tiếng Việt miễn phí cho **macOS** (Intel và Apple Silicon) và **Windows 10/11**, hỗ trợ **Telex** và **VNI**, có thêm gõ tiếng Hàn 2-beolsik (thử nghiệm). Sau mỗi phím, Dokey dựng lại cả từ từ chuỗi phím đã gõ và đối chiếu với 4.246 âm tiết tiếng Việt, nên chữ trên màn hình luôn khớp với những gì bạn gõ, kể cả trong Chrome, Edge, Claude và các ứng dụng Electron.

Từ bản 0.6, toàn bộ Dokey được viết bằng **Rust**: lõi gõ, ứng dụng Windows và ứng dụng macOS dùng chung một workspace, một bộ kiểm thử.

> [!NOTE]
> **0.6.1 là bản chính thức.** Dokey 0.6 được viết lại hoàn toàn bằng Rust, và người đang dùng 0.5.4 sẽ được mời cập nhật ngay trong ứng dụng. Trước khi phát hành, chính các tệp cài đặt đã đăng được gõ thử bằng phím thật: bản Windows qua 338 ca trên Windows 11, bản macOS qua 20 ca trong TextEdit trên macOS 15 (máy Intel). Riêng trên Mac, phần gõ mới được kiểm tự động trên máy của GitHub, chưa có người dùng hằng ngày, và trên máy Apple Silicon mới có một lượt chạy chưa trọn vẹn; nếu gặp lỗi, xin [báo ở Issues](https://github.com/dhtoan/Dokey/issues). Chi tiết ở mục [Đã kiểm chứng đến đâu](#đã-kiểm-chứng-đến-đâu).

<table>
<tr>
<td align="center" width="25%"><b>4.246</b><br><sub>âm tiết tiếng Việt<br>đối chiếu sau mỗi phím</sub></td>
<td align="center" width="25%"><b>179.686</b><br><sub>phép kiểm khứ hồi<br>Telex và VNI</sub></td>
<td align="center" width="25%"><b>5,5 triệu</b><br><sub>chuỗi phím ngẫu nhiên<br>so từng phím với lõi 0.5.4</sub></td>
<td align="center" width="25%"><b>0</b><br><sub>thư viện ngoài<br>trong lõi gõ</sub></td>
</tr>
</table>

<div align="center">
<img src="docs/images/dashboard.png" alt="Bảng điều khiển Dokey trên macOS" width="88%">
</div>

## Tải về

| Nền tảng | Yêu cầu | Cài đặt |
|---|---|---|
| **macOS** | Intel từ macOS 10.13, Apple Silicon từ macOS 11 | [Lệnh cài một dòng](#macos) hoặc `Dokey-<phiên bản>.dmg` |
| **Windows** | Windows 10/11, x86, x64 hoặc ARM64 | `Dokey-<phiên bản>-Windows-Setup.exe` |

Tất cả nằm ở trang [Releases](https://github.com/dhtoan/Dokey/releases/latest). Mỗi bản phát hành có tệp `SHA256SUMS.txt` để bạn đối chiếu tệp tải về.

## Vì sao có Dokey

<div align="center">
<img src="docs/images/engine.webp" alt="Chuỗi phím dduowngf đi qua Dokey Core và thành chữ đường" width="100%">
</div>

Gõ tiếng Việt trên máy tính vẫn hay gặp vài lỗi khó chịu: chữ nhảy trong Chrome, mất chữ trong ô chat của ứng dụng Electron, từ tiếng Anh bị thêm dấu, chữ trên màn hình lệch với những gì bộ gõ đang nhớ. Dokey được viết từ đầu để xử lý các lỗi đó ở gốc.

| Vấn đề thường gặp | Cách Dokey giải quyết |
|---|---|
| Nhảy chữ, lặp chữ khi gõ nhanh | Phím sửa chữ được chèn ngay tại nơi bắt phím. Phím bạn gõ tiếp, kể cả Shift, Ctrl và Alt, được xếp sau chữ của Dokey theo đúng thứ tự |
| Mất chữ trong Claude, Notion, thanh địa chỉ | Bôi đen chữ cũ rồi gõ đè cả cụm; không dùng mã phím đang bị giữ |
| Chữ trên màn hình lệch với bộ gõ | Sau mỗi phím, cả từ được dựng lại từ chuỗi phím đã gõ bằng một hàm thuần |
| Từ tiếng Anh bị thêm dấu (`windows` → wíndows) | Đối chiếu với 4.246 âm tiết; không phải tiếng Việt thì giữ nguyên phím đã gõ |
| Bấm Backspace làm đổi cả những chữ không xoá | Backspace chỉ bỏ ký tự cuối; Dokey chỉ can thiệp khi dấu thanh phải đổi chỗ (`hoàn` ⌫ → hòa) |

## Tính năng

<table>
<tr>
<td width="50%" valign="top">

**Không nhảy chữ, không mất chữ**<br>
Dokey chỉ gửi phím khi thật sự phải sửa chữ. Trong trình duyệt và ứng dụng Electron, chữ cũ được bôi đen rồi gõ đè cả cụm.

</td>
<td width="50%" valign="top">

**Hiểu chính tả tiếng Việt**<br>
Dấu chỉ được thêm khi kết quả là tiếng Việt hợp lệ. Các từ như `windows`, `chrome`, `github` được giữ nguyên.

</td>
</tr>
<tr>
<td valign="top">

**Gõ dấu tự do**<br>
`tieengs`, `tienges`, `tiengse` đều ra **tiếng**; `dduocwj` và `dduowcj` đều ra **được**. Gõ lặp phím dấu để huỷ (`aaa` → aa).

</td>
<td valign="top">

**Đặt dấu chuẩn**<br>
Kiểu mới (hoà, khoẻ, thuý) hoặc kiểu cũ (hòa, khỏe, thúy). Telex, VNI, Unicode dựng sẵn và Unicode tổ hợp.

</td>
</tr>
<tr>
<td valign="top">

**Nhớ theo từng ứng dụng**<br>
Mỗi ứng dụng giữ chế độ Anh/Việt riêng, có danh sách ứng dụng loại trừ. Chuyển nhanh bằng ⌃⇧ trên Mac, Ctrl+Shift hoặc Alt+Z trên Windows.

</td>
<td valign="top">

**Gõ nhanh**<br>
Gõ tắt (`vn` → Việt Nam), Quick Telex (`cc` → ch, `nn` → ng), hoàn tác bằng Esc (`tiếng` → tieesng).

</td>
</tr>
<tr>
<td valign="top">

**Sửa lại dễ dàng**<br>
Gõ xong từ và một dấu cách, bấm Backspace để quay lại sửa dấu. Xoá phụ âm cuối thì dấu thanh tự về đúng chỗ.

</td>
<td valign="top">

**Nhẹ và riêng tư**<br>
Lõi gõ không dùng thư viện ngoài. Dokey không ghi lại phím gõ và không gửi dữ liệu đi đâu.

</td>
</tr>
</table>

| Kiểu gõ | Ví dụ |
|---|---|
| **Telex** | `dduowngf` → đường · `nguoiwf` → người · `Haxy` → Hãy · `quyeets` → quyết · `DDawks Lawks` → Đắk Lắk |
| **VNI** | `d9u7o7ng2` → đường · `Vie65t` → Việt |
| **Tiếng Hàn** (2-beolsik, thử nghiệm) | `gksrnr` → 한국 · `dkssudgktpdy` → 안녕하세요 |

## macOS

<table>
<tr>
<td width="50%"><img src="docs/images/typing.png" alt="Trang Kiểu gõ"></td>
<td width="50%"><img src="docs/images/apps.png" alt="Trang Ứng dụng"></td>
</tr>
</table>

**Cài đặt.** Mở Terminal và chạy lệnh sau. Script tải bản mới nhất và cài vào Applications mà không bị macOS cảnh báo:

```bash
gh release download -R dhtoan/Dokey --pattern install-macos.sh --dir /tmp --clobber && bash /tmp/install-macos.sh
```

Sau đó bật Dokey trong **System Settings › Privacy & Security › Accessibility**. Bạn cũng có thể tải `Dokey-<phiên bản>.dmg` ở trang [Releases](https://github.com/dhtoan/Dokey/releases/latest).

- Một tệp Universal cho cả Intel và Apple Silicon.
- Biểu tượng **V/E** trên thanh menu. Mở Dokey.app để vào bảng điều khiển, có ô **Gõ thử** ngay bên trong.
- Tự nhận biết trình duyệt, ứng dụng Electron/IDE và ứng dụng thường để chọn cách gửi phím phù hợp. Có chế độ **Tương thích máy chậm**.
- **Gõ tiếng Hàn (2-beolsik, thử nghiệm):** chọn ở thanh menu › Ngôn ngữ gõ › 한국어. Xem [README.ko.md](README.ko.md).

<details>
<summary><b>Cập nhật và gỡ cài đặt</b></summary>

**Cập nhật.** Dokey tự kiểm tra bản mới khi mở và vài giờ một lần. Bấm **Cập nhật ngay** trong thông báo, thanh menu hoặc bảng điều khiển: Dokey tải bản mới, kiểm tra mã SHA-256 và chữ ký, thay bản cũ rồi mở lại. Tắt ở trang Ứng dụng › **Tự kiểm tra bản mới**. Sau khi cập nhật, hãy cấp lại quyền Trợ năng (xoá Dokey khỏi danh sách rồi thêm lại), vì mỗi bản phát hành có chữ ký riêng nên macOS coi là ứng dụng mới.

**Gỡ cài đặt.**

```bash
osascript -e 'tell application id "com.dhtoan.dokey.mac" to quit'
rm -rf /Applications/Dokey.app
defaults delete com.dhtoan.dokey.mac
rm -f ~/Library/LaunchAgents/com.dhtoan.dokey.mac.launcher.plist ~/Library/Logs/Dokey*.log
```

Sau đó xoá Dokey khỏi **System Settings › Privacy & Security › Accessibility**.

</details>

Chi tiết: [apps/macos/README.md](apps/macos/README.md).

## Windows

<div align="center">
<img src="apps/windows/docs/panel.jpg" alt="Bảng điều khiển Dokey trên Windows" width="80%">
</div>

**Cài đặt.** Tải `Dokey-<phiên bản>-Windows-Setup.exe` ở trang [Releases](https://github.com/dhtoan/Dokey/releases/latest) rồi chạy. Một bộ cài dùng cho cả x86, x64 và ARM64, không cần quyền quản trị và không cần Visual C++ Redistributable. Bộ cài chưa ký số nên SmartScreen có thể cảnh báo: chọn **More info → Run anyway**.

- Biểu tượng **V/E** ở khay hệ thống. Chuyển Anh/Việt bằng Ctrl+Shift, Alt+Z hoặc bấm vào biểu tượng.
- Bảng điều khiển cùng giao diện với bản macOS, vẽ bằng GDI+ theo DPI của từng màn hình.
- Tự đứng ngoài khi bộ gõ Trung/Nhật/Hàn của Windows đang bật. Đặt lại từ khi click chuột, đổi cửa sổ, bấm phím mũi tên.
- Thanh địa chỉ Chrome/Edge, Excel, Explorer: Dokey xoá phần gợi ý đang bôi đen trước khi sửa chữ, để `ddoox` ra "đỗ" chứ không ra "dđỗ".
- **Gõ tiếng Hàn (2-beolsik):** chọn ở trang Kiểu gõ hoặc menu khay, không cần bật bộ gõ tiếng Hàn của Microsoft.

**Cập nhật.** Dokey tự kiểm tra bản mới và hiện thông báo của Windows. Bấm vào thông báo (hoặc menu khay › **Cập nhật lên Dokey X**) rồi chọn **Cập nhật ngay**: Dokey tải bộ cài, kiểm tra mã SHA-256 và phiên bản, cài đè đúng chỗ cũ rồi mở lại. Tắt ở trang Ứng dụng › **Tự kiểm tra bản mới**.

**Gỡ cài đặt.** Settings › Apps › Dokey › Uninstall, hoặc "Uninstall Dokey" trong Start menu.

Chi tiết: [apps/windows/README.md](apps/windows/README.md).

## Dokey 0.6: viết lại bằng Rust

Bản 0.6 thay toàn bộ mã C++ và Swift bằng Rust. Cách gõ không đổi: lõi mới trả lời từng phím giống lõi 0.5.4, trừ những chỗ sửa lỗi liệt kê bên dưới.

<div align="center">
<img src="docs/images/platforms.webp" alt="Một lõi Dokey Core viết bằng Rust dùng chung cho ứng dụng macOS và ứng dụng Windows" width="100%">
</div>

| | 0.5.4 | 0.6 |
|---|---|---|
| Lõi gõ | C++17 | Rust, không thư viện ngoài, cấm `unsafe` ở mức trình biên dịch |
| Ứng dụng Windows | C++ Win32 | Rust gọi thẳng Win32 (`windows-sys`) |
| Ứng dụng macOS | Swift + AppKit | Rust gọi AppKit (`objc2`) |
| Hệ thống build | CMake, `swiftc`, `clang++` | Một workspace Cargo |
| API C (`dokey.h`) | 10 hàm | Giữ nguyên, thêm `dokey_version` |

### Lỗi tìm thấy và đã sửa

Việc viết lại đi kèm một đợt kiểm thử bàn phím: so từng phím với lõi C++ cũ trên 5,5 triệu chuỗi phím ngẫu nhiên, và chạy ứng dụng Windows trong một bộ mô phỏng bàn phím. Các lỗi dưới đây có trong thiết kế 0.5.4 và được sửa ở 0.6. Lỗi 3 đến 7 do bộ mô phỏng tìm ra và chưa được tái hiện trên máy thật. Lỗi 9 đến 11 được tìm ra khi đối chiếu từng tệp Swift với bản Rust; bản sửa chưa được chạy trên máy Mac.

| # | Thành phần | Hiện tượng ở 0.5.4 | Cách sửa ở 0.6 |
|---|---|---|---|
| 1 | Lõi gõ | Backspace có thể viết lại những chữ không bị xoá: `twwo` hiện "two", bấm ⌫ lẽ ra còn "tw" thì lại thành "tư" | Backspace chỉ được trả về phép sửa khi phần chữ còn lại giữ nguyên và chỉ dấu thanh đổi chỗ. Trường hợp khác, phím đi qua và Dokey bắt đầu từ mới |
| 2 | Lõi gõ | Emoji và ký tự ngoài BMP trong dấu ngắt từ và trong nội dung gõ tắt bị hỏng | Lõi xử lý theo code point, chỉ đổi sang UTF-16 ở ranh giới API |
| 3 | Windows | Phím tắt hoặc Enter bấm ngay sau một từ được phát lại theo trạng thái Shift/Ctrl lúc phát chứ không phải lúc bấm: Ctrl+S có thể thành "s", Shift+Enter thành Enter | Phím bổ trợ được xếp hàng cùng thứ tự với phím thường |
| 4 | Windows | Bấm Ctrl hoặc Alt lúc Dokey đang sửa chữ có thể biến phím xoá của Dokey thành Ctrl+Backspace (xoá cả từ) | Như lỗi 3 |
| 5 | Windows | Ký tự Unicode do chương trình khác gửi tới (`VK_PACKET`) trong lúc Dokey đang sửa chữ bị phát lại sai và mất | Phát lại dưới dạng ký tự Unicode |
| 6 | Windows | Khi dùng phím Delete để xoá gợi ý mà Shift đang được giữ, hệ thống nhận Shift+Delete (cắt) | Tự chuyển sang ký tự `·` |
| 7 | Windows | Giữ một phím: lần nhấn đầu đi qua, một lần lặp sau bị nuốt, thì phím nhả cũng bị nuốt và hệ thống coi phím vẫn đang được giữ | Chỉ nuốt phím nhả khi không có lần nhấn nào đã đi qua |
| 8 | Cập nhật trên Windows | Tên thẻ phát hành có ký tự lạ có thể chen vào đường dẫn tệp tải về; không có giới hạn kích thước tải | Chỉ nhận thẻ gồm `A-Z a-z 0-9 . + _ -`; giới hạn 512 MiB; từ chối dữ liệu vượt kích thước đã công bố |
| 9 | Cập nhật trên macOS | Nếu không dời được bản cũ sang chỗ tạm, script thay ứng dụng vẫn chạy tiếp tới lệnh xoá bản đang cài | Bước dời bản cũ được kiểm tra riêng; thất bại thì dừng, không xoá gì |
| 10 | Cập nhật trên macOS | Tệp `.dmg` không kèm mã SHA-256 bị so với mã của một tệp khác trong cùng bản phát hành, nên luôn bị từ chối | Mỗi tệp chỉ dùng mã của chính nó |
| 11 | macOS | Bộ đếm từ bị hai luồng ghi cùng lúc; một giá trị tuỳ chọn hỏng trong `defaults` làm ứng dụng dừng đột ngột | Bộ đếm dùng biến nguyên tử; giá trị lạ được đưa về Telex / Unicode |
| 12 | Lõi gõ | Không gõ được chữ "quốc" khi bật kiểm tra chính tả: `quoosc` hiện nguyên "quoosc", vì bảng âm tiết không có vần "ôc" sau "qu" | 0.6.1: thêm "quôc" vào bảng âm tiết. `quoos`, `quoon` vẫn giữ nguyên phím đã gõ |
| 13 | Lõi gõ | Tên riêng viết `k` trước a, o, ô, ơ (Bắc Kạn, Mê Kông, Kơ Tu, Kà Tum), "Mnông", và hai vần hiếm "uêu", "uyn" (nguều ngoào, màn tuyn) bị trả về phím đã gõ | 0.6.1: thêm vào bảng âm tiết (3.964 → 4.246 âm tiết). `kW` và các cụm tiếng Anh cũng dùng như `hr`, `xt`, `pr`, `dr` không được thêm, nên `href`, `xterm`, `plus`, `drop` giữ nguyên |
| 14 | Lõi gõ | Từ tiếng Anh bị biến thành chữ không có trong tiếng Việt: `data` → "dât", `root` → "rôt", `keep` → "kêp", `OOP` → "ÔP" | 0.6.1: âm tiết kết thúc bằng c, ch, p, t chỉ là một từ khi có dấu sắc hoặc nặng; thiếu dấu thì lúc hết từ Dokey trả lại đúng phím đã gõ. Phụ âm cuối `k` (Đăk Hà) không bị ảnh hưởng |

## Kiến trúc

```mermaid
flowchart LR
    K([Phím bấm]) --> T[Bắt phím<br/>event tap / hook]
    T --> E[Dokey Core]
    E --> P[Parser<br/>Telex · VNI]
    P --> D{4.246 âm tiết}
    D -- hợp lệ --> R[Dựng lại cả từ]
    D -- không --> W[Giữ nguyên phím đã gõ]
    R --> S[So với chữ đang hiển thị]
    W --> S
    S --> O([Xoá N ký tự + chèn chữ mới])
```

Lõi gõ không chạm vào màn hình. Nó nhận từng ký tự và trả về một phép sửa: xoá mấy ký tự, chèn chữ gì. Lớp nền tảng bắt phím, hỏi lõi, rồi thực hiện phép sửa. Phần quyết định thứ tự phím của ứng dụng Windows nằm sau một trait, nên chạy được nguyên vẹn trong bộ mô phỏng bàn phím mà không cần Windows thật.

```
Dokey/
├── crates/
│   ├── dokey-core/     Lõi gõ: Telex, VNI, chính tả, đặt dấu, gõ tắt, tiếng Hàn
│   ├── dokey-capi/     API C (dokey.h): thư viện tĩnh và động
│   └── dokey-cli/      Công cụ dòng lệnh dokey-cli
├── apps/
│   ├── windows/        Hook bàn phím, bảng điều khiển GDI+, tự cập nhật, bộ cài Inno Setup
│   └── macos/          Event tap, bảng điều khiển AppKit, tự cập nhật, build.sh, install.sh
├── include/dokey/      dokey.h
├── docs/               Hình ảnh, kết quả kiểm thử
├── site/               Trang giới thiệu
└── .github/            CI, quy trình phát hành, ghi chú phát hành
```

## Chất lượng và kiểm thử

<div align="center">
<img src="docs/images/quality.webp" alt="Mỗi thay đổi của Dokey đi qua nhiều lớp kiểm thử tự động" width="100%">
</div>

Quy trình CI chạy `cargo fmt --check`, Clippy với cảnh báo tính là lỗi, và toàn bộ test trên Linux, macOS và Windows cho mỗi thay đổi. Mã `unsafe` chỉ có ở lớp gọi hệ điều hành và ở API C, mỗi khối kèm một dòng giải thích vì sao an toàn.

| Lớp kiểm thử | Nội dung | Quy mô |
|---|---|---|
| Hồi quy | Ca viết tay, 1.171 từ tiếng Anh và từ lập trình phải giữ nguyên, 33 câu tiếng Việt gõ Telex | 1.405 phép kiểm |
| Khứ hồi | Gõ toàn bộ 4.246 âm tiết với mọi thanh hợp lệ bằng Telex và VNI, kiểu dấu cũ, chữ hoa, phím dấu gõ trước phụ âm cuối; âm tiết kết thúc bằng c, ch, p, t gõ thiếu dấu thanh phải trả lại phím đã gõ | 179.686 phép kiểm |
| Bộ chuẩn 0.5.4 | 4.000 chuỗi phím; câu trả lời từng phím phải trùng với lõi C++ 0.5.4. 17 chuỗi đổi có chủ ý ở 0.6.1 (lỗi 12 đến 14), ghi kèm mã băm mới trong `golden_changed.txt` | 4.000 chuỗi |
| Fuzz đối chiếu | Chuỗi phím ngẫu nhiên chạy song song trên lõi C++ 0.5.4 và lõi Rust | 5,5 triệu chuỗi; 7.574 chuỗi khác, tất cả do lỗi 1 ở trên |
| Bất biến | Lõi luôn biết đúng chữ đang trên màn hình; Backspace chỉ bỏ ký tự cuối; emoji đi qua nguyên vẹn | 20.000 phiên gõ ngẫu nhiên |
| Tiếng Hàn | Ghép âm tiết 2-beolsik và các bất biến của bộ ghép | 53.202 phép kiểm |
| Mô phỏng bàn phím Windows | Bàn phím ảo, ô nhập có gợi ý tự hoàn thành, luồng gửi phím bị làm chậm. Kết quả khi chậm phải trùng kết quả tức thời | 18.000 lượt chậm, 6.000 lượt đối chiếu với lõi, 3.000 chuỗi sự kiện ngẫu nhiên |
| Kiểm tra ngược | Tắt cơ chế xếp hàng phím bổ trợ thì 6 bài mô phỏng phải báo lỗi | 6/6 |
| Gõ thật trên CI, Windows | `SendInput` vào Notepad, ô nhập có gợi ý, thanh địa chỉ thật của Chrome và Edge | Workflow `windows-app.yml` |
| Gõ thật trên CI, macOS | Mở TextEdit, gửi phím ở tầng HID như bàn phím thật, đọc lại chữ qua Accessibility: Telex, VNI, chữ hoa, Backspace, từ tiếng Anh, chế độ tiếng Anh | 20 ca, `apps/macos/tests/typing-ci.sh`, workflow `ci.yml` |

### Đã kiểm chứng đến đâu

Bảng này ghi đúng những gì đã chạy với mã 0.6.0. Các mục ghi "✅ CI" đã chạy lại và qua với mã 0.6.1 (riêng ảnh bảng điều khiển macOS không được so lại bằng mắt); bài gõ thật mới của 0.6.1 nằm ở một dòng riêng.

| Hạng mục | Trạng thái |
|---|---|
| Lõi gõ, API C, công cụ dòng lệnh: toàn bộ test | ✅ Máy phát triển (Windows 11 x64) và CI trên Ubuntu, macOS 15, Windows Server 2022 |
| Ứng dụng Windows: build bản release x64, 75 bài test gồm bộ mô phỏng bàn phím | ✅ Windows 11 x64, máy phát triển (toolchain GNU) |
| Bảng điều khiển Windows: 10 trang vẽ ra ảnh, so với bản 0.5.4 | ✅ 9 trang trùng từng byte; trang Giới thiệu khác ở số phiên bản và số âm tiết |
| Tự cập nhật trên Windows: đọc bản mới nhất trên GitHub, tải bộ cài, khớp SHA-256 và phiên bản | ✅ Máy phát triển (không chạy bộ cài) |
| Biên dịch với Rust 1.85, phiên bản tối thiểu | ✅ Cả workspace, CI trên Windows và macOS |
| Build MSVC cho x86, x64, ARM64; test trên x64 và x86; `Dokey.exe --self-test` (cài và gỡ hook) | ✅ CI, Windows Server 2022 |
| Gõ thật bằng `SendInput`: Notepad, Chrome (ô nhập, tự hoàn thành, trình soạn thảo, thanh địa chỉ), thanh địa chỉ Edge, tiếng Hàn | ✅ CI, bản x64 |
| Bộ cài: cài im lặng, tự mở lại Dokey, gỡ sạch | ✅ CI, bản x64 |
| Ứng dụng macOS: kiểm tra kiểu và Clippy cho `aarch64-apple-darwin` và `x86_64-apple-darwin`; các bài test phần logic (phân loại ứng dụng, cách gửi phím, tuỳ chọn, cập nhật) | ✅ Biên dịch chéo từ Windows, máy phát triển |
| Ứng dụng macOS: 109 bài test phần logic, liên kết bản Universal (x86_64 + arm64), đóng gói và ký ad-hoc `Dokey.app`, tạo `.dmg`, `Dokey --self-test` (bản arm64, và bản Intel qua Rosetta) | ✅ CI, macOS 15 (Apple Silicon) |
| Bảng điều khiển macOS: dựng bằng AppKit và vẽ cả 5 trang ra ảnh, so bằng mắt với bản Swift | ✅ CI, macOS 15; bố cục và nội dung khớp |
| Ứng dụng macOS, gõ thật: `apps/macos/tests/typing-ci.sh` chạy `Dokey.app`, gửi phím ở tầng HID vào TextEdit và đọc lại chữ; 20 ca (Telex, VNI, chữ hoa, Backspace, từ tiếng Anh, chế độ tiếng Anh), với ứng dụng build từ mã nguồn và với `Dokey.app` lấy từ tệp `Dokey-0.6.1.dmg` đã phát hành | ✅ Máy CI của GitHub: macOS 15 (máy Intel) |
| Ứng dụng macOS, gõ thật trên máy Apple Silicon: một lượt với ứng dụng build từ mã nguồn qua 12/13 ca. Ca còn lại (chữ hoa) sai do bài test lúc đó chưa nhấn phím Shift thật: máy Intel sai y hệt, và qua 20/20 sau khi sửa bài test | ⚠️ Máy CI của GitHub, macOS 15 Apple Silicon. Chưa chạy lại được bài đã sửa vì GitHub đang thiếu máy arm64; bài này nằm trong `ci.yml` nên sẽ chạy ở các lần CI sau |
| Tệp `Dokey-0.6.1.dmg` đã phát hành: khớp SHA-256, đúng mã định danh và số phiên bản mà bộ cập nhật của 0.5.4 đòi hỏi, chữ ký ad-hoc hợp lệ, bản Universal, `--self-test` | ✅ Máy CI của GitHub, cùng các máy trên |
| Ứng dụng macOS: biểu tượng thanh menu, bảng điều khiển khi dùng bằng chuột, hộp thoại xin quyền Trợ năng, tự cập nhật từ 0.5.4 | ⚠️ Chưa có người kiểm trên máy Mac thật |
| Bộ cài `Dokey-0.6.1-Windows-Setup.exe` đã phát hành: khớp SHA-256, số phiên bản nhúng 0.6.1 (bộ cập nhật của 0.5.4 đòi hỏi), cài đè im lặng lên bản đang chạy rồi tự mở lại | ✅ Máy phát triển, Windows 11 x64 |
| Mã 0.6.1 (lỗi 12 đến 14): bài gõ thật `apps/windows/tests/typing-matrix.ps1` gõ bằng `SendInput` qua 12 nhóm kiểu gõ (Telex, VNI, kiểu dấu cũ, tắt chính tả, Quick Telex, Esc, gõ tắt, tiếng Hàn, Ctrl+Shift, 33 câu), 338 ca ở 20 ms và 0 ms mỗi phím | ✅ Máy phát triển, Windows 11 x64: 338/338 với bản build tại chỗ và với `Dokey.exe` cài từ bộ cài 0.6.1 đã phát hành. Bài này chưa nằm trong CI |
| Gõ tay hằng ngày bằng bản 0.6 trên máy thật | ⚠️ Mới bắt đầu trên một máy Windows; lỗi 12 được tìm ra từ đây |

Kết quả gõ thật của các bản trước trên macOS: [docs/TESTING.md](docs/TESTING.md).

## Quyền riêng tư và bảo mật

- **Phím gõ không rời khỏi máy.** Dokey không ghi lại phím gõ, không thu thập dữ liệu, không có máy chủ riêng.
- **Kết nối mạng duy nhất** là việc kiểm tra và tải bản mới từ GitHub Releases qua HTTPS. Bạn tắt được ở trang Ứng dụng › **Tự kiểm tra bản mới**.
- **Bản cập nhật được kiểm tra trước khi cài:** mã SHA-256 phải khớp với bản phát hành, và phiên bản ghi trong tệp phải đúng là bản được báo. Bộ cài Windows chưa có chữ ký số, nên độ tin cậy hiện dựa vào kết nối HTTPS tới GitHub.
- **Nhật ký gỡ lỗi mặc định tắt** và chỉ nằm trên máy bạn khi bạn tự bật (`~/Library/Logs/Dokey.log` trên macOS, `%TEMP%\dokey-debug.log` trên Windows). Trên Windows, nhật ký chỉ ghi sự kiện và số ký tự, không ghi phím nào được gõ.
- **Quyền hệ thống.** macOS yêu cầu quyền Trợ năng cho mọi bộ gõ kiểu này. Trên Windows, Dokey chạy bằng quyền người dùng thường và không gõ được vào cửa sổ chạy quyền Administrator.

## Dành cho nhà phát triển

```console
$ dokey-cli "Xin chaof cacs banj, Dokey gox tieengs Vieetj khoong nhayr chuwx."
Xin chào các bạn, Dokey gõ tiếng Việt không nhảy chữ.
```

<details>
<summary><b>Build từ mã nguồn</b></summary>

Cần Rust 1.85 trở lên. Trên Windows, bản phát hành được build bằng toolchain MSVC (Visual Studio Build Tools 2022). Trên macOS cần Command Line Tools.

```bash
# Lõi gõ, API C và công cụ dòng lệnh
cargo test -p dokey-core -p dokey-capi -p dokey-cli
cargo build --release -p dokey-cli

# Ứng dụng Windows -> target/release/Dokey.exe
cargo test -p dokey-windows
cargo build --release -p dokey-windows

# Ứng dụng macOS -> apps/macos/build/Dokey.app và Dokey-<phiên bản>.dmg
apps/macos/build.sh --dmg
```

</details>

<details>
<summary><b>Công cụ dòng lệnh</b></summary>

```bash
dokey-cli "Vieetj Nam"                 # Việt Nam
echo "chaof buooir sangs" | dokey-cli  # chào buổi sáng
dokey-cli --vni "Vie65t Nam"           # Việt Nam
dokey-cli --old-tone "hoaf binhf"      # hòa bình
dokey-cli --korean "gksrnr"            # 한국
```

</details>

<details>
<summary><b>Dùng lõi gõ từ Rust</b></summary>

```rust
use dokey_core::{Engine, Options};

assert_eq!(Engine::simulate("tieengs Vieetj ", &Options::default()), "tiếng Việt ");

let mut engine = Engine::new(Options::default());
assert!(!engine.key('a').handled);       // "a" đi qua
let edit = engine.key('a');              // "aa" -> "â"
assert_eq!((edit.backspaces, edit.insert.as_str()), (1, "â"));
```

</details>

<details>
<summary><b>Dùng lõi gõ qua API C</b></summary>

Gói `dokey-core-<phiên bản>-<nền tảng>` ở trang Releases có `dokey-cli`, thư viện tĩnh, thư viện động và `dokey.h`.

```c
#include <dokey/dokey.h>

dokey_options opt = { DOKEY_TELEX, DOKEY_UNICODE, /*modern*/ 1, /*spell*/ 1, /*quick telex*/ 0 };
dokey_engine* engine = dokey_create(&opt);

dokey_edit edit;
if (dokey_key(engine, typedChar, &edit)) {
    // Nuốt phím gốc, xoá edit.backspaces ký tự, rồi chèn edit.text (UTF-16).
} else {
    // Để phím gốc đi qua.
}
dokey_reset(engine);      // khi click chuột, đổi ứng dụng, bấm phím mũi tên
dokey_destroy(engine);
```

</details>

Đặc tả hành vi của lõi gõ: [SPEC.md](SPEC.md).

## Câu hỏi thường gặp

<details>
<summary><b>Bộ gõ tiếng Việt nào tốt cho Mac?</b></summary>

Dokey là bộ gõ tiếng Việt miễn phí cho macOS 10.13 trở lên, chạy trên cả Intel và Apple Silicon. Dokey hỗ trợ Telex, VNI, kiểm tra chính tả, giữ nguyên từ tiếng Anh, và được thiết kế để không nhảy chữ trong Chrome, Edge, Safari, ChatGPT, Claude, Notion và VS Code.

</details>

<details>
<summary><b>Vì sao gõ tiếng Việt trên Chrome hay bị nhảy chữ?</b></summary>

Chrome và các ứng dụng Electron xử lý phím ở một tiến trình riêng, nên phím xoá và chữ mới có thể đến lệch thứ tự hoặc bị bỏ qua. Dokey chèn phím sửa ngay tại nơi bắt phím, bôi đen chữ cũ rồi gõ đè cả cụm trong một lần, và không dùng mã phím của phím bạn đang giữ.

</details>

<details>
<summary><b>Gõ tiếng Việt trong ChatGPT, Claude bị mất chữ (Hãy thành Hy)?</b></summary>

Đây là lỗi thường gặp với các ô soạn thảo kiểu ProseMirror. Dokey đã sửa lỗi này từ bản 0.3.2: cài Dokey và cấp quyền Trợ năng là gõ được bình thường.

</details>

<details>
<summary><b>Dokey có miễn phí không? Có dùng mã của Unikey hay OpenKey không?</b></summary>

Dokey miễn phí cho người dùng cá nhân, không quảng cáo, không có bản trả phí. Dokey được viết mới hoàn toàn quanh lõi gõ riêng là Dokey Core (Rust) và không chứa mã của bộ gõ nào khác.

</details>

<details>
<summary><b>Đã cài trên Mac nhưng gõ không ra dấu?</b></summary>

Dokey cần quyền **Trợ năng**. Mở **System Settings › Privacy & Security › Accessibility**, xoá Dokey (−), thêm lại `/Applications/Dokey.app` (+) rồi bật công tắc. Sau mỗi lần cập nhật đều phải làm lại bước này. Bảng điều khiển có thẻ **Quyền Trợ năng** cho biết Dokey đã sẵn sàng chưa.

</details>

<details>
<summary><b>Trong ô mật khẩu hoặc Terminal "Secure Keyboard Entry" không gõ được dấu?</b></summary>

Khi một ứng dụng bật Secure Input (ô mật khẩu, tuỳ chọn Secure Keyboard Entry của Terminal), macOS không cho bất kỳ bộ gõ nào đọc phím. Đây là cơ chế bảo mật của hệ điều hành.

</details>

<details>
<summary><b>Gõ nhanh trên máy cũ vẫn thỉnh thoảng sai chữ?</b></summary>

Mở bảng điều khiển, vào trang **Ứng dụng**, bật **Tương thích máy chậm**. Nếu vẫn còn lỗi, hãy báo ở [Issues](https://github.com/dhtoan/Dokey/issues) kèm tên ứng dụng và chuỗi phím đã gõ (ví dụ `Haxy` → `Hy`).

</details>

<details>
<summary><b>Muốn tắt tiếng Việt cho một ứng dụng?</b></summary>

Bật **Nhớ chế độ theo ứng dụng** (mặc định đang bật), mở ứng dụng đó và bấm phím chuyển (⌃⇧ trên Mac, Ctrl+Shift trên Windows) để sang tiếng Anh. Lần sau mở lại, ứng dụng đó tự ở chế độ tiếng Anh.

</details>

## Lộ trình

| Phiên bản | Nội dung | Trạng thái |
|---|---|---|
| **0.1** | Dokey Core: Telex, VNI, kiểm tra chính tả, API C, công cụ dòng lệnh | ✅ |
| **0.2** | Ứng dụng macOS (Intel và Apple Silicon) | ✅ |
| **0.3** | Ứng dụng Windows; sửa mất chữ trong Claude và trình duyệt; bảng điều khiển mới | ✅ |
| **0.4** | Gõ tắt, Quick Telex, hoàn tác bằng Esc, mở lại từ, loại trừ ứng dụng, Google Docs, Spotlight | ✅ |
| **0.5** | Gõ tiếng Hàn 2-beolsik (thử nghiệm), tự cập nhật trên macOS và Windows, sửa lỗi trên thanh địa chỉ trình duyệt | ✅ |
| **0.6** | Viết lại toàn bộ bằng Rust; bộ mô phỏng bàn phím; sửa 11 lỗi ở trên | 🚧 Chờ CI và gõ thử trên máy thật |
| Sau 0.6 | Công cụ chuyển mã; bảng mã TCVN3, VNI Windows, CP1258 | 🗓️ |
| 1.0 | Ký số và notarize, phát hành chính thức | 🗓️ |

Thay đổi theo từng phiên bản: [Releases](https://github.com/dhtoan/Dokey/releases).

## Đồng hành cùng Dokey

Dokey **miễn phí** cho người dùng cá nhân, và sẽ luôn như vậy. Dokey không có quảng cáo, không thu thập dữ liệu và không có bản trả phí.

Còn một việc Dokey chưa làm được một mình: **chữ ký số của Apple**. Tài khoản Apple Developer có phí **99 USD mỗi năm (khoảng 2.600.000 đ)**. Khi có tài khoản này:

- ✅ Mở file `.dmg` là cài được, **không còn cảnh báo** "không xác định được nhà phát triển", không cần lệnh Terminal.
- ✅ **Không phải cấp lại quyền Trợ năng sau mỗi lần cập nhật**, vì chữ ký cố định nên macOS nhớ quyền.
- ✅ Tự cập nhật một chạm cho mọi người, không cần GitHub CLI.
- ✅ Mở đường cho một phiên bản Dokey trên Mac App Store.

![Quỹ Apple Developer 2026](https://img.shields.io/badge/qu%E1%BB%B9_Apple_Developer_2026-0_%2F_2.600.000_%C4%91-F59E0B)

Nếu Dokey giúp bạn gõ tiếng Việt dễ chịu hơn mỗi ngày, mời tác giả một ly cà phê nhé. Mọi khoản đều được dùng đúng cho mục tiêu trên. Phần dư (nếu có) dùng cho chứng chỉ ký số trên Windows, để bộ cài không còn bị SmartScreen cảnh báo.

<table>
<tr>
<td align="center" width="50%">
<img src="https://img.vietqr.io/image/TCB-6868686139-compact.svg?addInfo=dokey&accountName=App+Dokey" alt="Mã VietQR Techcombank ủng hộ Dokey" width="220"><br>
<b>Chuyển khoản ngân hàng</b><br>
Quét bằng app ngân hàng bất kỳ<br>
Techcombank · App Dokey · nội dung sẵn <code>dokey</code>
</td>
<td align="center" width="50%">
<img src="docs/images/sponsor/momo.png" alt="Mã QR MoMo ủng hộ Dokey" width="220"><br>
<b>Ví MoMo</b><br>
Quét bằng app MoMo hoặc app ngân hàng<br>
Ghi nội dung <code>dokey</code> để Dokey biết bạn ủng hộ
</td>
</tr>
</table>

**Gợi ý cho vui:**

| | |
|---|---|
| 🧋 20.000 đ | Một ly trà đá cho người viết bộ gõ |
| ☕ 50.000 đ | Một ly cà phê sữa đá, đủ sửa một lỗi nhảy chữ |
| 🍜 100.000 đ | Một tô phở, đủ cho một tính năng mới |
| 🍎 2.600.000 đ | Trọn một năm chữ ký Apple cho tất cả mọi người |

Muốn được ghi tên trong mục **Những người đồng hành** bên dưới? Ghi thêm tên bạn vào nội dung chuyển khoản (ví dụ `dokey Minh Anh`). Không ghi thì Dokey hiểu là bạn muốn ẩn danh.

**Chưa tiện tài trợ?** Không sao cả. Một ⭐ cho repo, giới thiệu Dokey với bạn bè, hay báo một lỗi gõ sai cũng là đồng hành rất quý.

### 💛 Những người đồng hành

*Chưa có ai cả. Hãy là người đầu tiên!*

## Bài viết về Dokey

Thiết kế và kết quả kiểm thử của Dokey được trình bày trong một working paper (tiếng Anh). Bài viết mô tả bản cài đặt bằng C++ trước 0.6; mô hình "dựng lại cả từ sau mỗi phím" vẫn giữ nguyên trong bản Rust.

> Do Huy Toan (2026). *Dokey: A Vietnamese Input Method That Rebuilds the Whole Word on Every Keystroke* (Version 2) [Working paper]. Zenodo. https://doi.org/10.5281/zenodo.23888629

PDF: [dhtoan.github.io/papers/dokey-2026](https://dhtoan.github.io/papers/dokey-2026/) · [Zenodo](https://zenodo.org/records/23888629)

## Giấy phép

Dokey là **phần mềm độc quyền**. © 2026 Do Huy Toan ([dhtoan](https://github.com/dhtoan)). All rights reserved.

Bạn được cài và dùng các bản phát hành chính thức cho mục đích cá nhân. **Cấm** sao chép, sửa đổi, phân phối lại, dịch ngược hoặc dùng mã nguồn để làm sản phẩm khác khi chưa có văn bản cho phép của tác giả. Toàn văn: [LICENSE](LICENSE).

Dokey được viết mới hoàn toàn và không chứa mã của bộ gõ nào khác.

---

<div align="center">

© 2026 Do Huy Toan (dhtoan). All rights reserved.

</div>
