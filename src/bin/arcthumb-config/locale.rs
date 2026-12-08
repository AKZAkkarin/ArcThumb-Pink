//! UI strings for the config GUI: English, Japanese and Simplified
//! Chinese.
//!
//! Selection order:
//! 1. `HKCU\Software\ArcThumb\Language` registry override
//!    (`"en"` | `"ja"` | `"zh"`), set from the language dropdown on
//!    the Display tab.
//! 2. The Windows display language via `GetUserDefaultUILanguage` —
//!    Japanese → Japanese, Chinese → Simplified Chinese.
//! 3. English fallback.
//!
//! Strings are handed to the Slint UI at startup via `in` properties.
//! A future refactor may move them into `.slint` `@tr("...")` with
//! gettext once the gettext toolchain (`xgettext`/`msgfmt`) is wired
//! into the build.

use std::io;

use winreg::RegKey;
use winreg::enums::*;

const SETTINGS_KEY: &str = "Software\\ArcThumb";
const LANGUAGE_VALUE: &str = "Language";

pub struct Strings {
    pub window_title: &'static str,
    pub menu_file: &'static str,
    pub menu_file_exit: &'static str,
    pub menu_help: &'static str,
    pub menu_help_donate: &'static str,
    pub menu_help_about: &'static str,
    pub tab_files: &'static str,
    pub tab_thumbnail: &'static str,
    pub tab_display: &'static str,
    pub group_extensions: &'static str,
    pub group_image_exts: &'static str,
    pub group_sort: &'static str,
    pub sort_natural: &'static str,
    pub sort_alphabetical: &'static str,
    pub group_cover: &'static str,
    pub cover_prefer: &'static str,
    pub cover_only: &'static str,
    pub cover_ignore: &'static str,
    pub group_overlay: &'static str,
    // Shown under settings that only reach existing thumbnails after
    // the cache is rebuilt.
    pub regen_hint: &'static str,
    pub group_preview: &'static str,
    pub group_language: &'static str,
    pub language_auto: &'static str,
    pub language_hint: &'static str,
    pub cb_enable_preview: &'static str,
    pub cb_overlay_border: &'static str,
    pub cb_overlay_label: &'static str,
    // New in the colour picker release.
    pub cb_icon_badge: &'static str,
    pub label_badge_position: &'static str,
    pub pos_top_left: &'static str,
    pub pos_top_right: &'static str,
    pub pos_bottom_left: &'static str,
    pub pos_bottom_right: &'static str,
    pub pos_center: &'static str,
    pub group_format_style: &'static str,
    pub label_thickness: &'static str,
    pub label_badge_size: &'static str,
    pub preview_hint: &'static str,
    pub preview_portrait: &'static str,
    pub preview_landscape: &'static str,
    pub btn_pick_icon: &'static str,
    pub btn_reset_format: &'static str,
    pub btn_default_icon: &'static str,
    pub icon_custom: &'static str,
    pub error_icon_load: &'static str,
    pub color_auto: &'static str,
    pub btn_reset_color: &'static str,
    pub dialog_color_title: &'static str,
    pub channel_red: &'static str,
    pub channel_green: &'static str,
    pub channel_blue: &'static str,
    // Caption above the per-extension overlay checkboxes.
    pub overlay_exts_caption: &'static str,
    pub btn_ok: &'static str,
    pub btn_cancel: &'static str,
    pub btn_apply: &'static str,
    pub btn_regenerate: &'static str,
    pub btn_close: &'static str,
    pub about_title: &'static str,
    pub about_version_label: &'static str,
    pub about_body: &'static str,
    pub regen_confirm: &'static str,
    pub regen_done: &'static str,
    pub regen_partial: &'static str,
    pub error_title: &'static str,
    pub error_save: &'static str,
    pub error_register: &'static str,
    pub error_elevation_declined: &'static str,
    pub error_gui_init: &'static str,
    // Donation dialog
    pub donation_title: &'static str,
    pub donation_prompt: &'static str,
    pub donation_dont_show_checkbox: &'static str,
    pub donation_btn_support: &'static str,
    pub donation_btn_later: &'static str,
    // The support page opened from Help → Support and from the
    // post-update prompt. Locale-specific path so an English UI lands
    // on the English page and a Japanese UI on the Japanese one. This
    // is the only donation URL baked into the binary — the platform
    // links (GitHub Sponsors, Buy Me a Coffee) live on that page, so
    // they can change without an app rebuild.
    pub support_url: &'static str,
}

