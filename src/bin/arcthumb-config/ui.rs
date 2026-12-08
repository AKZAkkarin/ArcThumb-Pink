//! The ArcThumb settings dialog, built on Slint.
//!
//! The layout and widget tree live in `ui/main.slint`. This module
//! wires the Slint window to the rest of the binary: loads the
//! initial model from the registry, pushes it into the Slint
//! properties, hooks up the menu and button callbacks, and
//! delegates sub-dialogs (About / Donation) to the `dialogs` module.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use arcthumb::assoc_icon;
use arcthumb::elevation;
use arcthumb::registry::{EXTENSIONS, Scope};
use arcthumb::settings::{
    BadgePosition, MAX_BADGE_SCALE, MAX_BORDER_THICKNESS, MIN_BADGE_SCALE, MIN_BORDER_THICKNESS,
    SUPPORTED_IMAGE_EXTS, Settings, SortOrder,
};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, Timer, VecModel};

use crate::apply::{self, ApplyAction, RealRegistryOps};
use crate::cache;
use crate::cli;
use crate::dialogs;
use crate::donation;
use crate::elevate::{self, Elevated};
use crate::extension_model::ExtensionModel;
use crate::file_dialog;
use crate::locale::{self, LanguageChoice, Strings};
use crate::message_box;
use crate::preview::{PreviewIcon, PreviewRenderer};
use crate::state::{self, EXT_COUNT, UiModel};

slint::include_modules!();

// `slint::include_modules!()` emits `pub` types directly into this
// module, so sibling modules access them as `crate::ui::ExtensionEntry`
// (and `crate::ui::AboutDialog` etc.) without an explicit re-export.

