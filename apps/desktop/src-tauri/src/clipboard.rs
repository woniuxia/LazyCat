use std::path::Path;
use std::time::Duration;

fn utf16_unit_count(byte_len: usize) -> Result<usize, String> {
    if byte_len == 0 {
        return Err("剪贴板文本缓冲区为空".to_string());
    }
    if byte_len % size_of::<u16>() != 0 {
        return Err("剪贴板文本缓冲区字节长度必须为偶数".to_string());
    }
    Ok(byte_len / size_of::<u16>())
}

fn decode_null_terminated_utf16(units: &[u16]) -> Result<String, String> {
    let length = units
        .iter()
        .position(|unit| *unit == 0)
        .ok_or_else(|| "剪贴板文本缺少 NUL 终止符".to_string())?;
    Ok(String::from_utf16_lossy(&units[..length]))
}

#[cfg(windows)]
pub(crate) struct ClipboardGuard;

#[cfg(windows)]
impl ClipboardGuard {
    pub(crate) fn open() -> Result<Self, String> {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::DataExchange::OpenClipboard;

        unsafe {
            if OpenClipboard(HWND::default()) == 0 {
                return Err("打开剪贴板失败".to_string());
            }
        }
        Ok(Self)
    }
}

#[cfg(windows)]
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::DataExchange::CloseClipboard();
        }
    }
}

/// 把本地图片文件写入系统剪贴板图像格式（Windows: CF_DIB）。
///
/// 返回写入图像的 PNG 快照字节，调用方据此登记一次性的 Inbox 回采抑制：
/// 应用自身写回剪贴板不应在收纳箱里再生成一条重复记录。
#[cfg(windows)]
pub(crate) fn copy_image_file(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Cursor;
    use std::{fs, mem, ptr};
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
    use windows_sys::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };

    const CF_DIB: u32 = 8;

    let file_bytes = fs::read(path).map_err(|e| format!("read image file failed: {e}"))?;
    let image = image::load_from_memory(&file_bytes)
        .map_err(|e| format!("decode image file failed: {e}"))?;
    let mut png_bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("encode clipboard image failed: {e}"))?;

    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err("图像尺寸无效".to_string());
    }

    let mut dib_pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in (0..height).rev() {
        for x in 0..width {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            dib_pixels.extend_from_slice(&[b, g, r, a]);
        }
    }

    let header = BITMAPINFOHEADER {
        biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        biHeight: height as i32,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: dib_pixels.len() as u32,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };

    let header_size = mem::size_of::<BITMAPINFOHEADER>();
    let total_size = header_size + dib_pixels.len();

    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, total_size);
        if handle.is_null() {
            return Err("allocate clipboard image failed".to_string());
        }

        let buffer = GlobalLock(handle) as *mut u8;
        if buffer.is_null() {
            GlobalFree(handle);
            return Err("lock clipboard image failed".to_string());
        }

        ptr::copy_nonoverlapping(
            (&header as *const BITMAPINFOHEADER).cast::<u8>(),
            buffer,
            header_size,
        );
        ptr::copy_nonoverlapping(
            dib_pixels.as_ptr(),
            buffer.add(header_size),
            dib_pixels.len(),
        );
        GlobalUnlock(handle);

        let _guard = ClipboardGuard::open()?;
        if EmptyClipboard() == 0 {
            GlobalFree(handle);
            return Err("clear clipboard failed".to_string());
        }
        if SetClipboardData(CF_DIB, handle).is_null() {
            GlobalFree(handle);
            return Err("set clipboard image failed".to_string());
        }
    }

    Ok(png_bytes)
}

#[cfg(not(windows))]
pub(crate) fn copy_image_file(_path: &Path) -> Result<Vec<u8>, String> {
    Err("当前平台暂不支持复制图像到系统剪贴板".to_string())
}

#[cfg(windows)]
pub(crate) fn read_unicode_text_from_open_clipboard() -> Result<Option<String>, String> {
    use windows_sys::Win32::System::DataExchange::{GetClipboardData, IsClipboardFormatAvailable};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
            return Ok(None);
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            return Err("读取剪贴板文本失败".to_string());
        }
        let unit_count = utf16_unit_count(GlobalSize(handle))?;
        let pointer = GlobalLock(handle) as *const u16;
        if pointer.is_null() {
            return Err("锁定剪贴板文本失败".to_string());
        }
        let units = std::slice::from_raw_parts(pointer, unit_count);
        let result = decode_null_terminated_utf16(units);
        GlobalUnlock(handle);
        result.map(Some)
    }
}

#[cfg(not(windows))]
pub(crate) fn read_unicode_text_from_open_clipboard() -> Result<Option<String>, String> {
    Ok(None)
}

pub(crate) fn retry_read<T, F>(attempts: usize, mut read: F) -> Result<T, String>
where
    F: FnMut() -> Result<T, String>,
{
    let mut last_error = None;
    for attempt in 0..attempts {
        match read() {
            Ok(value) => return Ok(value),
            Err(error) => last_error = Some(error),
        }
        if attempt + 1 < attempts {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    Err(last_error.unwrap_or_else(|| "读取剪贴板失败".to_string()))
}

pub(crate) fn read_unicode_text_with_retry() -> Result<Option<String>, String> {
    retry_read(3, || {
        #[cfg(windows)]
        let _guard = ClipboardGuard::open()?;
        read_unicode_text_from_open_clipboard()
    })
}

#[cfg(test)]
mod tests {
    use super::{
        decode_null_terminated_utf16, read_unicode_text_with_retry, retry_read, utf16_unit_count,
    };
    const _: fn() -> Result<Option<String>, String> = read_unicode_text_with_retry;
    #[test]
    fn utf16_unit_count_rejects_empty_buffer() {
        assert_eq!(utf16_unit_count(0).unwrap_err(), "剪贴板文本缓冲区为空");
    }
    #[test]
    fn utf16_unit_count_rejects_odd_byte_length() {
        assert_eq!(
            utf16_unit_count(3).unwrap_err(),
            "剪贴板文本缓冲区字节长度必须为偶数"
        );
        assert_eq!(utf16_unit_count(4), Ok(2));
    }
    #[test]
    fn decode_utf16_accepts_nul_at_slice_boundary() {
        assert_eq!(
            decode_null_terminated_utf16(&[0x4f60, 0x597d, 0]),
            Ok("你好".to_string())
        );
    }
    #[test]
    fn decode_utf16_rejects_missing_nul() {
        assert_eq!(
            decode_null_terminated_utf16(&[0x4f60, 0x597d]).unwrap_err(),
            "剪贴板文本缺少 NUL 终止符"
        );
    }
    #[test]
    fn retry_read_succeeds_on_third_attempt() {
        let mut attempts = 0;
        let result = retry_read(3, || {
            attempts += 1;
            if attempts < 3 {
                Err(format!("failure-{attempts}"))
            } else {
                Ok("done")
            }
        });
        assert_eq!(result, Ok("done"));
        assert_eq!(attempts, 3);
    }
    #[test]
    fn retry_read_returns_last_error_when_exhausted() {
        let mut attempts = 0;
        let error = retry_read::<(), _>(3, || {
            attempts += 1;
            Err(format!("failure-{attempts}"))
        })
        .expect_err("retries should be exhausted");
        assert_eq!(error, "failure-3");
        assert_eq!(attempts, 3);
    }
}