pub const EN: Strings = Strings {
    window_title: "ArcThumb Configuration",
    menu_file: "File",
    menu_file_exit: "Exit",
    menu_help: "Help",
    menu_help_donate: "Support the original ArcThumb",
    menu_help_about: "About ArcThumb",
    tab_files: "Files",
    tab_thumbnail: "Thumbnail",
    tab_display: "Display",
    group_extensions: "Enabled extensions",
    group_image_exts: "Image formats used for thumbnails (inside archives)",
    group_sort: "Sort order",
    sort_natural: "Natural (page2 < page10)",
    sort_alphabetical: "Alphabetical",
    group_cover: "Cover image (cover / folder / thumb / thumbnail / front)",
    cover_prefer: "Use cover if present, else first page",
    cover_only: "Cover only (no thumbnail otherwise)",
    cover_ignore: "Always use first page",
    group_overlay: "Identification overlay",
    regen_hint: "To apply a change here to thumbnails that already exist, use Regenerate thumbnails.",
    group_preview: "Preview pane",
    group_language: "Language",
    language_auto: "Automatic (follow Windows)",
    language_hint: "A language change shows up the next time you open this window.",
    cb_enable_preview: "Enable preview pane (Alt+P)",
    cb_overlay_border: "Mark archives with a coloured border",
    cb_overlay_label: "Mark archives with a format label (CBZ, EPUB, ...)",
    cb_icon_badge: "Show the program icon",
    label_badge_position: "Badge position",
    pos_top_left: "Top left",
    pos_top_right: "Top right",
    pos_bottom_left: "Bottom left",
    pos_bottom_right: "Bottom right",
    pos_center: "Center",
    group_format_style: "Format style (border and badge)",
    label_thickness: "Border width",
    label_badge_size: "Badge size",
    preview_hint: "Previews follow the switches above; border and badge changes show up immediately.",
    preview_portrait: "Portrait 3:4",
    preview_landscape: "Landscape 4:3",
    btn_pick_icon: "Icon...",
    btn_reset_format: "Reset",
    btn_default_icon: "Default icon",
    icon_custom: "Custom icon",
    error_icon_load: "Could not read the selected image as an icon.",
    color_auto: "Auto",
    btn_reset_color: "Restore default",
    dialog_color_title: "Choose border colour",
    channel_red: "Red",
    channel_green: "Green",
    channel_blue: "Blue",
    overlay_exts_caption: "Show the overlay on these file types:",
    btn_ok: "OK",
    btn_cancel: "Cancel",
    btn_apply: "Apply",
    btn_regenerate: "Regenerate thumbnails",
    btn_close: "Close",
    about_title: "About ArcThumb",
    about_version_label: "Version",
    about_body: "ArcThumb Pink — an unofficial, locally modified build of ArcThumb 0.12.0 for Windows Explorer.\n\nThe thumbnail provider, the configuration UI and the installer were changed here: per-format border colours, a program-icon badge, and a Simplified Chinese interface. This build is not published by the original author — please do not send its problems upstream.\n\nOriginal project and author: https://github.com/citrussoda-com/ArcThumb\n\nThis application uses Slint (https://slint.dev) under the Slint Royalty-Free License 2.0.",
    regen_confirm: "This will close all Explorer windows, delete the Windows thumbnail and icon caches, and restart Explorer.\n\nUse this if archive thumbnails are still missing after installing or enabling new file types, or to apply a change to the identification overlay.\n\nContinue?",
    regen_done: "Thumbnail cache cleared and Explorer restarted.\n\nNew thumbnails will be generated as you browse.",
    regen_partial: "Some cache files were locked and could not be deleted. Try closing other applications and run this again.",
    error_title: "ArcThumb",
    error_save: "Failed to save settings to the registry.",
    error_register: "Failed to update shell extension registration.",
    error_elevation_declined: "ArcThumb is installed for all users, so changing the enabled extensions or the preview pane needs administrator rights.\n\nThose two settings were not changed.",
    error_gui_init: "Failed to initialize the configuration UI. The graphics backend could not start. This can happen on systems without GPU acceleration (for example Windows Sandbox).",
    donation_title: "Thank you for updating!",
    donation_prompt: "ArcThumb has been updated to v{}.\nWould you like to support development?",
    donation_dont_show_checkbox: "Don't show this again",
    donation_btn_support: "Open support page",
    donation_btn_later: "Maybe next time",
    support_url: "https://citrussoda.com/en/arcthumb/sponsor",
};

