//! Per-format preview cards for the configuration GUI.
//!
//! Each card shows the same cover at a portrait (3:4) and a landscape
//! (4:3) aspect, with the current border/badge settings baked in by the
//! same code the thumbnail provider uses. The base image is
//! `assets/thumbnail.png`; it is cropped/scaled once at startup because
//! rescaling a 2816×1536 source on every slider tick would be wasteful.
//!
//! Previews honour the master toggles: switching the border or the
//! badge off shows the bare cover, exactly like Explorer would.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use arcthumb::assoc_icon;
use arcthumb::overlay;
use arcthumb::settings::Settings;
use image::{RgbaImage, imageops};
use slint::{Image, SharedPixelBuffer};

/// Card preview sizes. Keep in sync with the `Image` sizes in
/// `ui/main.slint`.
pub const PORTRAIT_W: u32 = 84;
pub const PORTRAIT_H: u32 = 112;
pub const LANDSCAPE_W: u32 = 112;
pub const LANDSCAPE_H: u32 = 84;

static THUMBNAIL: &[u8] = include_bytes!("../../../assets/thumbnail.png");

/// Which icon a preview should show for a format.
#[derive(Clone, Copy)]
pub enum PreviewIcon<'a> {
    /// Whatever is registered right now (custom icon or shell icon).
    Stored,
    /// The shell's icon, ignoring a stored custom icon. Used after
    /// "reset" was clicked but the change has not been applied yet.
    System,
    /// A file the user picked but has not applied yet.
    File(&'a Path),
}

/// Renders the per-format preview pairs and caches custom icons loaded
/// from disk so dragging a slider does not re-decode them.
pub struct PreviewRenderer {
    portrait: RgbaImage,
    landscape: RgbaImage,
    icons: HashMap<PathBuf, Option<RgbaImage>>,
}

impl PreviewRenderer {
    pub fn new() -> Self {
        let source = image::load_from_memory(THUMBNAIL)
            .expect("assets/thumbnail.png must decode")
            .to_rgba8();
        Self {
            portrait: cover_crop(&source, PORTRAIT_W, PORTRAIT_H),
            landscape: cover_crop(&source, LANDSCAPE_W, LANDSCAPE_H),
            icons: HashMap::new(),
        }
    }

    /// The two preview images for `ext`. `allowed` mirrors the
    /// per-extension overlay toggle, so a format that is switched off in
    /// the grid shows a bare cover too.
    pub fn render(
        &mut self,
        ext: &str,
        settings: &Settings,
        allowed: bool,
        icon: PreviewIcon<'_>,
    ) -> (Image, Image) {
        let icon = self.icon_for(ext, icon);
        let mut portrait = self.portrait.clone();
        let mut landscape = self.landscape.clone();
        if allowed {
            overlay::render_cues(&mut portrait, ext, settings, icon.as_ref());
            overlay::render_cues(&mut landscape, ext, settings, icon.as_ref());
        }
        (to_image(&portrait), to_image(&landscape))
    }

    /// The colour the border would take in "auto" mode for this format,
    /// using the icon the preview is showing (a pending pick included).
    pub fn border_rgb(&mut self, ext: &str, icon: PreviewIcon<'_>) -> [u8; 3] {
        match self.icon_for(ext, icon) {
            Some(icon) => assoc_icon::border_rgb_for_image(&icon),
            None => assoc_icon::border_rgb_for_ext(ext),
        }
    }

    /// The badge icon for `ext`, for the small preview next to the
    /// picker button. Pending picks are honoured.
    pub fn icon_image(&mut self, ext: &str, icon: PreviewIcon<'_>) -> Image {
        match self.icon_for(ext, icon) {
            Some(img) => to_image(&img),
            None => Image::default(),
        }
    }

    fn icon_for(&mut self, ext: &str, icon: PreviewIcon<'_>) -> Option<RgbaImage> {
        match icon {
            PreviewIcon::Stored => assoc_icon::icon_for_ext(ext),
            PreviewIcon::System => assoc_icon::system_icon_for_ext(ext),
            PreviewIcon::File(path) => {
                if let Some(hit) = self.icons.get(path) {
                    return hit.clone();
                }
                let loaded = assoc_icon::load_icon_source(path);
                self.icons.insert(path.to_path_buf(), loaded.clone());
                loaded
            }
        }
    }
}

impl Default for PreviewRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// Scale `source` until it covers `tw`×`th`, then centre-crop.
fn cover_crop(source: &RgbaImage, tw: u32, th: u32) -> RgbaImage {
    let (sw, sh) = source.dimensions();
    if sw == 0 || sh == 0 {
        return RgbaImage::new(tw.max(1), th.max(1));
    }
    let scale = (tw as f32 / sw as f32).max(th as f32 / sh as f32);
    let rw = ((sw as f32 * scale).ceil() as u32).max(tw);
    let rh = ((sh as f32 * scale).ceil() as u32).max(th);
    let scaled = imageops::resize(source, rw, rh, imageops::FilterType::Lanczos3);
    let x = (rw - tw) / 2;
    let y = (rh - th) / 2;
    imageops::crop_imm(&scaled, x, y, tw, th).to_image()
}

fn to_image(img: &RgbaImage) -> Image {
    let buffer = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        img.as_raw(),
        img.width(),
        img.height(),
    );
    Image::from_rgba8(buffer)
}
