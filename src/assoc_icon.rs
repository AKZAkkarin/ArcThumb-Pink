//! The shell icon for a file extension, and the colour derived from it.
//!
//! The border and the corner badge are both drawn from the same
//! source: the icon Windows itself shows for that extension — the one
//! the installed archiver (BandiView, 7-Zip, WinRAR, …) registered as
//! the type's default icon. Using the system icon instead of the
//! cover image means every `.cbz` gets the same colour, and that
//! colour matches the program the user actually associates with the
//! format.
//!
//! Lookup uses `SHGetFileInfoW` with `SHGFI_USEFILEATTRIBUTES`, i.e. a
//! synthetic file name and no disk access at all: it must never touch
//! the real archive (that would re-enter our own thumbnail handler and
//! recurse). Icons are cached per extension for the life of the
//! process; a thumbnail request is on Explorer's hot path and must not
//! pay for a shell lookup every time.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use image::{Rgba, RgbaImage};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES,
    SHGetFileInfoW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::PCWSTR;

/// Border colour used when the extension has no usable icon (no
/// association, or a monochrome icon). A muted blue that reads on both
/// white and dark covers.
pub const FALLBACK_BORDER: Rgba<u8> = Rgba([74, 120, 184, 255]);

/// Subkey under `HKCU\Software\ArcThumb` holding one value per format:
/// the value name is the extension (`".cbz"`), the data is the absolute
/// path of the PNG this module saved when the user picked a custom icon.
const ICONS_SUBKEY: &str = "Software\\ArcThumb\\Icons";

/// Largest source image accepted for a custom icon. Icons are baked
/// into thumbnails at a few hundred pixels; anything bigger is either a
/// mistake or a decompression-bomb candidate.
const MAX_ICON_SOURCE_PX: u32 = 4096;

/// How far the icon's dominant colour is pushed toward white. The
/// border should tint the thumbnail, not shout over it.
const LIGHTEN: f32 = 0.30;

/// Minimum contrast ratio between the border colour and pure white.
/// Below this the frame disappears against a white page.
const MIN_CONTRAST: f32 = 1.6;

type Cache = Mutex<HashMap<String, Option<RgbaImage>>>;

/// Quantised colour bucket: pixel count plus the summed channels.
type ColorBucket = (u32, u64, u64, u64);

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The icon Windows shows for `ext` (with dot, e.g. `".cbz"`), trimmed
/// to its opaque bounds. `None` when the shell has nothing usable.
pub fn icon_for_ext(ext: &str) -> Option<RgbaImage> {
    let key = ext.to_ascii_lowercase();
    let custom = custom_icon_path(&key);
    // A custom icon lives at a path we chose, so keying the cache by it
    // keeps a re-picked file from serving the previous bitmap.
    let cache_key = match &custom {
        Some(path) => format!("{key}|{}", path.display()),
        None => key.clone(),
    };
    if let Some(hit) = cache().lock().ok()?.get(&cache_key) {
        return hit.clone();
    }
    let loaded = match custom {
        Some(path) => load_icon_source(&path),
        None => load_icon(&key),
    };
    crate::alog!(
        "  icon: ext={key} custom={} ok={}",
        custom_icon_path(&key).is_some(),
        loaded.is_some()
    );
    if let Ok(mut map) = cache().lock() {
        map.insert(cache_key, loaded.clone());
    }
    loaded
}

/// The shell's icon for `ext`, ignoring any stored custom icon. The
/// configuration GUI uses it to preview a reset before it is applied.
pub fn system_icon_for_ext(ext: &str) -> Option<RgbaImage> {
    let key = format!("system|{}", ext.to_ascii_lowercase());
    if let Some(hit) = cache().lock().ok()?.get(&key) {
        return hit.clone();
    }
    let loaded = load_icon(&ext.to_ascii_lowercase());
    if let Ok(mut map) = cache().lock() {
        map.insert(key, loaded.clone());
    }
    loaded
}

/// Drop every cached icon. The configuration GUI calls this after it
/// saves or clears a custom icon so its own previews pick the change up
/// without a restart; Explorer needs the usual "Regenerate thumbnails"
/// round because it holds its own process cache.
pub fn clear_cache() {
    if let Ok(mut map) = cache().lock() {
        map.clear();
    }
}