pub const JA: Strings = Strings {
    window_title: "ArcThumb 設定",
    menu_file: "ファイル",
    menu_file_exit: "終了",
    menu_help: "ヘルプ",
    menu_help_donate: "オリジナルの ArcThumb を支援",
    menu_help_about: "ArcThumb について",
    tab_files: "対象ファイル",
    tab_thumbnail: "サムネイル",
    tab_display: "表示",
    group_extensions: "有効にする拡張子",
    group_image_exts: "サムネイルに使う画像形式 (アーカイブ内)",
    group_sort: "並び順",
    sort_natural: "自然順 (page2 < page10)",
    sort_alphabetical: "アルファベット順",
    group_cover: "カバー画像 (cover / folder / thumb / thumbnail / front)",
    cover_prefer: "カバーを優先（無ければ先頭ページ）",
    cover_only: "カバーがあるときだけ表示（無ければ通常アイコン）",
    cover_ignore: "常に先頭ページを使う",
    group_overlay: "識別オーバーレイ",
    regen_hint: "作成済みのサムネイルに反映するには「サムネイルを再生成」を実行してください。",
    group_preview: "プレビュー ウィンドウ",
    group_language: "言語",
    language_auto: "自動 (Windows に合わせる)",
    language_hint: "言語の変更は、この設定画面を次に開いたときに反映されます。",
    cb_enable_preview: "プレビュー ウィンドウを有効にする (Alt+P)",
    cb_overlay_border: "アーカイブを色付きの枠線で示す",
    cb_overlay_label: "アーカイブにフォーマットラベルを表示 (CBZ, EPUB, ...)",
    cb_icon_badge: "プログラムのアイコンを表示",
    label_badge_position: "バッジの位置",
    pos_top_left: "左上",
    pos_top_right: "右上",
    pos_bottom_left: "左下",
    pos_bottom_right: "右下",
    pos_center: "中央",
    group_format_style: "書式スタイル（枠線とバッジ）",
    label_thickness: "枠線の太さ",
    label_badge_size: "バッジの大きさ",
    preview_hint: "プレビューは上のスイッチに従います。",
    preview_portrait: "縦 3:4",
    preview_landscape: "横 4:3",
    btn_pick_icon: "アイコン…",
    btn_reset_format: "リセット",
    btn_default_icon: "既定のアイコン",
    icon_custom: "独自アイコン",
    error_icon_load: "選択した画像をアイコンとして読み込めませんでした。",
    color_auto: "自動",
    btn_reset_color: "既定に戻す",
    dialog_color_title: "枠線の色を選択",
    channel_red: "赤",
    channel_green: "緑",
    channel_blue: "青",
    overlay_exts_caption: "オーバーレイを付ける拡張子:",
    btn_ok: "OK",
    btn_cancel: "キャンセル",
    btn_apply: "適用",
    btn_regenerate: "サムネイルを再生成",
    btn_close: "閉じる",
    about_title: "ArcThumb について",
    about_version_label: "バージョン",
    about_body: "ArcThumb Pink — ArcThumb 0.12.0 をベースにした非公式の改造版です。\n\nサムネイル プロバイダー、設定画面、インストーラーをローカルで改変しています（書式ごとの枠線色、プログラム アイコンのバッジ、簡体字中国語 UI）。原作者による配布物ではありません。この版の問題を原作者へ報告しないでください。\n\nオリジナル: https://github.com/citrussoda-com/ArcThumb\n\nこのアプリケーションは Slint (https://slint.dev) を Slint Royalty-Free License 2.0 に基づいて使用しています。",
    regen_confirm: "エクスプローラーのウィンドウをすべて閉じ、Windows のサムネイル/アイコンキャッシュを削除してエクスプローラーを再起動します。\n\nインストール後や対応拡張子を有効にしたあとでサムネイルが表示されない場合や、識別オーバーレイの設定を変更したあとに使ってください。\n\n続行しますか？",
    regen_done: "サムネイルキャッシュを削除し、エクスプローラーを再起動しました。\n\nフォルダを開くと新しいサムネイルが作成されます。",
    regen_partial: "一部のキャッシュファイルがロックされていて削除できませんでした。他のアプリを閉じてから、もう一度実行してください。",
    error_title: "ArcThumb",
    error_save: "設定の保存に失敗しました。",
    error_register: "シェル拡張の登録状態の更新に失敗しました。",
    error_elevation_declined: "ArcThumb はすべてのユーザー向けにインストールされているため、有効な拡張子とプレビューウィンドウの変更には管理者権限が必要です。\n\nこの 2 つの設定は変更されませんでした。",
    error_gui_init: "設定 UI の初期化に失敗しました。グラフィックスバックエンドを開始できませんでした。GPU アクセラレーションが利用できない環境 (Windows Sandbox など) で発生することがあります。",
    donation_title: "アップデートありがとうございます！",
    donation_prompt: "ArcThumb v{} にアップデートされました。\n開発を支援しますか？",
    donation_dont_show_checkbox: "今後表示しない",
    donation_btn_support: "支援ページを開く",
    donation_btn_later: "また今度",
    support_url: "https://citrussoda.com/arcthumb/sponsor",
};

