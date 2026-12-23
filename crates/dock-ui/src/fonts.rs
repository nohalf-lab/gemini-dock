//! Lean, locale-aware OS font loader for `gemini-dock`.
//!
//! Avoids eager loading of all CJK font packs (~48 MB) at startup by loading only
//! the active locale's primary CJK font (cutting idle RAM dramatically and preventing
//! Han-unification glyph bleed between Korean, Japanese, and Simplified Chinese).
//! Prioritizes `CascadiaMono.ttf` / `consola.ttf` in `FontFamily::Monospace` for
//! razor-sharp code blocks.

#![allow(dead_code)]

use egui::{FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;

/// Coarse locale bucket used to prioritize the right CJK glyph set without Han bleed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocaleBucket {
    Korean,
    Japanese,
    SimplifiedChinese,
    Latin,
}

impl LocaleBucket {
    fn from_code(lang_code: &str) -> Self {
        let lower = lang_code.trim().to_ascii_lowercase();
        if lower.starts_with("ko") {
            Self::Korean
        } else if lower.starts_with("ja") {
            Self::Japanese
        } else if lower.starts_with("zh") {
            Self::SimplifiedChinese
        } else {
            Self::Latin
        }
    }

    /// Face index inside `NotoSansCJK-Regular.ttc` (0=JP, 1=KR, 2=SC, 3=TC).
    fn noto_ttc_index(self) -> u32 {
        match self {
            Self::Japanese => 0,
            Self::Korean | Self::Latin => 1,
            Self::SimplifiedChinese => 2,
        }
    }
}

/// Resolves the system Windows Fonts directory dynamically via `%WINDIR%\Fonts`.
fn windows_fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

/// Resolves the per-user Windows Fonts directory (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`).
fn windows_user_fonts_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| {
        PathBuf::from(p)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts")
    })
}

/// Resolves the per-user Linux/BSD Fonts directory (`~/.local/share/fonts`).
fn linux_user_fonts_dir() -> Option<PathBuf> {
    dirs::data_local_dir()
        .map(|d| d.join("fonts"))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/fonts")))
}

fn linux_cjk_candidates(
    bucket: LocaleBucket,
    user_fonts: Option<&std::path::Path>,
) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = match bucket {
        LocaleBucket::Korean | LocaleBucket::Latin => vec![
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansKR-Regular.otf"),
            PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansKR-Regular.otf"),
            PathBuf::from("/usr/share/fonts/google-noto-cjk/NotoSansKR-Regular.otf"),
            PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc"),
            PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansKR-Regular.otf"),
            PathBuf::from("/usr/share/fonts/noto/NotoSansKR-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/nanum/NanumGothic.ttf"),
        ],
        LocaleBucket::Japanese => vec![
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansJP-Regular.otf"),
            PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansJP-Regular.otf"),
            PathBuf::from("/usr/share/fonts/google-noto-cjk/NotoSansJP-Regular.otf"),
            PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc"),
            PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansJP-Regular.otf"),
            PathBuf::from("/usr/share/fonts/noto/NotoSansJP-Regular.ttf"),
        ],
        LocaleBucket::SimplifiedChinese => vec![
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansSC-Regular.otf"),
            PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansSC-Regular.otf"),
            PathBuf::from("/usr/share/fonts/google-noto-cjk/NotoSansSC-Regular.otf"),
            PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc"),
            PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansSC-Regular.otf"),
            PathBuf::from("/usr/share/fonts/noto/NotoSansSC-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
            PathBuf::from("/usr/share/fonts/wqy-zenhei/wqy-zenhei.ttc"),
        ],
    };
    if let Some(uf) = user_fonts {
        let fname = match bucket {
            LocaleBucket::Korean | LocaleBucket::Latin => "NotoSansKR-Regular.otf",
            LocaleBucket::Japanese => "NotoSansJP-Regular.otf",
            LocaleBucket::SimplifiedChinese => "NotoSansSC-Regular.otf",
        };
        paths.insert(0, uf.join(fname));
    }
    paths
}

fn linux_cjk_ttc_candidates(user_fonts: Option<&std::path::Path>) -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc"),
        PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansCJK-VF.otf.ttc"),
    ];
    if let Some(uf) = user_fonts {
        paths.insert(0, uf.join("NotoSansCJK-Regular.ttc"));
    }
    paths
}