/// The custom icon saved for `ext`, if any. A registry entry pointing at
/// a file the user deleted is dropped here so the format falls back to
/// the system icon instead of failing forever.
pub fn custom_icon_path(ext: &str) -> Option<PathBuf> {
    custom_icon_path_in(ICONS_SUBKEY, ext)
}

fn custom_icon_path_in(subkey: &str, ext: &str) -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(subkey).ok()?;
    let stored: String = key.get_value(ext).ok()?;
    let path = PathBuf::from(stored.trim());
    if path.as_os_str().is_empty() {
        return None;
    }
    if !path.is_file() {
        // Stale entry: the icon file moved or was deleted.
        let _ = key.delete_value(ext);
        return None;
    }
    Some(path)
}

/// Copy `source` into the per-user icon folder as a normalised PNG and
/// record it as `ext`'s custom icon. Accepts ordinary images as well as
/// `.exe`/`.dll` files (their first icon is extracted).
pub fn set_custom_icon(ext: &str, source: &Path) -> io::Result<PathBuf> {
    let dir = icon_dir()?;
    set_custom_icon_in(ICONS_SUBKEY, ext, source, &dir)
}

fn set_custom_icon_in(subkey: &str, ext: &str, source: &Path, dir: &Path) -> io::Result<PathBuf> {
    let icon = load_icon_source(source).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("no usable icon in {}", source.display()),
        )
    })?;
    fs::create_dir_all(dir)?;
    let name = format!("{}.png", ext.trim_start_matches('.'));
    let dest = dir.join(name);
    icon.save(&dest).map_err(io::Error::other)?;

    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(subkey)?;
    key.set_value(ext, &dest.to_string_lossy().to_string())?;
    Ok(dest)
}

/// Remove `ext`'s custom icon: registry value first, then the PNG this
/// module saved for it.
pub fn clear_custom_icon(ext: &str) -> io::Result<()> {
    clear_custom_icon_in(ICONS_SUBKEY, ext, &icon_dir().unwrap_or_default())
}

fn clear_custom_icon_in(subkey: &str, ext: &str, dir: &Path) -> io::Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let path = custom_icon_path_in(subkey, ext);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = match hkcu.open_subkey_with_flags(subkey, winreg::enums::KEY_WRITE) {
        Ok(key) => key,
        // Nothing stored, nothing to clear.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    match key.delete_value(ext) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if let Some(path) = path
        && path.starts_with(dir)
    {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

/// Per-user folder holding the normalised custom icons.
fn icon_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))?;
    Ok(base.join("ArcThumb").join("icons"))
}

/// Load one image from `path` as RGBA, trimming transparent padding.
///
/// `.exe`, `.dll` and `.icl` files go through the shell's icon
/// extractor; everything else is decoded as an ordinary image.
pub fn load_icon_source(path: &Path) -> Option<RgbaImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(ext.as_str(), "exe" | "dll" | "icl") {
        let image = extract_icon(&path.to_string_lossy(), 0)?;
        return Some(trim_transparent(&image));
    }
    let image = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    if image.width() > MAX_ICON_SOURCE_PX || image.height() > MAX_ICON_SOURCE_PX {
        return None;
    }
    Some(trim_transparent(&image.to_rgba8()))
}

fn load_icon(ext: &str) -> Option<RgbaImage> {
    // Registry first: `ProgID\DefaultIcon` names the exact .ico/.exe the
    // Shell would draw. `SHGetFileInfoW` consults a per-process icon
    // cache that can be stale (it handed us Bandizip's *application*
    // icon for `.7z` while the border colour, computed from the same
    // call a moment earlier, was the green file-type icon).
    if let Some(icon) = load_icon_from_registry(ext) {
        return Some(trim_transparent(&icon));
    }
    load_icon_from_shell(ext).map(|icon| trim_transparent(&icon))
}