/// Simplified Chinese. This is the only CJK locale besides Japanese;
/// traditional Chinese users fall back here because the terms are the
/// same even where the glyphs differ.
pub const ZH: Strings = Strings {
    window_title: "ArcThumb 设置",
    menu_file: "文件",
    menu_file_exit: "退出",
    menu_help: "帮助",
    menu_help_donate: "支持 ArcThumb（原版）",
    menu_help_about: "关于 ArcThumb",
    tab_files: "文件",
    tab_thumbnail: "缩略图",
    tab_display: "显示",
    group_extensions: "启用的扩展名",
    group_image_exts: "缩略图使用的图片格式（压缩包内）",
    group_sort: "排序方式",
    sort_natural: "自然排序 (page2 < page10)",
    sort_alphabetical: "字母顺序",
    group_cover: "封面图 (cover / folder / thumb / thumbnail / front)",
    cover_prefer: "有封面就用封面，否则用第一页",
    cover_only: "仅使用封面（没有封面则不生成缩略图）",
    cover_ignore: "始终使用第一页",
    group_overlay: "识别标记",
    regen_hint: "要让改动作用于已生成的缩略图，请点击“重新生成缩略图”。",
    group_preview: "预览窗格",
    group_language: "语言",
    language_auto: "自动（跟随 Windows）",
    language_hint: "语言切换在下次打开本窗口时生效。",
    cb_enable_preview: "启用预览窗格 (Alt+P)",
    cb_overlay_border: "给压缩包加彩色描边",
    cb_overlay_label: "显示格式标签 (CBZ, EPUB, ...)",
    cb_icon_badge: "显示程序图标角标",
    label_badge_position: "角标位置",
    pos_top_left: "左上",
    pos_top_right: "右上",
    pos_bottom_left: "左下",
    pos_bottom_right: "右下",
    pos_center: "居中",
    group_format_style: "格式样式（描边与角标）",
    label_thickness: "描边粗细",
    label_badge_size: "角标大小",
    preview_hint: "预览跟随上方开关显示。",
    preview_portrait: "竖版 3:4",
    preview_landscape: "横版 4:3",
    btn_pick_icon: "图标…",
    btn_reset_format: "恢复默认",
    btn_default_icon: "默认图标",
    icon_custom: "自定义图标",
    error_icon_load: "所选图片无法作为图标读取。",
    color_auto: "自动",
    btn_reset_color: "恢复默认",
    dialog_color_title: "选择描边颜色",
    channel_red: "红",
    channel_green: "绿",
    channel_blue: "蓝",
    overlay_exts_caption: "在这些文件类型上显示标记：",
    btn_ok: "确定",
    btn_cancel: "取消",
    btn_apply: "应用",
    btn_regenerate: "重新生成缩略图",
    btn_close: "关闭",
    about_title: "关于 ArcThumb",
    about_version_label: "版本",
    about_body: "ArcThumb Pink —— 基于 ArcThumb 0.12.0 的二次修改版，非官方发布。\n\n本版在本地修改了缩略图提供程序、配置界面与安装器：按格式自定义描边颜色、程序图标角标、简体中文界面。原作者未参与本版的发布，请不要把本版的问题反馈给原作者。\n\n原版项目与作者：https://github.com/citrussoda-com/ArcThumb\n\n本程序使用 Slint (https://slint.dev)，遵循 Slint Royalty-Free License 2.0。",
    regen_confirm: "将关闭所有资源管理器窗口、删除 Windows 缩略图与图标缓存，并重启资源管理器。\n\n用于安装后或启用新格式后缩略图仍不显示的情况，也用于让标记改动生效。\n\n继续吗？",
    regen_done: "已清除缩略图缓存并重启资源管理器。\n\n浏览文件夹时会重新生成缩略图。",
    regen_partial: "部分缓存文件被占用，未能删除。请关闭其他程序后重试。",
    error_title: "ArcThumb",
    error_save: "设置保存到注册表失败。",
    error_register: "更新 Shell 扩展注册失败。",
    error_elevation_declined: "ArcThumb 安装在所有用户下，修改启用的扩展名或预览窗格需要管理员权限。\n\n这两项设置未修改。",
    error_gui_init: "配置界面初始化失败：图形后端无法启动。常见于没有 GPU 加速的环境（例如 Windows 沙盒）。",
    donation_title: "感谢更新！",
    donation_prompt: "ArcThumb 已更新到 v{}。\n愿意支持一下开发吗？",
    donation_dont_show_checkbox: "不再显示",
    donation_btn_support: "打开支持页面",
    donation_btn_later: "下次再说",
    support_url: "https://citrussoda.com/en/arcthumb/sponsor",
};