/// Launch the settings GUI. Blocks on the Slint event loop.
pub fn run_gui() -> Result<(), slint::PlatformError> {
    let strings: &'static Strings = locale::current();
    let window = MainWindow::new()?;
    apply_strings(&window, strings);

    let initial_model = UiModel::load();
    let lists = ExtensionLists::from_model(&initial_model);
    lists.bind(&window);

    // Per-format preview state: the pending custom icons (staged until
    // Apply) and the renderer that bakes the preview bitmaps.
    let pending: Rc<RefCell<Vec<Option<Option<PathBuf>>>>> =
        Rc::new(RefCell::new(vec![None; EXT_COUNT]));
    let renderer = Rc::new(RefCell::new(PreviewRenderer::new()));
    let styles: Rc<VecModel<FormatStyle>> = Rc::new(VecModel::from(build_format_styles(
        &initial_model.settings,
        &pending.borrow(),
        &mut renderer.borrow_mut(),
    )));
    window.set_format_styles(ModelRc::from(styles.clone()));

    // Drain pending `changed` handlers *before* we push the loaded
    // values. The Sort and Cover ComboBoxes reset their current-index
    // to 0 whenever their `model` changes (see combobox-base.slint:
    // `changed model => reset-current()`), and the model does change
    // once here — `apply_strings` above swapped the dropdown labels
    // from their empty defaults to the localized strings. That reset is
    // queued, not immediate: it would otherwise fire on the first
    // event-loop iteration, *after* push_model, and snap both dropdowns
    // back to the first item. Running the handlers now consumes the
    // reset while the indices are still 0 anyway, so the values we push
    // next are the final word. The two-way (`<=>`) bindings in
    // main.slint are what let push_model drive the index afterwards; a
    // one-way binding would have been severed by the reset's assignment.
    slint::platform::update_timers_and_animations();
    push_model(&window, &initial_model);
    // Same ordering constraint as push_model: the language dropdown is
    // a ComboBox whose model was just localized.
    window.set_language_index(locale::language_override().to_index());
    let state = Rc::new(RefCell::new(initial_model));

    // OK
    {
        let weak = window.as_weak();
        let state = Rc::clone(&state);
        let lists = lists.clone();
        let styles = styles.clone();
        let pending = pending.clone();
        let renderer = renderer.clone();
        window.on_ok_clicked(move || {
            if let Some(w) = weak.upgrade()
                && apply_changes(&w, &state, &lists, strings, &styles, &pending, &renderer)
            {
                let _ = w.hide();
            }
        });
    }

    // Apply
    {
        let weak = window.as_weak();
        let state = Rc::clone(&state);
        let lists = lists.clone();
        let styles = styles.clone();
        let pending = pending.clone();
        let renderer = renderer.clone();
        window.on_apply_clicked(move || {
            if let Some(w) = weak.upgrade() {
                let _ = apply_changes(&w, &state, &lists, strings, &styles, &pending, &renderer);
            }
        });
    }

    // Cancel
    {
        let weak = window.as_weak();
        window.on_cancel_clicked(move || {
            if let Some(w) = weak.upgrade() {
                let _ = w.hide();
            }
        });
    }

    // Regenerate
    window.on_regenerate_clicked(move || {
        handle_regenerate(strings);
    });

    // Live refresh: the Slint side fires this whenever a control that
    // affects the previews changes value.
    {
        let weak = window.as_weak();
        let lists = lists.clone();
        let styles = styles.clone();
        let pending = pending.clone();
        let renderer = renderer.clone();
        window.on_style_preview_changed(move || {
            if let Some(w) = weak.upgrade() {
                refresh_styles(&w, &lists, &styles, &pending, &renderer);
            }
        });
    }

    // Per-format colour picker: the swatch inside each card plus its
    // in-window dialog.
    {
        let editing = Rc::new(std::cell::Cell::new(0usize));

        let weak = window.as_weak();
        let styles_click = styles.clone();
        let editing_click = editing.clone();
        window.on_format_color_clicked(move |index| {
            if let Some(w) = weak.upgrade() {
                let idx = (index.max(0) as usize).min(EXT_COUNT.saturating_sub(1));
                if let Some(row) = styles_click.row_data(idx) {
                    w.set_edit_r(i32::from(row.swatch.red()));
                    w.set_edit_g(i32::from(row.swatch.green()));
                    w.set_edit_b(i32::from(row.swatch.blue()));
                    editing_click.set(idx);
                    w.set_color_dialog_open(true);
                }
            }
        });

        let weak = window.as_weak();
        let styles_ok = styles.clone();
        let editing_ok = editing.clone();
        let lists_ok = lists.clone();
        let pending_ok = pending.clone();
        let renderer_ok = renderer.clone();
        window.on_color_ok_clicked(move || {
            if let Some(w) = weak.upgrade() {
                let idx = editing_ok.get();
                if idx < EXT_COUNT {
                    let swatch = Color::from_rgb_u8(
                        w.get_edit_r().clamp(0, 255) as u8,
                        w.get_edit_g().clamp(0, 255) as u8,
                        w.get_edit_b().clamp(0, 255) as u8,
                    );
                    if let Some(mut row) = styles_ok.row_data(idx) {
                        row.swatch = swatch;
                        row.auto = false;
                        styles_ok.set_row_data(idx, row);
                    }
                    refresh_styles(&w, &lists_ok, &styles_ok, &pending_ok, &renderer_ok);
                }
                w.set_color_dialog_open(false);
            }
        });

        let weak = window.as_weak();
        let styles_reset = styles.clone();
        let editing_reset = editing.clone();
        let lists_reset = lists.clone();
        let pending_reset = pending.clone();
        let renderer_reset = renderer.clone();
        window.on_color_reset_clicked(move || {
            if let Some(w) = weak.upgrade() {
                let idx = editing_reset.get();
                if idx < EXT_COUNT {
                    let ext = EXTENSIONS[idx];
                    let derived = {
                        let pending_rows = pending_reset.borrow();
                        let spec = icon_spec(&pending_rows[idx]);
                        renderer_reset.borrow_mut().border_rgb(ext, spec)
                    };
                    if let Some(mut row) = styles_reset.row_data(idx) {
                        row.swatch = Color::from_rgb_u8(derived[0], derived[1], derived[2]);
                        row.auto = true;
                        styles_reset.set_row_data(idx, row);
                    }
                    refresh_styles(
                        &w,
                        &lists_reset,
                        &styles_reset,
                        &pending_reset,
                        &renderer_reset,
                    );
                }
                w.set_color_dialog_open(false);
            }
        });

        let weak = window.as_weak();
        window.on_color_cancel_clicked(move || {
            if let Some(w) = weak.upgrade() {
                w.set_color_dialog_open(false);
            }
        });
    }

    // Pick a custom icon for one format. The file is validated now but
    // only copied to disk and written to the registry on Apply/OK, so
    // Cancel leaves the installed state alone.
    {
        let weak = window.as_weak();
        let lists_pick = lists.clone();
        let styles_pick = styles.clone();
        let pending_pick = pending.clone();
        let renderer_pick = renderer.clone();
        window.on_pick_icon_clicked(move |index| {
            if let Some(w) = weak.upgrade() {
                let idx = (index.max(0) as usize).min(EXT_COUNT.saturating_sub(1));
                let Some(path) = file_dialog::pick_icon_file(strings.btn_pick_icon) else {
                    return;
                };
                if assoc_icon::load_icon_source(&path).is_none() {
                    message_box::error(strings.error_title, strings.error_icon_load);
                    return;
                }
                pending_pick.borrow_mut()[idx] = Some(Some(path));
                refresh_styles(&w, &lists_pick, &styles_pick, &pending_pick, &renderer_pick);
            }
        });
    }

    // Restore the default (system) icon for one format. The colour is
    // left untouched; in auto mode it follows the restored icon. Also
    // staged until Apply.
    {
        let weak = window.as_weak();
        let lists_clear = lists.clone();
        let styles_clear = styles.clone();
        let pending_clear = pending.clone();
        let renderer_clear = renderer.clone();
        window.on_reset_format_clicked(move |index| {
            if let Some(w) = weak.upgrade() {
                let idx = (index.max(0) as usize).min(EXT_COUNT.saturating_sub(1));
                pending_clear.borrow_mut()[idx] = Some(None);
                refresh_styles(
                    &w,
                    &lists_clear,
                    &styles_clear,
                    &pending_clear,
                    &renderer_clear,
                );
            }
        });
    }

    // Help → Support — opens the support page in the browser. The
    // page hosts the platform links, so they can change without an
    // app rebuild.
    window.on_donate_clicked(move || {
        donation::open_url(strings.support_url);
    });

    // Help → About
    window.on_about_clicked(move || {
        dialogs::show_about(strings);
    });

    // File → Exit
    {
        let weak = window.as_weak();
        window.on_exit_clicked(move || {
            if let Some(w) = weak.upgrade() {
                let _ = w.hide();
            }
        });
    }

    // Donation prompt — fires once after the event loop starts so we
    // can show a Slint window (which only paints while the loop is
    // running). `Timer::single_shot` is the associated form that
    // self-manages: do NOT use `Timer::default().start(...)` here,
    // because that returns an owned `Timer` whose `Drop` cancels the
    // timer immediately when the value goes out of scope.
    let donation_version = donation::should_show_donation();
    // Recorded on every launch, prompt or not: the next launch compares
    // against it to tell whether the binary was updated in between.
    donation::record_run_version();
    if let Some(ver) = donation_version {
        Timer::single_shot(Duration::ZERO, move || {
            dialogs::show_donation_dialog(&ver, strings);
        });
    }

    window.run()?;
    Ok(())
}

