use base64::Engine;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSModalResponseOK, NSOpenPanel, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSBundle, NSDictionary, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Visual metadata for a presentation/silenced macOS application bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedAppInfo {
    pub bundle_id: String,
    pub name: String,
    /// Crisp Retina PNG data URL (`data:image/png;base64,...`) extracted from the `.app` icon.
    pub icon_data_url: Option<String>,
    pub installed: bool,
}

/// Resolves a list of Bundle IDs into human names and native PNG app icons.
pub fn resolve_apps_by_bundle_ids(bundle_ids: &[String]) -> Vec<ResolvedAppInfo> {
    bundle_ids
        .iter()
        .map(|bid| resolve_app_by_bundle_id(bid))
        .collect()
}

/// Resolves a single Bundle ID via LaunchServices (`NSWorkspace`) to extract its localized
/// name and native app icon, falling back gracefully when the app is not installed on this Mac.
pub fn resolve_app_by_bundle_id(bundle_id: &str) -> ResolvedAppInfo {
    let trimmed = bundle_id.trim();
    let ws = NSWorkspace::sharedWorkspace();
    let ns_bid = NSString::from_str(trimmed);
    if let Some(url) = ws.URLForApplicationWithBundleIdentifier(&ns_bid) {
        if let Some(ns_path) = url.path() {
            let path_str = ns_path.to_string();
            if let Some(mut resolved) = resolve_app_at_path(&path_str) {
                resolved.bundle_id = trimmed.to_string();
                return resolved;
            }
        }
    }

    ResolvedAppInfo {
        bundle_id: trimmed.to_string(),
        name: fallback_name_from_bundle_id(trimmed),
        icon_data_url: None,
        installed: false,
    }
}

/// Resolves one or more dropped filesystem paths (`.app` bundles) into deduplicated `ResolvedAppInfo`.
pub fn resolve_apps_from_paths(paths: &[String]) -> Vec<ResolvedAppInfo> {
    let mut results = Vec::new();
    for raw in paths {
        if let Some(app_path) = normalize_app_bundle_path(raw) {
            if let Some(info) = resolve_app_at_path(&app_path.to_string_lossy()) {
                if !results
                    .iter()
                    .any(|r: &ResolvedAppInfo| r.bundle_id.eq_ignore_ascii_case(&info.bundle_id))
                {
                    results.push(info);
                }
            }
        }
    }
    results
}

/// Resolves a `.app` bundle on disk to its `CFBundleIdentifier`, display name, and PNG icon.
pub fn resolve_app_at_path(path: &str) -> Option<ResolvedAppInfo> {
    let clean_path = normalize_app_bundle_path(path)?;
    let path_str = clean_path.to_string_lossy();
    let ns_path = NSString::from_str(&path_str);
    let bundle = NSBundle::bundleWithPath(&ns_path)?;
    let bundle_id = bundle.bundleIdentifier()?.to_string();

    let name = read_bundle_display_name(&bundle, &clean_path);
    let icon_data_url = extract_icon_png_data_url(&ns_path);

    Some(ResolvedAppInfo {
        bundle_id,
        name,
        icon_data_url,
        installed: true,
    })
}

/// Opens a native macOS `NSOpenPanel` pre-navigated to `/Applications` so users can visually
/// select one or more `.app` bundles without ever looking up Bundle IDs.
///
/// Must be called on the macOS main thread.
pub fn pick_apps_on_main_thread() -> Vec<ResolvedAppInfo> {
    let Some(mtm) = MainThreadMarker::new() else {
        tracing::warn!("pick_apps_on_main_thread invoked off main thread");
        return Vec::new();
    };

    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(true);
    panel.setTreatsFilePackagesAsDirectories(false);

    let apps_dir = NSURL::fileURLWithPath(&NSString::from_str("/Applications"));
    panel.setDirectoryURL(Some(&apps_dir));

    if panel.runModal() != NSModalResponseOK {
        return Vec::new();
    }

    let urls = panel.URLs();
    let mut paths = Vec::with_capacity(urls.count());
    for url in urls.iter() {
        if let Some(p) = url.path() {
            paths.push(p.to_string());
        }
    }
    resolve_apps_from_paths(&paths)
}

fn normalize_app_bundle_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let mut cur = Path::new(trimmed);
    loop {
        if cur
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("app"))
            .unwrap_or(false)
        {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

fn read_bundle_display_name(bundle: &NSBundle, app_path: &Path) -> String {
    if let Some(info) = bundle.infoDictionary() {
        for key in ["CFBundleDisplayName", "CFBundleName"] {
            let ns_key = NSString::from_str(key);
            if let Some(val) = info.objectForKey(&ns_key) {
                if let Ok(s) = Retained::downcast::<NSString>(val) {
                    let text = s.to_string();
                    if !text.trim().is_empty() {
                        return text.trim().to_string();
                    }
                }
            }
        }
    }
    app_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("App")
        .to_string()
}

fn extract_icon_png_data_url(ns_path: &NSString) -> Option<String> {
    let ws = NSWorkspace::sharedWorkspace();
    let icon = ws.iconForFile(ns_path);

    let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(96.0, 96.0));
    let cg_img = unsafe { icon.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg_img);
    let empty_props = NSDictionary::new();
    let png_data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &empty_props) }?;
    let bytes = unsafe { png_data.as_bytes_unchecked() };
    if bytes.is_empty() {
        return None;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

fn fallback_name_from_bundle_id(bundle_id: &str) -> String {
    match bundle_id.to_ascii_lowercase().as_str() {
        "com.apple.iwork.keynote" => "Keynote".to_string(),
        "com.microsoft.powerpoint" => "PowerPoint".to_string(),
        "com.kingsoft.wpsoffice.mac" => "WPS Office".to_string(),
        "com.tencent.weworkmac" => "企业微信".to_string(),
        _ => bundle_id
            .rsplit('.')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(bundle_id)
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_app_bundle_paths() {
        assert_eq!(
            normalize_app_bundle_path("/Applications/Keynote.app/"),
            Some(PathBuf::from("/Applications/Keynote.app"))
        );
        assert_eq!(
            normalize_app_bundle_path("/Applications/Keynote.app/Contents/Info.plist"),
            Some(PathBuf::from("/Applications/Keynote.app"))
        );
        assert_eq!(normalize_app_bundle_path("/Users/me/Desktop/readme.txt"), None);
    }

    #[test]
    fn fallback_names_are_human_friendly() {
        assert_eq!(fallback_name_from_bundle_id("com.apple.iWork.Keynote"), "Keynote");
        assert_eq!(fallback_name_from_bundle_id("com.microsoft.Powerpoint"), "PowerPoint");
        assert_eq!(fallback_name_from_bundle_id("io.github.Deckset"), "Deckset");
    }
}
