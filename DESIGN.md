# Quy tắc thiết kế LumenSCL

Hai đảo nổi là chuẩn của cả app: **đảo dọc** (thanh bên trái) và **đảo ngang** (phát nhạc phía dưới).
Mọi phần khác phải trông như cùng một bộ với hai đảo này, và phải lặng hơn chúng.

## 1. Kính chỉ dành cho lớp nổi

- Chỉ hai đảo và các bảng nổi (hộp thoại, bảng hàng đợi, bảng âm thanh) có nền kính, viền sáng và bóng đổ.
- Bảng âm thanh và bảng thêm vào playlist dùng chung một khung: nằm giữa app, nền sau tối đi (`render_centered_glass_modal`).
- Lăn chuột trên đảo ngang để chỉnh âm lượng: một đảo nhỏ hiện giữa app rồi tự tắt sau khoảng 1 giây.
  Đảo này không làm mờ, không làm tối phần còn lại và không chặn chuột.
- **Không** có thông báo bật lên trong app: kết quả phải thấy ngay ở chỗ vừa bấm.
- Viền sáng của bảng nổi luôn mờ hơn viền gốc của hai đảo (tối đa 35%).
- Nội dung trang (bài hát, playlist, tiêu đề) nằm thẳng trên nền: không khung, không viền, không bóng.

## 2. Đang chọn (select)

- Một nền trung tính sáng nhẹ, bo góc 12. Rê chuột dùng cùng nền đó nhưng mờ bằng một nửa.
- **Không** gạch đứng cạnh biểu tượng hay ảnh bìa.
- **Không** viền màu, không viền quanh ảnh bìa, không nền nhuộm màu nhấn.
- Màu nhấn chỉ nằm ở **một** điểm nhỏ của mục đang chọn: biểu tượng, hoặc dấu đang phát thay cho số thứ tự.
  Tên bài giữ màu chữ chính.

## 3. Bo góc

| Thành phần | Bán kính |
|---|---|
| Đảo ngang | 34 |
| Đảo dọc, hộp thoại, bảng nổi | 22–24 |
| Hàng, ảnh bìa, nút chữ, ô nhập | 12 |
| Ảnh bìa nhỏ trong hàng | 8 |
| Nút biểu tượng | hình tròn |

Hai bán kính đầu còn nhân theo thanh "độ bo góc" trong Cài đặt.

## 4. Nút

- Nút biểu tượng: chỉ có biểu tượng. Nền tròn mờ chỉ hiện khi rê chuột.
- Phát: đĩa tròn đặc, mỗi vùng chỉ có một. Trộn bài đứng cạnh, là biểu tượng trần.
- Nút chữ: nền phẳng bo 12, không viền. Nút chính là nền đặc sáng, nút xoá là nền đỏ.
- Nhóm nút (cửa sổ, kiểu xem) không có khung bao ngoài.
- Vùng bấm tối thiểu 28, trên hai đảo là 40.

## 5. Nhãn và thông tin phụ

- Thể loại, GO+, chất lượng, số lượt nghe là chữ mờ thường: không hộp, không viền, không màu neon.
- Màu nhấn chỉ dùng cho: mục đang chọn, đã thích, tiến độ phát.
- Ảnh bìa không mang vạch thời lượng.

## 6. Hàng đợi

- Rê vào số thứ tự thì số đổi thành ba gạch; giữ ba gạch và kéo để sắp xếp.
- Khi kéo, cả hàng (ảnh, tên, nghệ sĩ) được nhấc lên và đi theo chuột; các hàng khác trượt mượt
  để lấp chỗ cũ và chừa đúng một ô trống ở nơi sẽ thả.
- Không vẽ vạch chèn: ô trống đã chỉ rõ chỗ thả.
- Nút xoá khỏi hàng đợi luôn nằm cuối hàng.

## 7. Thanh trượt

- Cả app dùng chung một kiểu (`setting_slider`), không tự vẽ kiểu khác.
- Rãnh mảnh 4, bo tròn hai đầu, màu trung tính mờ. Phần đã kéo là cùng màu đó nhưng sáng hơn, **không** dùng màu nhấn.
- Núm tròn đặc màu trắng, bán kính 7,5, không viền; rê chuột hoặc giữ thì lớn thêm 1.
- Vùng kéo cao tối thiểu 22, dài hết chiều ngang của khung.
- Tên nằm bên trái, giá trị hiện tại nằm bên phải, ngay phía trên thanh. Giá trị luôn hiện, không đợi rê chuột.
- Kéo tới đâu thấy kết quả tới đó, thả tay mới lưu.
- Thanh chỉnh một thứ có sẵn thì 100% là đúng thiết kế gốc.

## 8. Độ mờ và viền của hai đảo

- Hai thanh "Độ mờ" và "Độ sáng viền" trong Cài đặt dành cho hai đảo. Bảng nổi không bao giờ sáng viền hơn mức ở mục 1.
- Ở 100% hai đảo phải giống hệt thiết kế gốc.

## 9. Nền trang bài hát

- Ảnh bìa mờ uốn lượn chậm khi đang phát, đứng yên khi tạm dừng. Chuyển động nằm sau lớp mờ, không làm chữ khó đọc.
- Bấm vào ảnh bìa đổi lần lượt: ảnh bìa, lời, sóng âm.
- Ba dạng: ảnh bìa, sóng âm, lời bài hát. Nút đổi dạng nằm ngay cạnh nút "Tiếp theo".
- Dạng sóng âm chỉ thay thanh thời lượng, mọi thứ khác giữ nguyên chỗ. Phần đã nghe màu trắng, phần còn lại trắng mờ,
  có bóng phản chiếu thấp bên dưới; bấm hoặc kéo trên sóng để tua.

## 10. Ba kiểu trình bày danh sách

- Mọi danh sách bài hát và playlist trên trang đều theo cùng một kiểu đang chọn; riêng hàng đợi luôn là danh sách để kéo.
- Chỉ trang Khám phá rút gọn, vì có nhiều mục: danh sách 5 bài, sóng âm 3 bài, phần còn lại nằm sau nút "Xem thêm".
  Ô vuông là một hàng trượt ngang, mỗi lần 3–4 bìa. Mũi tên nằm trên bìa ngoài cùng và chỉ hiện khi còn bìa ở phía đó.
- Các trang khác luôn hiện đủ, không giới hạn.
- Đổi bộ lọc không được làm trang nhảy chỗ: danh sách cũ mờ đi trong lúc tải, danh sách mới hiện dần vào đúng chỗ đó.

## 11. Đầu trang

- Hàng 1: tiêu đề và số lượng bên trái; phát, trộn, nút phụ rồi ba nút trình bày bên phải. Ba nút này luôn sát lề phải.
- Khám phá: lời chào nằm trên cùng, cách mép trên 30; ba nút trình bày nằm dưới thẻ "Gợi ý hôm nay".
- Cài đặt cũng dùng đúng khung này: tiêu đề, hàng nút chọn mục, rồi nội dung trải hết bề ngang.
- Hàng 2: ô tìm hoặc lọc bên trái, bộ lọc dạng chữ đứng ngay cạnh.
- Các trang dùng chung `header_row`, `page_title` và `page_search_field`, không tự vẽ kiểu khác.

## 12. Đảo dọc

- Mọi nút là ô vuông bằng nhau, cách nhau một khoảng bằng nhau.
- Nút đầu và nút cuối cách mép trên, mép dưới đúng bằng khoảng cách tới hai mép bên.
- Dưới cùng chỉ có nút Cài đặt; tên tài khoản chỉ hiện khi mở rộng đảo.