// =============================================================================
// Extension-list bundle
// =============================================================================

/// The toggle lists ArcThumb exposes in the GUI: the per-archive
/// shell registration list, the per-image-format thumbnail
/// eligibility list, and the per-archive overlay list. Bundled so
/// `run_gui` doesn't have to clone and pass each `ExtensionModel`
/// through every callback.
#[derive(Clone)]
struct ExtensionLists {
    archive: ExtensionModel,
    image: ExtensionModel,
    overlay: ExtensionModel,
}

impl ExtensionLists {
    fn from_model(m: &UiModel) -> Self {
        Self {
            archive: ExtensionModel::from_enabled(&m.ext_enabled),
            image: ExtensionModel::from_names_and_enabled(
                SUPPORTED_IMAGE_EXTS,
                &m.image_ext_enabled,
            ),
            overlay: ExtensionModel::from_enabled(&state::overlay_ext_mask_to_vec(
                m.settings.overlay_exts_mask,
            )),
        }
    }

    fn bind(&self, window: &MainWindow) {
        window.set_extensions(self.archive.as_model());
        window.set_image_extensions(self.image.as_model());
        window.set_overlay_extensions(self.overlay.as_model());
        let archive = self.archive.clone();
        window.on_toggle_extension(move |i| archive.toggle(i as usize));
        let image = self.image.clone();
        window.on_toggle_image_extension(move |i| image.toggle(i as usize));
        let overlay = self.overlay.clone();
        window.on_toggle_overlay_extension(move |i| overlay.toggle(i as usize));
    }

    fn refresh_from(&self, m: &UiModel) {
        self.archive.replace_enabled(&m.ext_enabled);
        self.image.replace_enabled(&m.image_ext_enabled);
        self.overlay
            .replace_enabled(&state::overlay_ext_mask_to_vec(
                m.settings.overlay_exts_mask,
            ));
    }
}

// =============================================================================
// Model ⇄ Slint properties
// =============================================================================

// =============================================================================
// Per-format border colours
// =============================================================================

/// Which icon a card shows: the staged pick, the shell icon after a
/// staged reset, or whatever is registered right now.
fn icon_spec(staged: &Option<Option<PathBuf>>) -> PreviewIcon<'_> {
    match staged {
        None => PreviewIcon::Stored,
        Some(None) => PreviewIcon::System,
        Some(Some(path)) => PreviewIcon::File(path.as_path()),
    }
}

/// One card per registered extension: the two previews, the colour button
/// (hex label plus a readable text colour) and the flags that decide
/// whether the colour is icon-derived.
fn build_format_styles(
    settings: &Settings,
    staged_icons: &[Option<Option<PathBuf>>],
    renderer: &mut PreviewRenderer,
) -> Vec<FormatStyle> {
    EXTENSIONS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let staged = &staged_icons[i];
            let spec = icon_spec(staged);
            let (portrait, landscape) =
                renderer.render(name, settings, settings.overlay_allowed_for(name), spec);
            let (rgb, auto) = match settings.border_colors[i] {
                Some(rgb) => (rgb, false),
                None => (renderer.border_rgb(name, spec), true),
            };
            let has_custom_icon = match staged {
                Some(new_icon) => new_icon.is_some(),
                None => assoc_icon::custom_icon_path(name).is_some(),
            };
            // White text on a dark button, near-black on a light one.
            let luminance =
                0.299 * f32::from(rgb[0]) + 0.587 * f32::from(rgb[1]) + 0.114 * f32::from(rgb[2]);
            let swatch_fg = if luminance > 150.0 {
                Color::from_rgb_u8(20, 20, 20)
            } else {
                Color::from_rgb_u8(255, 255, 255)
            };
            let icon = renderer.icon_image(name, spec);
            FormatStyle {
                name: SharedString::from(*name),
                swatch: Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]),
                swatch_label: SharedString::from(format!(
                    "#{:02X}{:02X}{:02X}",
                    rgb[0], rgb[1], rgb[2]
                )),
                swatch_fg,
                auto,
                has_custom_icon,
                portrait,
                landscape,
                icon,
            }
        })
        .collect()
}

/// Re-render every card from the current control values. Called from the
/// Slint `style_preview_changed` callback and after colour/icon edits.
fn refresh_styles(
    window: &MainWindow,
    lists: &ExtensionLists,
    styles: &Rc<VecModel<FormatStyle>>,
    staged_icons: &Rc<RefCell<Vec<Option<Option<PathBuf>>>>>,
    renderer: &Rc<RefCell<PreviewRenderer>>,
) {
    let (settings, _, _) = collect_from_ui(window, lists);
    let staged = staged_icons.borrow();
    let mut renderer = renderer.borrow_mut();
    let rows = build_format_styles(&settings, &staged, &mut renderer);
    for (i, row) in rows.into_iter().enumerate() {
        styles.set_row_data(i, row);
    }
}