/// What the language dropdown is set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageChoice {
    /// No override; follow the Windows display language.
    Auto,
    English,
    Japanese,
    Chinese,
}

impl LanguageChoice {
    /// Position in the language dropdown. Must stay in sync with the
    /// dropdown model order in `ui/main.slint`.
    pub fn to_index(self) -> i32 {
        match self {
            LanguageChoice::Auto => 0,
            LanguageChoice::English => 1,
            LanguageChoice::Japanese => 2,
            LanguageChoice::Chinese => 3,
        }
    }

    /// Inverse of [`to_index`](Self::to_index). Any out-of-range index
    /// falls back to [`LanguageChoice::Auto`].
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => LanguageChoice::English,
            2 => LanguageChoice::Japanese,
            3 => LanguageChoice::Chinese,
            _ => LanguageChoice::Auto,
        }
    }

    /// Parse the registry value. Anything unrecognised reads as no
    /// override.
    fn from_registry_value(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "en" | "english" => LanguageChoice::English,
            "ja" | "japanese" | "jp" => LanguageChoice::Japanese,
            "zh" | "zh-cn" | "zh-hans" | "chinese" => LanguageChoice::Chinese,
            _ => LanguageChoice::Auto,
        }
    }
}

/// The override stored in the registry, [`LanguageChoice::Auto`] when
/// there is none.
pub fn language_override() -> LanguageChoice {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(SETTINGS_KEY)
        .and_then(|key| key.get_value::<String, _>(LANGUAGE_VALUE))
        .map(|value| LanguageChoice::from_registry_value(&value))
        .unwrap_or(LanguageChoice::Auto)
}