/// Resolve `<ext>` → ProgID → `DefaultIcon` → `ExtractIconExW`.
fn load_icon_from_registry(ext: &str) -> Option<RgbaImage> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CLASSES_ROOT;

    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    let progid: String = hkcr.open_subkey(ext).ok()?.get_value("").ok()?;
    if progid.trim().is_empty() {
        return None;
    }
    let default_icon: String = hkcr
        .open_subkey(format!("{progid}\\DefaultIcon"))
        .ok()?
        .get_value("")
        .ok()?;
    let (path, index) = parse_icon_location(&default_icon)?;
    extract_icon(&path, index)
}

/// `"C:\x\app.exe,3"`, `"C:\x\icon.ico"`, or the quoted variants.
fn parse_icon_location(value: &str) -> Option<(String, i32)> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(rest) = value.strip_prefix('"') {
        let end = rest.find('"')?;
        let path = rest[..end].to_string();
        let tail = rest[end + 1..].trim_start_matches(',').trim();
        let index = tail.parse().unwrap_or(0);
        return Some((path, index));
    }
    if let Some((path, idx)) = value.rsplit_once(',')
        && let Ok(index) = idx.trim().parse::<i32>()
    {
        return Some((path.trim().to_string(), index));
    }
    Some((value.to_string(), 0))
}

fn extract_icon(path: &str, index: i32) -> Option<RgbaImage> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut large = HICON::default();
    let got = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), index, Some(&mut large), None, 1) };
    if got == 0 || large.0.is_null() {
        return None;
    }
    let image = unsafe { hicon_to_rgba(large) };
    unsafe {
        let _ = DestroyIcon(large);
    }
    image
}

fn load_icon_from_shell(ext: &str) -> Option<RgbaImage> {
    let name = format!("placeholder{ext}");
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();

    let mut info = SHFILEINFOW::default();
    let got = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    if got == 0 || info.hIcon.0.is_null() {
        return None;
    }

    let image = unsafe { hicon_to_rgba(info.hIcon) };
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    image
}

/// Convert an `HICON` into straight-alpha RGBA. GDI hands back an icon
/// bitmap, which is top-down only after we ask for a negative height.
unsafe fn hicon_to_rgba(hicon: HICON) -> Option<RgbaImage> {
    let mut icon_info = ICONINFO::default();
    unsafe { GetIconInfo(hicon, &mut icon_info) }.ok()?;

    let color = icon_info.hbmColor;
    let mask = icon_info.hbmMask;
    let result = if color.0.is_null() {
        None
    } else {
        unsafe { hbitmap_to_rgba(color) }
    };

    if !color.0.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(color.0));
        }
    }
    if !mask.0.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(mask.0));
        }
    }
    result
}

unsafe fn hbitmap_to_rgba(hbm: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<RgbaImage> {
    let mut bitmap = BITMAP::default();
    let copied = unsafe {
        GetObjectW(
            HGDIOBJ(hbm.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bitmap as *mut _ as *mut core::ffi::c_void),
        )
    };
    if copied == 0 {
        return None;
    }
    let (w, h) = (bitmap.bmWidth, bitmap.bmHeight);
    if w <= 0 || h <= 0 {
        return None;
    }

    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
    let hdc = unsafe { GetDC(None) };
    let lines = unsafe {
        GetDIBits(
            hdc,
            hbm,
            0,
            h as u32,
            Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        unsafe { ReleaseDC(None, hdc) };
        return None;
    }
    unsafe { ReleaseDC(None, hdc) };

    let mut out = RgbaImage::new(w as u32, h as u32);
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let i = ((y as usize * w as usize) + x as usize) * 4;
            let (b, g, r, a) = (pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]);
            let (r, g, b) = if a == 0 {
                (0, 0, 0)
            } else {
                (
                    unpremultiply(r, a),
                    unpremultiply(g, a),
                    unpremultiply(b, a),
                )
            };
            out.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }
    Some(out)
}

/// Icon bitmaps carry premultiplied alpha; we blend with straight alpha.
fn unpremultiply(channel: u8, alpha: u8) -> u8 {
    let v = (channel as u32 * 255 + alpha as u32 / 2) / alpha as u32;
    v.min(255) as u8
}