/// Copy or delete every staged icon. Runs on Apply/OK; Cancel never
/// reaches this. Returns `false` when any file operation failed (the
/// user already saw a message box).
fn commit_icon_changes(
    staged_icons: &Rc<RefCell<Vec<Option<Option<PathBuf>>>>>,
    strings: &Strings,
) -> bool {
    let mut failures = Vec::new();
    for (i, staged) in staged_icons.borrow().iter().enumerate() {
        let ext = EXTENSIONS[i];
        let result = match staged {
            None => Ok(()),
            Some(Some(path)) => assoc_icon::set_custom_icon(ext, path).map(|_| ()),
            Some(None) => assoc_icon::clear_custom_icon(ext),
        };
        if let Err(e) = result {
            failures.push(format!("{ext}: {e}"));
        }
    }
    assoc_icon::clear_cache();
    for slot in staged_icons.borrow_mut().iter_mut() {
        *slot = None;
    }
    if failures.is_empty() {
        return true;
    }
    message_box::error(
        strings.error_title,
        &format!("{}\n\n{}", strings.error_icon_load, failures.join("\n")),
    );
    false
}

fn apply_strings(window: &MainWindow, s: &Strings) {
    window.set_window_title(SharedString::from(s.window_title));
    window.set_menu_file(SharedString::from(s.menu_file));
    window.set_menu_file_exit(SharedString::from(s.menu_file_exit));
    window.set_menu_help(SharedString::from(s.menu_help));
    window.set_menu_help_donate(SharedString::from(s.menu_help_donate));
    window.set_menu_help_about(SharedString::from(s.menu_help_about));
    window.set_tab_files(SharedString::from(s.tab_files));
    window.set_tab_thumbnail(SharedString::from(s.tab_thumbnail));
    window.set_tab_display(SharedString::from(s.tab_display));
    window.set_group_extensions(SharedString::from(s.group_extensions));
    window.set_group_image_exts(SharedString::from(s.group_image_exts));
    window.set_group_sort(SharedString::from(s.group_sort));
    window.set_sort_natural_label(SharedString::from(s.sort_natural));
    window.set_sort_alpha_label(SharedString::from(s.sort_alphabetical));
    window.set_group_cover(SharedString::from(s.group_cover));
    window.set_cover_prefer_label(SharedString::from(s.cover_prefer));
    window.set_cover_only_label(SharedString::from(s.cover_only));
    window.set_cover_ignore_label(SharedString::from(s.cover_ignore));
    window.set_group_overlay(SharedString::from(s.group_overlay));
    window.set_regen_hint(SharedString::from(s.regen_hint));
    window.set_group_preview(SharedString::from(s.group_preview));
    window.set_group_language(SharedString::from(s.group_language));
    window.set_language_auto_label(SharedString::from(s.language_auto));
    window.set_language_hint(SharedString::from(s.language_hint));
    window.set_enable_preview_label(SharedString::from(s.cb_enable_preview));
    window.set_overlay_border_label(SharedString::from(s.cb_overlay_border));
    window.set_overlay_label_label(SharedString::from(s.cb_overlay_label));
    window.set_overlay_exts_caption(SharedString::from(s.overlay_exts_caption));
    window.set_btn_ok(SharedString::from(s.btn_ok));
    window.set_btn_cancel(SharedString::from(s.btn_cancel));
    window.set_btn_apply(SharedString::from(s.btn_apply));
    window.set_btn_regenerate(SharedString::from(s.btn_regenerate));
    window.set_cb_icon_badge_label(SharedString::from(s.cb_icon_badge));
    window.set_label_badge_position(SharedString::from(s.label_badge_position));
    window.set_pos_top_left_label(SharedString::from(s.pos_top_left));
    window.set_pos_top_right_label(SharedString::from(s.pos_top_right));
    window.set_pos_bottom_left_label(SharedString::from(s.pos_bottom_left));
    window.set_pos_bottom_right_label(SharedString::from(s.pos_bottom_right));
    window.set_pos_center_label(SharedString::from(s.pos_center));
    window.set_group_format_style(SharedString::from(s.group_format_style));
    window.set_label_thickness(SharedString::from(s.label_thickness));
    window.set_label_badge_size(SharedString::from(s.label_badge_size));
    window.set_preview_hint(SharedString::from(s.preview_hint));
    window.set_preview_portrait(SharedString::from(s.preview_portrait));
    window.set_preview_landscape(SharedString::from(s.preview_landscape));
    window.set_btn_pick_icon(SharedString::from(s.btn_pick_icon));
    window.set_btn_reset_format(SharedString::from(s.btn_reset_format));
    window.set_btn_default_icon(SharedString::from(s.btn_default_icon));
    window.set_icon_custom(SharedString::from(s.icon_custom));
    window.set_color_auto(SharedString::from(s.color_auto));
    window.set_btn_reset_color(SharedString::from(s.btn_reset_color));
    window.set_dialog_color_title(SharedString::from(s.dialog_color_title));
    window.set_channel_red(SharedString::from(s.channel_red));
    window.set_channel_green(SharedString::from(s.channel_green));
    window.set_channel_blue(SharedString::from(s.channel_blue));
}

/// Push the non-extension parts of `model` into the Slint window.
/// Extensions are handled separately by `ExtensionModel::replace_enabled`
/// because they live in a `VecModel` rather than scalar properties.
fn push_model(window: &MainWindow, model: &UiModel) {
    window.set_sort_index(if matches!(model.settings.sort_order, SortOrder::Natural) {
        0
    } else {
        1
    });
    window.set_cover_mode(state::cover_mode_to_index(model.settings.cover_mode));
    window.set_enable_preview(model.preview_enabled);
    window.set_overlay_border(model.settings.overlay_border);
    window.set_overlay_label(model.settings.overlay_label);
    window.set_icon_badge(model.settings.icon_badge);
    window.set_badge_position_index(model.settings.badge_position.to_index());
    window.set_border_thickness(i32::from(model.settings.border_thickness));
    window.set_badge_scale(i32::from(model.settings.badge_scale));
}