/// Optional `fc-match` lookup for Linux distros with non-standard font trees (Fedora/NixOS/etc.).
fn load_via_fc_match(fonts: &mut FontDefinitions, key: &str, pattern: &str) -> Option<String> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}", pattern])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let path_str = lines.next()?.trim();
    if path_str.is_empty() {
        return None;
    }
    let idx = lines
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let path = PathBuf::from(path_str);
    load_first_available(fonts, key, &[path], idx)
}

/// Returns true when `path` is Windows Yu Gothic, whose tall ascender box benefits from
/// a subtle downward baseline tweak to align cleanly with Segoe UI Latin glyphs.
fn is_yugothic_font(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().starts_with("yugoth"))
}

/// Attempts to read the first existing font file from `candidates` and inserts it into `fonts`.
fn load_first_available(
    fonts: &mut FontDefinitions,
    key: &str,
    candidates: &[PathBuf],
    ttc_index: u32,
) -> Option<String> {
    for path in candidates {
        if path.is_file() {
            if let Ok(bytes) = std::fs::read(path) {
                let mut data = FontData::from_owned(bytes);
                data.index = ttc_index;
                if is_yugothic_font(path) {
                    data.tweak.y_offset_factor = 0.14;
                }
                fonts.font_data.insert(key.to_string(), data);
                return Some(key.to_string());
            }
        }
    }
    None
}