/// Store the override. `Auto` removes the value so the Windows display
/// language decides again.
pub fn set_language_override(choice: LanguageChoice) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(SETTINGS_KEY)?;
    let value = match choice {
        LanguageChoice::English => "en",
        LanguageChoice::Japanese => "ja",
        LanguageChoice::Chinese => "zh",
        LanguageChoice::Auto => {
            return match key.delete_value(LANGUAGE_VALUE) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
    };
    key.set_value(LANGUAGE_VALUE, &value)
}

/// Resolve the UI language to use right now.
pub fn current() -> &'static Strings {
    match language_override() {
        LanguageChoice::English => &EN,
        LanguageChoice::Japanese => &JA,
        LanguageChoice::Chinese => &ZH,
        LanguageChoice::Auto if os_display_language_is_japanese() => &JA,
        LanguageChoice::Auto if os_display_language_is_chinese() => &ZH,
        LanguageChoice::Auto => &EN,
    }
}

/// `true` when the Windows display language is Japanese. This is the
/// language Windows itself is shown in, not the regional format: a
/// user can run English Windows with Japanese date formats, and the
/// format locale would then pick the wrong UI.
fn os_display_language_is_japanese() -> bool {
    ui_primary_language() == 0x11
}

/// `true` for any Chinese display language. Traditional Chinese falls
/// back to the simplified strings rather than to English — the terms
/// are the same, only the glyphs differ.
fn os_display_language_is_chinese() -> bool {
    if ui_primary_language() != 0x04 {
        return false;
    }
    // Sublanguage 0x01 is traditional Chinese (zh-TW / zh-HK).
    let sublang = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } >> 10;
    sublang != 0x01
}

fn ui_primary_language() -> u16 {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;

    // The low 10 bits of a LANGID are the primary language.
    let langid = unsafe { GetUserDefaultUILanguage() };
    langid & 0x3ff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_choice_index_round_trips() {
        for choice in [
            LanguageChoice::Auto,
            LanguageChoice::English,
            LanguageChoice::Japanese,
        ] {
            assert_eq!(LanguageChoice::from_index(choice.to_index()), choice);
        }
        assert_eq!(LanguageChoice::from_index(-1), LanguageChoice::Auto);
        assert_eq!(LanguageChoice::from_index(99), LanguageChoice::Auto);
    }

    #[test]
    fn language_registry_value_parsing() {
        for v in ["en", "EN", "english"] {
            assert_eq!(
                LanguageChoice::from_registry_value(v),
                LanguageChoice::English
            );
        }
        for v in ["ja", "JA", "japanese", "jp"] {
            assert_eq!(
                LanguageChoice::from_registry_value(v),
                LanguageChoice::Japanese
            );
        }
        for v in ["", "fr", "auto"] {
            assert_eq!(LanguageChoice::from_registry_value(v), LanguageChoice::Auto);
        }
    }
}