fn collect_from_ui(
    window: &MainWindow,
    lists: &ExtensionLists,
) -> (Settings, [bool; EXT_COUNT], bool) {
    let ext_enabled = lists.archive.enabled_array::<EXT_COUNT>();
    let sort_order = if window.get_sort_index() == 0 {
        SortOrder::Natural
    } else {
        SortOrder::Alphabetical
    };
    let image_mask = state::image_ext_vec_to_mask(&lists.image.enabled_vec());

    // Read the per-format swatches back out of the Slint model: `auto`
    // rows carry no override, so they map to `None`.
    let mut border_colors = [None; EXT_COUNT];
    let cards = window.get_format_styles();
    for i in 0..cards.row_count().min(border_colors.len()) {
        if let Some(row) = cards.row_data(i)
            && !row.auto
        {
            border_colors[i] = Some([row.swatch.red(), row.swatch.green(), row.swatch.blue()]);
        }
    }

    let settings = Settings {
        sort_order,
        cover_mode: state::cover_mode_from_index(window.get_cover_mode()),
        enabled_image_exts_mask: image_mask,
        overlay_border: window.get_overlay_border(),
        overlay_label: window.get_overlay_label(),
        overlay_exts_mask: state::overlay_ext_vec_to_mask(&lists.overlay.enabled_vec()),
        border_colors,
        border_thickness: window.get_border_thickness().clamp(
            i32::from(MIN_BORDER_THICKNESS),
            i32::from(MAX_BORDER_THICKNESS),
        ) as u8,
        badge_scale: window
            .get_badge_scale()
            .clamp(i32::from(MIN_BADGE_SCALE), i32::from(MAX_BADGE_SCALE))
            as u8,
        icon_badge: window.get_icon_badge(),
        badge_position: BadgePosition::from_index(window.get_badge_position_index()),
    };
    (settings, ext_enabled, window.get_enable_preview())
}

// =============================================================================
// Apply
// =============================================================================

fn apply_changes(
    window: &MainWindow,
    state: &Rc<RefCell<UiModel>>,
    lists: &ExtensionLists,
    strings: &Strings,
    styles: &Rc<VecModel<FormatStyle>>,
    staged_icons: &Rc<RefCell<Vec<Option<Option<PathBuf>>>>>,
    renderer: &Rc<RefCell<PreviewRenderer>>,
) -> bool {
    let (new_settings, new_ext_enabled, new_preview_enabled) = collect_from_ui(window, lists);

    let plan = apply::compute_apply_plan(
        &state.borrow(),
        new_settings,
        new_ext_enabled,
        new_preview_enabled,
    );
    // Mutate whichever hive the loaded model came from, so an Apply
    // on a per-machine install doesn't silently bifurcate into HKCU.
    let scope = state.borrow().scope;
    let ops = RealRegistryOps::new(scope);
    let (shell, local): (Vec<ApplyAction>, Vec<ApplyAction>) =
        plan.into_iter().partition(ApplyAction::touches_shell);
    // HKLM is read-only for this process unless it was started
    // elevated. Settings live in HKCU and are saved here either way;
    // the registration changes go to an elevated copy of the exe.
    let needs_elevation =
        scope == Scope::PerMachine && !shell.is_empty() && !elevation::is_elevated();
    let mut elevated_ok = true;
    let outcome = if needs_elevation {
        let outcome = apply::apply_plan(&local, &ops);
        if outcome.is_ok() {
            elevated_ok = apply_shell_elevated(scope, &shell, strings);
        }
        outcome
    } else {
        let mut plan = local;
        plan.extend(shell);
        apply::apply_plan(&plan, &ops)
    };

    if let Some(detail) = &outcome.settings_save_error {
        message_box::error(
            strings.error_title,
            &format!("{}\n\n{detail}", strings.error_save),
        );
    }
    if !outcome.failed_extensions.is_empty() {
        message_box::error(
            strings.error_title,
            &format!(
                "{}\n\nfailed: {}",
                strings.error_register,
                outcome.failed_extensions.join(", ")
            ),
        );
    }
    if let Some(detail) = &outcome.preview_error {
        message_box::error(
            strings.error_title,
            &format!("{}\n\n{detail}", strings.error_register),
        );
    }

    // The UI language is a preference of this tool, not part of the
    // thumbnail settings or the shell registration, so it stays out of
    // the apply plan. It takes effect on the next launch.
    let language = LanguageChoice::from_index(window.get_language_index());
    let mut language_ok = true;
    if language != locale::language_override()
        && let Err(e) = locale::set_language_override(language)
    {
        language_ok = false;
        message_box::error(
            strings.error_title,
            &format!("{}\n\n{e}", strings.error_save),
        );
    }

    // Staged icons land here, not on Cancel.
    let icons_ok = commit_icon_changes(staged_icons, strings);

    let reloaded = UiModel::load();
    push_model(window, &reloaded);
    lists.refresh_from(&reloaded);
    {
        let staged = staged_icons.borrow();
        let mut renderer = renderer.borrow_mut();
        let rows = build_format_styles(&reloaded.settings, &staged, &mut renderer);
        for (i, row) in rows.into_iter().enumerate() {
            styles.set_row_data(i, row);
        }
    }
    *state.borrow_mut() = reloaded;

    outcome.is_ok() && elevated_ok && language_ok && icons_ok
}