/// Configures proportional and monospace font fallback chains tailored to `lang_code`
/// (`"en"`, `"ko"`, `"ja"`, `"zh-CN"`, `"es"`).
///
/// Safe to call both on startup and dynamically whenever the user switches language in Settings.
pub fn configure_fonts(ctx: &egui::Context, lang_code: &str) {
    let bucket = LocaleBucket::from_code(lang_code);
    let mut fonts = FontDefinitions::default();

    let mut prop_prefix: Vec<String> = Vec::new();
    let mut mono_prefix: Vec<String> = Vec::new();

    if cfg!(target_os = "windows") {
        let sys_fonts = windows_fonts_dir();
        let user_fonts = windows_user_fonts_dir();

        // 1. Primary Latin UI font (~0.96 MB)
        if let Some(name) = load_first_available(
            &mut fonts,
            "os_ui_latin",
            &[sys_fonts.join("segoeui.ttf")],
            0,
        ) {
            prop_prefix.push(name);
        }

        // 2. Crisp code monospace font (CascadiaMono first, fallback Consolas)
        let mut mono_paths = Vec::new();
        if let Some(ref uf) = user_fonts {
            mono_paths.push(uf.join("CascadiaMono.ttf"));
        }
        mono_paths.push(sys_fonts.join("CascadiaMono.ttf"));
        mono_paths.push(sys_fonts.join("consola.ttf"));
        if let Some(name) = load_first_available(&mut fonts, "os_mono", &mono_paths, 0) {
            mono_prefix.push(name);
        }

        // 3. Locale-primary CJK font first (prevents Han-unification glyph bleed), followed
        //    by minimal secondary CJK fallback(s) so mixed-script UI labels (e.g. "简体中文",
        //    "한국어", "日本語" in Settings) never render tofu (`□`) in any locale.
        let primary_cjk: Vec<PathBuf> = match bucket {
            LocaleBucket::Korean | LocaleBucket::Latin => vec![
                sys_fonts.join("malgun.ttf"),
                sys_fonts.join("msyh.ttc"),
                sys_fonts.join("YuGothR.ttc"),
            ],
            LocaleBucket::Japanese => vec![
                sys_fonts.join("meiryo.ttc"),
                sys_fonts.join("YuGothR.ttc"),
                sys_fonts.join("msyh.ttc"),
            ],
            LocaleBucket::SimplifiedChinese => vec![
                sys_fonts.join("msyh.ttc"),
                sys_fonts.join("simhei.ttf"),
                sys_fonts.join("YuGothR.ttc"),
            ],
        };
        if let Some(name) = load_first_available(&mut fonts, "os_cjk_primary", &primary_cjk, 0) {
            prop_prefix.push(name);
        }

        let fallback_cjk: Vec<PathBuf> = match bucket {
            LocaleBucket::Korean | LocaleBucket::Latin => {
                vec![sys_fonts.join("msyh.ttc"), sys_fonts.join("simhei.ttf")]
            }
            LocaleBucket::Japanese | LocaleBucket::SimplifiedChinese => {
                vec![sys_fonts.join("malgun.ttf")]
            }
        };
        if let Some(name) = load_first_available(&mut fonts, "os_cjk_fallback", &fallback_cjk, 0) {
            prop_prefix.push(name);
        }

        // Japanese primary (YuGothR/Meiryo) + Korean fallback still lacks Simplified Chinese
        // glyphs like `简` (U+7B80) shown in the Settings language switcher.
        if bucket == LocaleBucket::Japanese {
            let sc = [sys_fonts.join("msyh.ttc"), sys_fonts.join("simhei.ttf")];
            if let Some(name) = load_first_available(&mut fonts, "os_cjk_sc", &sc, 0) {
                prop_prefix.push(name);
            }
        }
    } else if cfg!(target_os = "macos") {
        if let Some(name) = load_first_available(
            &mut fonts,
            "os_mono",
            &[
                PathBuf::from("/System/Library/Fonts/SFMono-Regular.otf"),
                PathBuf::from("/System/Library/Fonts/Menlo.ttc"),
            ],
            0,
        ) {
            mono_prefix.push(name);
        }

        // Primary locale CJK font on macOS (avoid loading Simplified Chinese GB font for Japanese).
        let mac_primary_cjk: Vec<PathBuf> = match bucket {
            LocaleBucket::Korean | LocaleBucket::Latin => vec![
                PathBuf::from("/System/Library/Fonts/AppleSDGothicNeo.ttc"),
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            ],
            LocaleBucket::Japanese => vec![
                PathBuf::from("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"),
                PathBuf::from("/System/Library/Fonts/Hiragino Sans W3.ttc"),
                PathBuf::from("/System/Library/Fonts/Supplemental/Hiragino Sans W3.ttc"),
                PathBuf::from("/System/Library/Fonts/AppleSDGothicNeo.ttc"),
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            ],
            LocaleBucket::SimplifiedChinese => vec![
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
                PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
            ],
        };
        if let Some(name) = load_first_available(&mut fonts, "os_cjk_primary", &mac_primary_cjk, 0)
        {
            prop_prefix.push(name);
        }

        // Secondary CJK fallback(s) so mixed-script language labels (한국어/日本語/简体中文) never render tofu.
        let mac_fallback_cjk: Vec<PathBuf> = match bucket {
            LocaleBucket::Korean | LocaleBucket::Latin => vec![
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
                PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
            ],
            LocaleBucket::Japanese => vec![
                PathBuf::from("/System/Library/Fonts/AppleSDGothicNeo.ttc"),
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            ],
            LocaleBucket::SimplifiedChinese => {
                vec![PathBuf::from("/System/Library/Fonts/AppleSDGothicNeo.ttc")]
            }
        };
        if let Some(name) =
            load_first_available(&mut fonts, "os_cjk_fallback", &mac_fallback_cjk, 0)
        {
            prop_prefix.push(name);
        }
        if bucket == LocaleBucket::Japanese {
            let mac_sc = [
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
                PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
            ];
            if let Some(name) = load_first_available(&mut fonts, "os_cjk_sc", &mac_sc, 0) {
                prop_prefix.push(name);
            }
        }
    } else {
        // Linux / BSD: cover Debian/Ubuntu, Fedora, Arch, NixOS, ~/.local/share/fonts, and fc-match fallback.
        let user_fonts = linux_user_fonts_dir();
        let mut mono_paths = vec![
            PathBuf::from("/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/jetbrains-mono-fonts/JetBrainsMono-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"),
            PathBuf::from("/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf"),
            PathBuf::from("/usr/share/fonts/TTF/DejaVuSansMono.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/liberation-mono/LiberationMono-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/liberation-mono-fonts/LiberationMono-Regular.ttf"),
        ];
        if let Some(ref uf) = user_fonts {
            mono_paths.insert(0, uf.join("JetBrainsMono-Regular.ttf"));
        }
        if let Some(name) = load_first_available(&mut fonts, "os_mono", &mono_paths, 0)
            .or_else(|| load_via_fc_match(&mut fonts, "os_mono", "monospace"))
        {
            mono_prefix.push(name);
        }

        let mut latin_paths = vec![
            PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/noto/NotoSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/google-noto/NotoSans-Regular.ttf"),
        ];
        if let Some(ref uf) = user_fonts {
            latin_paths.insert(0, uf.join("NotoSans-Regular.ttf"));
        }
        if let Some(name) = load_first_available(&mut fonts, "os_ui_latin", &latin_paths, 0)
            .or_else(|| load_via_fc_match(&mut fonts, "os_ui_latin", "sans-serif"))
        {
            prop_prefix.push(name);
        }

        let primary_cjk = linux_cjk_candidates(bucket, user_fonts.as_deref());
        let primary_fc_pattern = match bucket {
            LocaleBucket::Korean | LocaleBucket::Latin => "sans-serif:lang=ko",
            LocaleBucket::Japanese => "sans-serif:lang=ja",
            LocaleBucket::SimplifiedChinese => "sans-serif:lang=zh-cn",
        };
        let mut loaded_ttc_primary = false;
        if let Some(name) = load_first_available(&mut fonts, "os_cjk_primary", &primary_cjk, 0) {
            prop_prefix.push(name);
        } else if let Some(name) = load_first_available(
            &mut fonts,
            "os_cjk_ttc",
            &linux_cjk_ttc_candidates(user_fonts.as_deref()),
            bucket.noto_ttc_index(),
        ) {
            prop_prefix.push(name);
            loaded_ttc_primary = true;
        } else if let Some(name) =
            load_via_fc_match(&mut fonts, "os_cjk_primary", primary_fc_pattern)
        {
            prop_prefix.push(name);
        }

        // Secondary CJK fallback(s) so mixed-script language labels (한국어/日本語/简体中文) never render tofu.
        if !loaded_ttc_primary {
            let secondary_buckets: &[LocaleBucket] = match bucket {
                LocaleBucket::Korean | LocaleBucket::Latin => &[LocaleBucket::SimplifiedChinese],
                LocaleBucket::Japanese => &[LocaleBucket::Korean, LocaleBucket::SimplifiedChinese],
                LocaleBucket::SimplifiedChinese => &[LocaleBucket::Korean],
            };
            for (i, &fb_bucket) in secondary_buckets.iter().enumerate() {
                let key = if i == 0 {
                    "os_cjk_fallback"
                } else {
                    "os_cjk_fallback_2"
                };
                let cands = linux_cjk_candidates(fb_bucket, user_fonts.as_deref());
                let fc_pat = match fb_bucket {
                    LocaleBucket::Korean | LocaleBucket::Latin => "sans-serif:lang=ko",
                    LocaleBucket::Japanese => "sans-serif:lang=ja",
                    LocaleBucket::SimplifiedChinese => "sans-serif:lang=zh-cn",
                };
                if let Some(name) = load_first_available(&mut fonts, key, &cands, 0)
                    .or_else(|| load_via_fc_match(&mut fonts, key, fc_pat))
                {
                    prop_prefix.push(name);
                }
            }
        }
    }

    // Wire Proportional family: OS Latin UI -> Locale CJK -> egui defaults (emoji/symbols)
    if !prop_prefix.is_empty() {
        let prop = fonts.families.entry(FontFamily::Proportional).or_default();
        for (idx, name) in prop_prefix.iter().enumerate() {
            prop.insert(idx.min(prop.len()), name.clone());
        }
    }

    // Wire Monospace family: OS Mono (CascadiaMono/Consolas) -> egui mono -> Locale CJK fallback
    {
        let mono = fonts.families.entry(FontFamily::Monospace).or_default();
        for (idx, name) in mono_prefix.iter().enumerate() {
            mono.insert(idx.min(mono.len()), name.clone());
        }
        for name in &prop_prefix {
            if !mono.contains(name) {
                mono.push(name.clone());
            }
        }
    }

    ctx.set_fonts(fonts);
}

