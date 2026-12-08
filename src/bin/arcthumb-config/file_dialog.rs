//! Native file picker for the per-format custom icons.

use std::path::PathBuf;

use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::core::{PCWSTR, PWSTR};

/// Ask for an image (or a program whose icon we extract) and return the
/// chosen path. `None` when the user cancels or the dialog fails.
pub fn pick_icon_file(title: &str) -> Option<PathBuf> {
    // Double-NUL-terminated filter: label\0 pattern\0 … \0
    let filter_text = concat!(
        "图片 (*.png;*.ico;*.jpg;*.jpeg;*.bmp;*.webp)",
        "\0",
        "*.png;*.ico;*.jpg;*.jpeg;*.bmp;*.webp",
        "\0",
        "程序 (*.exe;*.dll)",
        "\0",
        "*.exe;*.dll",
        "\0",
        "所有文件 (*.*)",
        "\0",
        "*.*",
        "\0\0",
    );
    let filter: Vec<u16> = filter_text.encode_utf16().collect();
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

    let mut buffer = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: PCWSTR(title_w.as_ptr()),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if !ok.as_bool() {
        return None;
    }

    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    if len == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..len]);
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}