/// Hand the registration changes to an elevated copy of this exe and
/// report the result to the user. Returns `true` when they were
/// applied.
fn apply_shell_elevated(scope: Scope, shell: &[ApplyAction], strings: &Strings) -> bool {
    let mut args = vec![
        cli::APPLY_SHELL_FLAG.to_string(),
        cli::scope_arg(scope).to_string(),
    ];
    args.extend(apply::shell_actions_to_args(shell));

    let detail = match elevate::run_self_elevated(&args) {
        Ok(Elevated::Exited(0)) => return true,
        Ok(Elevated::Declined) => {
            message_box::error(strings.error_title, strings.error_elevation_declined);
            return false;
        }
        Ok(Elevated::Exited(code)) => format!("exit code {code}"),
        Err(e) => e.to_string(),
    };
    message_box::error(
        strings.error_title,
        &format!("{}\n\n{detail}", strings.error_register),
    );
    false
}

// =============================================================================
// Regenerate thumbnails
// =============================================================================

fn handle_regenerate(strings: &Strings) {
    if !message_box::confirm_warning(strings.error_title, strings.regen_confirm) {
        return;
    }
    match cache::wipe_thumbnail_cache() {
        Ok(report) if report.failed.is_empty() => {
            message_box::info(strings.error_title, strings.regen_done);
        }
        Ok(_) => {
            message_box::error(strings.error_title, strings.regen_partial);
        }
        Err(e) => {
            message_box::error(
                strings.error_title,
                &format!("{}\n\n{e}", strings.regen_partial),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    //! Slint glue tests.
    //!
    //! All Slint-touching assertions live inside a single `#[test]`
    //! function on purpose: `i_slint_backend_testing::init_no_event_loop()`
    //! pins the test platform to the thread that first called it,
    //! and the cargo test harness runs tests on independent worker
    //! threads. Splitting these into multiple `#[test]`s causes the
    //! second-and-later tests to land on a different worker and
    //! crash with "The Slint platform was initialized in another
    //! thread".
    //!
    //! Each subsection is wrapped in its own block + comment so
    //! `cargo test` failure messages still pinpoint the failing
    //! assertion. The cost of bundling them is one test entry in
    //! the report; the benefit is reliable execution under the
    //! default parallel test runner.

    use super::*;
    use arcthumb::settings::{CoverMode, SortOrder};

    fn baseline_model() -> UiModel {
        let mut ext = [false; EXT_COUNT];
        // A non-trivial subset so a flipped index is detectable.
        ext[0] = true; // .zip
        ext[2] = true; // .rar
        ext[7] = true; // .epub
        let settings = Settings::default();
        UiModel {
            image_ext_enabled: state::image_ext_mask_to_vec(settings.enabled_image_exts_mask),
            settings,
            scope: arcthumb::registry::Scope::PerUser,
            ext_enabled: ext,
            preview_enabled: true,
        }
    }

    #[test]
    fn slint_glue_round_trips_and_localises() {
        i_slint_backend_testing::init_no_event_loop();

        // ---- push_then_collect_round_trips_full_model -----------
        {
            let window = MainWindow::new().expect("create MainWindow");
            let original = baseline_model();
            let lists = ExtensionLists::from_model(&original);
            window.set_extensions(lists.archive.as_model());
            window.set_image_extensions(lists.image.as_model());

            push_model(&window, &original);
            let (settings, ext_enabled, preview) = collect_from_ui(&window, &lists);

            assert_eq!(settings, original.settings, "settings round-trip");
            assert_eq!(ext_enabled, original.ext_enabled, "ext_enabled round-trip");
            assert_eq!(preview, original.preview_enabled, "preview round-trip");
        }

        // ---- overlay toggles push then collect intact -----------
        {
            let window = MainWindow::new().expect("create MainWindow");
            let settings = Settings {
                overlay_border: true,
                overlay_label: true,
                ..Settings::default()
            };
            let model = UiModel {
                image_ext_enabled: state::image_ext_mask_to_vec(settings.enabled_image_exts_mask),
                settings,
                scope: arcthumb::registry::Scope::PerUser,
                ext_enabled: [true; EXT_COUNT],
                preview_enabled: false,
            };
            let lists = ExtensionLists::from_model(&model);
            window.set_extensions(lists.archive.as_model());
            window.set_image_extensions(lists.image.as_model());

            push_model(&window, &model);
            let (collected, _, _) = collect_from_ui(&window, &lists);
            assert!(collected.overlay_border, "border toggle round-trips");
            assert!(collected.overlay_label, "label toggle round-trips");
        }

        // ---- per-extension overlay list round-trips and toggles --
        {
            let window = MainWindow::new().expect("create MainWindow");
            let all = arcthumb::settings::default_overlay_exts_mask();
            let settings = Settings {
                overlay_label: true,
                overlay_exts_mask: all & !(1u32 << 9), // .mobi off
                ..Settings::default()
            };
            let model = UiModel {
                image_ext_enabled: state::image_ext_mask_to_vec(settings.enabled_image_exts_mask),
                settings,
                scope: arcthumb::registry::Scope::PerUser,
                ext_enabled: [true; EXT_COUNT],
                preview_enabled: false,
            };
            let lists = ExtensionLists::from_model(&model);
            lists.bind(&window);
            push_model(&window, &model);

            let (collected, ext, _) = collect_from_ui(&window, &lists);
            assert_eq!(collected, settings, "overlay list round-trips");

            // Unticking .azw in the overlay grid changes the overlay
            // mask only; the registration list is a separate model.
            lists.overlay.toggle(10);
            let (collected, ext_after, _) = collect_from_ui(&window, &lists);
            assert_eq!(
                collected.overlay_exts_mask,
                all & !(1u32 << 9) & !(1u32 << 10),
                ".mobi and .azw are off"
            );
            assert_eq!(ext_after, ext, "registration list is untouched");

            // A reload from the registry snaps the grid back.
            lists.refresh_from(&model);
            let (collected, _, _) = collect_from_ui(&window, &lists);
            assert_eq!(collected.overlay_exts_mask, settings.overlay_exts_mask);
        }

        // ---- push_then_collect_round_trips_alphabetical_no_cover
        {
            let window = MainWindow::new().expect("create MainWindow");
            let settings = Settings {
                sort_order: SortOrder::Alphabetical,
                cover_mode: CoverMode::Ignore,
                ..Settings::default()
            };
            let model = UiModel {
                image_ext_enabled: state::image_ext_mask_to_vec(settings.enabled_image_exts_mask),
                settings,
                scope: arcthumb::registry::Scope::PerUser,
                ext_enabled: [true; EXT_COUNT],
                preview_enabled: false,
            };
            let lists = ExtensionLists::from_model(&model);
            window.set_extensions(lists.archive.as_model());
            window.set_image_extensions(lists.image.as_model());

            push_model(&window, &model);
            let (settings, ext_enabled, preview) = collect_from_ui(&window, &lists);

            assert_eq!(settings.sort_order, SortOrder::Alphabetical);
            assert_eq!(settings.cover_mode, CoverMode::Ignore);
            assert_eq!(ext_enabled, [true; EXT_COUNT]);
            assert!(!preview);
        }

        // ---- cover_mode dropdown round-trips every CoverMode -------
        {
            for mode in [CoverMode::Prefer, CoverMode::Only, CoverMode::Ignore] {
                let window = MainWindow::new().expect("create MainWindow");
                let settings = Settings {
                    cover_mode: mode,
                    ..Settings::default()
                };
                let model = UiModel {
                    image_ext_enabled: state::image_ext_mask_to_vec(
                        settings.enabled_image_exts_mask,
                    ),
                    settings,
                    scope: arcthumb::registry::Scope::PerUser,
                    ext_enabled: [true; EXT_COUNT],
                    preview_enabled: false,
                };
                let lists = ExtensionLists::from_model(&model);
                window.set_extensions(lists.archive.as_model());
                window.set_image_extensions(lists.image.as_model());
                push_model(&window, &model);
                let (collected, _, _) = collect_from_ui(&window, &lists);
                assert_eq!(collected.cover_mode, mode, "cover_mode round-trip {mode:?}");
            }
        }

        // ---- dropdown indices survive the ComboBox model-change reset
        // Regression guard for #36: the Sort/Cover ComboBoxes reset
        // current-index to 0 when their model changes (label swap in
        // apply_strings). run_gui drains that reset *before* push_model,
        // and the two-way bindings let push_model set the index after.
        // Here we replay that order, then run the change handlers a
        // second time (as the first real event-loop iteration would) to
        // prove the pushed values aren't snapped back to the first item.
        {
            let window = MainWindow::new().expect("create MainWindow");
            apply_strings(&window, &locale::EN); // swaps labels -> queues reset
            slint::platform::update_timers_and_animations(); // drain reset

            let settings = Settings {
                sort_order: SortOrder::Alphabetical,
                cover_mode: CoverMode::Only,
                ..Settings::default()
            };
            let model = UiModel {
                image_ext_enabled: state::image_ext_mask_to_vec(settings.enabled_image_exts_mask),
                settings,
                scope: arcthumb::registry::Scope::PerUser,
                ext_enabled: [true; EXT_COUNT],
                preview_enabled: false,
            };
            let lists = ExtensionLists::from_model(&model);
            window.set_extensions(lists.archive.as_model());
            window.set_image_extensions(lists.image.as_model());
            push_model(&window, &model);

            // First event-loop iteration would run these again.
            slint::platform::update_timers_and_animations();

            assert_eq!(window.get_cover_mode(), 1, "cover index survives reset");
            assert_eq!(window.get_sort_index(), 1, "sort index survives reset");
        }

        // ---- toggle_extension_callback_path_via_extension_model
        {
            let window = MainWindow::new().expect("create MainWindow");
            let model = UiModel {
                settings: Settings::default(),
                scope: arcthumb::registry::Scope::PerUser,
                ext_enabled: [false; EXT_COUNT],
                image_ext_enabled: state::image_ext_mask_to_vec(
                    Settings::default().enabled_image_exts_mask,
                ),
                preview_enabled: false,
            };
            let lists = ExtensionLists::from_model(&model);
            window.set_extensions(lists.archive.as_model());
            window.set_image_extensions(lists.image.as_model());
            push_model(&window, &model);
            lists.archive.toggle(5); // .cb7
            lists.archive.toggle(11); // .azw3

            let (_, ext, _) = collect_from_ui(&window, &lists);
            assert!(ext[5], ".cb7 should be on (index 5)");
            assert!(ext[11], ".azw3 should be on (index 11)");
            for (i, on) in ext.iter().enumerate() {
                if i != 5 && i != 11 {
                    assert!(!on, "index {i} should be off");
                }
            }
        }

        // ---- apply_strings_populates_every_label_for_english ---
        // Spot-check every property `apply_strings` writes. A
        // future regression that swaps two setters or drops one
        // would leave that property as the empty default.
        {
            let window = MainWindow::new().expect("create MainWindow");
            apply_strings(&window, &locale::EN);

            assert_eq!(window.get_window_title(), locale::EN.window_title);
            assert_eq!(window.get_menu_file(), locale::EN.menu_file);
            assert_eq!(window.get_menu_file_exit(), locale::EN.menu_file_exit);
            assert_eq!(window.get_menu_help(), locale::EN.menu_help);
            assert_eq!(window.get_menu_help_donate(), locale::EN.menu_help_donate);
            assert_eq!(window.get_menu_help_about(), locale::EN.menu_help_about);
            assert_eq!(window.get_group_extensions(), locale::EN.group_extensions);
            assert_eq!(window.get_group_sort(), locale::EN.group_sort);
            assert_eq!(window.get_sort_natural_label(), locale::EN.sort_natural);
            assert_eq!(window.get_sort_alpha_label(), locale::EN.sort_alphabetical);
            assert_eq!(window.get_group_cover(), locale::EN.group_cover);
            assert_eq!(window.get_cover_prefer_label(), locale::EN.cover_prefer);
            assert_eq!(window.get_cover_only_label(), locale::EN.cover_only);
            assert_eq!(window.get_cover_ignore_label(), locale::EN.cover_ignore);
            assert_eq!(window.get_tab_files(), locale::EN.tab_files);
            assert_eq!(window.get_tab_thumbnail(), locale::EN.tab_thumbnail);
            assert_eq!(window.get_tab_display(), locale::EN.tab_display);
            assert_eq!(window.get_group_preview(), locale::EN.group_preview);
            assert_eq!(window.get_group_language(), locale::EN.group_language);
            assert_eq!(window.get_language_auto_label(), locale::EN.language_auto);
            assert_eq!(window.get_language_hint(), locale::EN.language_hint);
            assert_eq!(window.get_group_overlay(), locale::EN.group_overlay);
            assert_eq!(window.get_regen_hint(), locale::EN.regen_hint);
            assert_eq!(
                window.get_enable_preview_label(),
                locale::EN.cb_enable_preview
            );
            assert_eq!(
                window.get_overlay_border_label(),
                locale::EN.cb_overlay_border
            );
            assert_eq!(
                window.get_overlay_label_label(),
                locale::EN.cb_overlay_label
            );
            assert_eq!(
                window.get_overlay_exts_caption(),
                locale::EN.overlay_exts_caption
            );
            assert_eq!(window.get_btn_ok(), locale::EN.btn_ok);
            assert_eq!(window.get_btn_cancel(), locale::EN.btn_cancel);
            assert_eq!(window.get_btn_apply(), locale::EN.btn_apply);
            assert_eq!(window.get_btn_regenerate(), locale::EN.btn_regenerate);
        }

        // ---- apply_strings_populates_every_label_for_japanese --
        {
            let window = MainWindow::new().expect("create MainWindow");
            apply_strings(&window, &locale::JA);

            assert_eq!(window.get_window_title(), locale::JA.window_title);
            assert_eq!(window.get_menu_help_donate(), locale::JA.menu_help_donate);
            assert_eq!(window.get_menu_help_about(), locale::JA.menu_help_about);
            assert_eq!(window.get_group_extensions(), locale::JA.group_extensions);
            assert_eq!(window.get_btn_regenerate(), locale::JA.btn_regenerate);
            // Make sure the language actually switched.
            assert_ne!(window.get_window_title(), locale::EN.window_title);
        }

        // ---- badge scale survives push/collect -----------------
        {
            let window = MainWindow::new().expect("create MainWindow");
            let settings = Settings {
                badge_scale: 27,
                border_thickness: 7,
                ..Settings::default()
            };
            let model = UiModel {
                image_ext_enabled: state::image_ext_mask_to_vec(settings.enabled_image_exts_mask),
                settings,
                scope: arcthumb::registry::Scope::PerUser,
                ext_enabled: [true; EXT_COUNT],
                preview_enabled: false,
            };
            let lists = ExtensionLists::from_model(&model);
            window.set_extensions(lists.archive.as_model());
            push_model(&window, &model);
            let (collected, _, _) = collect_from_ui(&window, &lists);
            assert_eq!(collected.badge_scale, 27, "badge scale round-trips");
            assert_eq!(collected.border_thickness, 7);
        }

        // ---- every format gets a portrait and landscape preview ----
        {
            let settings = Settings {
                overlay_border: true,
                icon_badge: true,
                ..Settings::default()
            };
            let staged = vec![None; EXT_COUNT];
            let mut renderer = PreviewRenderer::new();
            let rows = build_format_styles(&settings, &staged, &mut renderer);
            assert_eq!(rows.len(), EXT_COUNT);
            for row in &rows {
                assert_eq!(
                    (row.portrait.size().width, row.portrait.size().height),
                    (84, 112),
                    "{} portrait",
                    row.name
                );
                assert_eq!(
                    (row.landscape.size().width, row.landscape.size().height),
                    (112, 84),
                    "{} landscape",
                    row.name
                );
            }
        }

        // ---- ok_callback_with_no_changes_produces_empty_plan ---
        // The OK button calls compute_apply_plan against the
        // current `state`. With an unchanged model the plan must
        // be empty so we never touch HKCU on a stray click.
        {
            let window = MainWindow::new().expect("create MainWindow");
            let model = baseline_model();
            let lists = ExtensionLists::from_model(&model);
            window.set_extensions(lists.archive.as_model());
            window.set_image_extensions(lists.image.as_model());
            push_model(&window, &model);
            let (settings, ext_enabled, preview_enabled) = collect_from_ui(&window, &lists);
            let plan = apply::compute_apply_plan(&model, settings, ext_enabled, preview_enabled);
            assert!(
                plan.is_empty(),
                "round-trip with the same model should produce an empty plan, got {plan:?}"
            );
        }
    }
}