/// Initializes fonts using the OS system locale (falling back to `"en"`).
pub fn setup_fonts(ctx: &egui::Context) {
    let locale = sys_locale::get_locale().unwrap_or_else(|| "en".to_string());
    configure_fonts(ctx, &locale);
}

/// Compatibility alias for incremental migration.
pub fn install_cjk_fallback_fonts(ctx: &egui::Context) {
    setup_fonts(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_bucket_classification() {
        assert_eq!(LocaleBucket::from_code("ko"), LocaleBucket::Korean);
        assert_eq!(LocaleBucket::from_code("ko-KR"), LocaleBucket::Korean);
        assert_eq!(LocaleBucket::from_code("ja"), LocaleBucket::Japanese);
        assert_eq!(LocaleBucket::from_code("ja-JP"), LocaleBucket::Japanese);
        assert_eq!(
            LocaleBucket::from_code("zh-CN"),
            LocaleBucket::SimplifiedChinese
        );
        assert_eq!(
            LocaleBucket::from_code("zh_Hans"),
            LocaleBucket::SimplifiedChinese
        );
        assert_eq!(LocaleBucket::from_code("en"), LocaleBucket::Latin);
        assert_eq!(LocaleBucket::from_code("es"), LocaleBucket::Latin);
    }

    #[test]
    fn windows_fonts_dir_ends_with_fonts() {
        let dir = windows_fonts_dir();
        assert_eq!(
            dir.file_name().and_then(|s| s.to_str()),
            Some("Fonts"),
            "resolved path {dir:?} should end with Fonts"
        );
    }
}