/// Shave off the fully transparent frame most icons carry, so the
/// badge's white plate is filled by the artwork rather than padding.
fn trim_transparent(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y).0[3] > 8 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return img.clone();
    }
    image::imageops::crop_imm(img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

/// The colour the border should use for `ext` when the user has not
/// picked one: the icon's dominant saturated colour, lightened.
pub fn border_color_for_ext(ext: &str) -> Rgba<u8> {
    let [r, g, b] = border_rgb_for_ext(ext);
    Rgba([r, g, b, 255])
}

/// Same as [`border_color_for_ext`], but as plain RGB for callers
/// (the config GUI) that should not depend on the `image` crate.
pub fn border_rgb_for_ext(ext: &str) -> [u8; 3] {
    match icon_for_ext(ext) {
        Some(icon) => border_rgb_for_image(&icon),
        None => [
            FALLBACK_BORDER.0[0],
            FALLBACK_BORDER.0[1],
            FALLBACK_BORDER.0[2],
        ],
    }
}

/// The border colour an image yields: its dominant saturated colour,
/// lightened, with the contrast guard applied. Used both for the
/// registered extension icon and for a custom icon the user just picked
/// (which has not been saved to the registry yet).
pub fn border_rgb_for_image(img: &RgbaImage) -> [u8; 3] {
    match dominant_color(img) {
        Some(rgb) => ensure_contrast(lighten(rgb, LIGHTEN), MIN_CONTRAST),
        None => [
            FALLBACK_BORDER.0[0],
            FALLBACK_BORDER.0[1],
            FALLBACK_BORDER.0[2],
        ],
    }
}

/// Most frequent *saturated* colour in `img`, ignoring transparent
/// pixels, near-black and grey. Icons are small and anti-aliased, so
/// the histogram is quantised to 5 bits per channel and each bucket
/// contributes its average colour.
pub fn dominant_color(img: &RgbaImage) -> Option<[u8; 3]> {
    let mut buckets: HashMap<(u8, u8, u8), ColorBucket> = HashMap::new();
    for pixel in img.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        if max < 0.10 {
            continue; // near black
        }
        let saturation = (max - min) / max;
        if saturation < 0.18 {
            continue; // grey / white
        }
        let entry = buckets
            .entry((r / 32, g / 32, b / 32))
            .or_insert((0, 0, 0, 0));
        entry.0 += 1;
        entry.1 += r as u64;
        entry.2 += g as u64;
        entry.3 += b as u64;
    }
    buckets
        .into_iter()
        .max_by_key(|(_, counts)| counts.0)
        .map(|(_, (n, r, g, b))| {
            [
                (r / n as u64) as u8,
                (g / n as u64) as u8,
                (b / n as u64) as u8,
            ]
        })
}

/// Mix `rgb` toward white by `amount` (0..=1).
pub fn lighten(rgb: [u8; 3], amount: f32) -> [u8; 3] {
    let a = amount.clamp(0.0, 1.0);
    let mix = |c: u8| (c as f32 + (255.0 - c as f32) * a).round() as u8;
    [mix(rgb[0]), mix(rgb[1]), mix(rgb[2])]
}

/// Darken `rgb` until it has at least `min_ratio` contrast against
/// pure white. Keeps an almost-white dominant colour visible as a
/// frame instead of dissolving into the page.
pub fn ensure_contrast(rgb: [u8; 3], min_ratio: f32) -> [u8; 3] {
    let mut out = rgb;
    for _ in 0..32 {
        if contrast_with_white(out) >= min_ratio {
            break;
        }
        out = [
            (out[0] as f32 * 0.92).round() as u8,
            (out[1] as f32 * 0.92).round() as u8,
            (out[2] as f32 * 0.92).round() as u8,
        ];
    }
    out
}

fn contrast_with_white(rgb: [u8; 3]) -> f32 {
    let l = relative_luminance(rgb);
    1.05 / (l + 0.05)
}

fn relative_luminance(rgb: [u8; 3]) -> f32 {
    let channel = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway `HKCU` subkey, removed on drop. Mirrors the helper
    /// in `settings::tests`.
    struct ScratchSubkey(String);

    impl ScratchSubkey {
        fn new(tag: &str) -> Self {
            use std::time::{SystemTime, UNIX_EPOCH};
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            let pid = std::process::id();
            let path = format!("Software\\ArcThumb_test\\icons_{tag}_{pid}_{nanos}");
            let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
            let _ = hkcu.delete_subkey_all(&path);
            Self(path)
        }
        fn path(&self) -> &str {
            &self.0
        }
    }

    impl Drop for ScratchSubkey {
        fn drop(&mut self) {
            let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
            let _ = hkcu.delete_subkey_all(&self.0);
        }
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("arcthumb_icons_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    #[test]
    fn custom_icon_round_trips_through_the_registry_and_disk() {
        let key = ScratchSubkey::new("roundtrip");
        let dir = scratch_dir("roundtrip");
        let source = dir.join("pick.png");
        RgbaImage::from_pixel(24, 24, Rgba([0, 160, 255, 255]))
            .save(&source)
            .expect("write source png");

        let stored = set_custom_icon_in(key.path(), ".cbz", &source, &dir).expect("set icon");
        assert!(stored.is_file(), "normalised png was written");
        assert_eq!(
            custom_icon_path_in(key.path(), ".cbz"),
            Some(stored.clone())
        );

        let icon = load_icon_source(&stored).expect("reload stored icon");
        let [r, g, b] = border_rgb_for_image(&icon);
        assert!(b > r && b > g, "blue dominates: {r},{g},{b}");

        clear_custom_icon_in(key.path(), ".cbz", &dir).expect("clear icon");
        assert_eq!(custom_icon_path_in(key.path(), ".cbz"), None);
        assert!(!stored.exists(), "the stored png is removed");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stale_icon_path_falls_back_and_cleans_up() {
        let key = ScratchSubkey::new("stale");
        let dir = scratch_dir("stale");
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let (reg, _) = hkcu.create_subkey(key.path()).expect("scratch key");
        let gone = dir.join("missing.png");
        reg.set_value(".cbz", &gone.to_string_lossy().to_string())
            .expect("write stale value");

        assert_eq!(custom_icon_path_in(key.path(), ".cbz"), None);
        assert!(
            reg.get_value::<String, _>(".cbz").is_err(),
            "the dangling registry value is dropped"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lighten_moves_toward_white() {
        assert_eq!(lighten([0, 0, 0], 0.0), [0, 0, 0]);
        assert_eq!(lighten([0, 0, 0], 1.0), [255, 255, 255]);
        assert_eq!(lighten([255, 255, 255], 0.5), [255, 255, 255]);
        let out = lighten([200, 100, 50], 0.3);
        assert!(out[0] > 200 && out[1] > 100 && out[2] > 50);
    }

    #[test]
    fn contrast_guard_darkens_near_white() {
        let fixed = ensure_contrast([250, 250, 250], MIN_CONTRAST);
        assert!(contrast_with_white(fixed) >= MIN_CONTRAST);
        // A colour that already has enough contrast is left alone.
        assert_eq!(ensure_contrast([10, 60, 120], MIN_CONTRAST), [10, 60, 120]);
    }

    #[test]
    fn dominant_color_ignores_grey_and_transparent() {
        let mut img = RgbaImage::new(8, 8);
        for pixel in img.pixels_mut() {
            *pixel = Rgba([128, 128, 128, 255]); // grey: ignored
        }
        assert_eq!(dominant_color(&img), None);

        for y in 0..8 {
            for x in 0..8 {
                if x < 4 {
                    img.put_pixel(x, y, Rgba([10, 90, 220, 255]));
                } else {
                    img.put_pixel(x, y, Rgba([10, 90, 220, 0])); // transparent
                }
            }
        }
        let rgb = dominant_color(&img).expect("a saturated colour");
        assert!(rgb[2] > rgb[0], "blue should dominate: {rgb:?}");
    }

    #[test]
    fn icon_lookup_never_returns_a_blank_image() {
        // On Windows the shell always has *some* icon for an extension,
        // even an unknown one (the generic document icon). We only
        // assert the call does not panic and, when it succeeds, the
        // image is non-empty.
        if let Some(icon) = icon_for_ext(".cbz") {
            assert!(icon.width() > 0 && icon.height() > 0);
        }
    }
}
