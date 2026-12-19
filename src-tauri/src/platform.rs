//! Cross-platform helpers for paths, process launch, permissions, and links.
//!
//! Keep `cfg(windows)` / `cfg(unix)` branches here so business modules stay
//! free of scattered platform checks.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/* ===== Home / app data ===== */

/// User home directory (`dirs::home_dir`).
pub fn home_dir() -> Result<PathBuf, String> {
    dirs::home_dir().ok_or_else(|| "无法解析用户主目录".to_string())
}

/// Current app data root: `~/.octopus` (works on all platforms, including Windows).
pub fn legacy_app_data_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".octopus"))
}

/// Old pre-brand-rename app data root: `~/.agentbuddy`. Only used by the
/// startup migration to detect and rename an existing install.
pub fn old_agentbuddy_home_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".agentbuddy"))
}

/// Preferred Windows app data root: `%LOCALAPPDATA%\Octopus`.
#[cfg(windows)]
fn windows_preferred_app_data_dir() -> Result<PathBuf, String> {
    if let Some(base) = dirs::data_local_dir() {
        return Ok(base.join("Octopus"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return Ok(PathBuf::from(local).join("Octopus"));
        }
    }
    if let Some(base) = dirs::data_dir() {
        return Ok(base.join("Octopus"));
    }
    legacy_app_data_dir()
}

/// Old Windows preferred app data root: `%LOCALAPPDATA%\AgentBuddy`.
/// Only used by the startup migration.
#[cfg(windows)]
fn old_windows_preferred_app_data_dir() -> Result<PathBuf, String> {
    if let Some(base) = dirs::data_local_dir() {
        return Ok(base.join("AgentBuddy"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return Ok(PathBuf::from(local).join("AgentBuddy"));
        }
    }
    if let Some(base) = dirs::data_dir() {
        return Ok(base.join("AgentBuddy"));
    }
    old_agentbuddy_home_dir()
}

/// Octopus application data directory.
///
/// - Non-Windows: always `~/.octopus`
/// - Windows: prefer existing `~/.octopus` (legacy continuity); otherwise
///   `%LOCALAPPDATA%\Octopus`. If the preferred dir does not exist yet but
///   legacy already has data, keep using legacy without migrating.
pub fn app_data_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let legacy = legacy_app_data_dir()?;
        let preferred = windows_preferred_app_data_dir()?;
        if preferred.exists() {
            return Ok(preferred);
        }
        if legacy.exists() {
            return Ok(legacy);
        }
        // Fresh install: use Windows-native location.
        Ok(preferred)
    }
    #[cfg(not(windows))]
    {
        legacy_app_data_dir()
    }
}

/// OS user config root (not Octopus's own data dir):
/// macOS `~/Library/Application Support`, Windows `%APPDATA%`,
/// Linux `$XDG_CONFIG_HOME` with `~/.config` fallback.
///
/// Used by IDE-family agents whose MCP config lives outside `~` (e.g. TRAE CN).
pub fn os_config_dir() -> Result<PathBuf, String> {
    if let Some(dir) = dirs::config_dir() {
        return Ok(dir);
    }
    #[cfg(target_os = "macos")]
    {
        return Ok(home_dir()?.join("Library/Application Support"));
    }
    #[cfg(windows)]
    {
        if let Some(v) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(v));
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        return Ok(home_dir()?.join(".config"));
    }
    #[allow(unreachable_code)]
    Err("无法解析系统配置目录".to_string())
}

/// Startup migration: if the old `.agentbuddy` directory exists, move it to
/// `.octopus`. Called before any config / DB access so every subsequent
/// `app_data_dir()` call returns the new path.
///
/// Handles three cases:
/// 1. Old dir doesn't exist → nothing to do (fresh install or already migrated).
/// 2. Old dir exists, new dir doesn't → atomic rename.
/// 3. Both exist → previous launch created a fresh `.octopus` before migration
///    ran; recursively merge old contents into new, then remove old.
pub fn migrate_legacy_data_dir() -> Result<(), String> {
    let new_dir = app_data_dir()?;

    // On non-Windows the old dir is simply ~/.agentbuddy.
    #[cfg(not(windows))]
    {
        let old = old_agentbuddy_home_dir()?;

        // Case 1: no old directory — nothing to migrate.
        if !old.exists() {
            return Ok(());
        }

        // Case 2: new directory doesn't exist — simple rename.
        if !new_dir.exists() {
            fs::rename(&old, &new_dir).map_err(|e| {
                format!(
                    "无法将 {} 重命名为 {}: {}。请手动改名后重试。",
                    old.display(),
                    new_dir.display(),
                    e
                )
            })?;
            eprintln!(
                "[octopus] 配置目录已从 {} 迁移到 {}",
                old.display(),
                new_dir.display()
            );
            return Ok(());
        }

        // Case 3: both directories exist — previous launch created a fresh
        // `.octopus` before migration ran. Merge old contents into new.
        eprintln!(
            "[octopus] 检测到旧配置目录 {} 仍存在，正在合并到 {}",
            old.display(),
            new_dir.display()
        );
        copy_dir_into(&old, &new_dir)?;
        fs::remove_dir_all(&old).map_err(|e| {
            format!(
                "合并后无法删除旧目录 {}: {}。可手动删除。",
                old.display(),
                e
            )
        })?;
        eprintln!("[octopus] 旧配置目录合并完成，已删除 {}", old.display());
        return Ok(());
    }

    // On Windows, check both possible old locations.
    #[cfg(windows)]
    {
        let old_preferred = old_windows_preferred_app_data_dir()?;
        let old_home = old_agentbuddy_home_dir()?;

        if old_preferred.exists() {
            fs::rename(&old_preferred, &new_dir).map_err(|e| {
                format!(
                    "无法将 {} 重命名为 {}: {}。请手动改名后重试。",
                    old_preferred.display(),
                    new_dir.display(),
                    e
                )
            })?;
            eprintln!(
                "[octopus] 配置目录已从 {} 迁移到 {}",
                old_preferred.display(),
                new_dir.display()
            );
        } else if old_home.exists() {
            fs::rename(&old_home, &new_dir).map_err(|e| {
                format!(
                    "无法将 {} 重命名为 {}: {}。请手动改名后重试。",
                    old_home.display(),
                    new_dir.display(),
                    e
                )
            })?;
            eprintln!(
                "[octopus] 配置目录已从 {} 迁移到 {}",
                old_home.display(),
                new_dir.display()
            );
        }
        Ok(())
    }
}

/// Recursively copy all entries from `src_dir` into `dst_dir`.
/// Files in `dst_dir` are overwritten if they exist in `src_dir`.
/// Symlinks are skipped (webdav.db, skills symlinks etc. should not be followed).
fn copy_dir_into(src_dir: &Path, dst_dir: &Path) -> Result<(), String> {
    if !dst_dir.exists() {
        fs::create_dir_all(dst_dir)
            .map_err(|e| format!("无法创建目录 {}: {}", dst_dir.display(), e))?;
    }
    for entry in
        fs::read_dir(src_dir).map_err(|e| format!("无法读取目录 {}: {}", src_dir.display(), e))?
    {
        let entry = entry.map_err(|e| format!("读取目录条目失败: {}", e))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("无法获取文件类型 {}: {}", path.display(), e))?;
        let dst = dst_dir.join(entry.file_name());

        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            copy_dir_into(&path, &dst)?;
        } else {
            fs::copy(&path, &dst)
                .map_err(|e| format!("无法复制 {} 到 {}: {}", path.display(), dst.display(), e))?;
        }
    }
    Ok(())
}

/// Expand `~`, `~/…`, and on Windows `~\…` / bare `%VAR%` prefixes into a path.
/// Does **not** resolve environment variables embedded mid-string beyond the
/// common home / profile prefixes used in UI display.
pub fn expand_home(input: &str) -> Result<PathBuf, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("路径为空".to_string());
    }

    if s == "~" {
        return home_dir();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        return Ok(home_dir()?.join(rest));
    }
    if let Some(rest) = s.strip_prefix("~\\") {
        return Ok(home_dir()?.join(rest));
    }

    #[cfg(windows)]
    {
        // Expand a few well-known env-style prefixes used in docs/UI.
        for (var, prefix) in [
            ("USERPROFILE", "%USERPROFILE%"),
            ("APPDATA", "%APPDATA%"),
            ("LOCALAPPDATA", "%LOCALAPPDATA%"),
            ("PROGRAMFILES", "%PROGRAMFILES%"),
            ("PROGRAMFILES(X86)", "%PROGRAMFILES(X86)%"),
        ] {
            if s.eq_ignore_ascii_case(prefix) {
                if let Ok(v) = std::env::var(var) {
                    return Ok(PathBuf::from(v));
                }
            }
            let with_slash_fwd = format!("{prefix}/");
            let with_slash_bwd = format!("{prefix}\\");
            if let Some(rest) = s
                .strip_prefix(&with_slash_fwd)
                .or_else(|| s.strip_prefix(&with_slash_bwd))
            {
                if let Ok(v) = std::env::var(var) {
                    return Ok(PathBuf::from(v).join(rest));
                }
            }
            // Case-insensitive prefix match for Windows.
            let lower = s.to_ascii_lowercase();
            let pref_l = prefix.to_ascii_lowercase();
            if lower.starts_with(&pref_l) {
                let rest = &s[prefix.len()..];
                let rest = rest.trim_start_matches(['/', '\\']);
                if let Ok(v) = std::env::var(var) {
                    return Ok(if rest.is_empty() {
                        PathBuf::from(v)
                    } else {
                        PathBuf::from(v).join(rest)
                    });
                }
            }
        }
    }

    Ok(PathBuf::from(s))
}

/// Expand `~` for convenience when failure should fall back to the original string.
pub fn expand_tilde_lossy(path: &str) -> String {
    expand_home(path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string())
}

/// Display path with the home directory replaced by a platform-native placeholder.
///
/// - macOS / Linux: `/Users/<name>/...`、`/home/<name>/...` → `~/...`
/// - Windows: `<home>\AppData\Local\...` → `%LOCALAPPDATA%\...`，
///   `<home>\AppData\Roaming\...` → `%APPDATA%\...`，其余用户目录 → `%USERPROFILE%\...`
///
/// Display-only: never feed the returned string back into file operations.
pub fn display_path(abs: &str) -> String {
    match home_dir() {
        Ok(home) => {
            let home_s = home.to_string_lossy();
            display_path_with_home(abs, &home_s)
        }
        Err(_) => abs.to_string(),
    }
}

fn display_path_with_home(abs: &str, home: &str) -> String {
    if cfg!(windows) {
        windows_display_path(abs, home)
    } else {
        posix_display_path(abs, home)
    }
}

/// POSIX display form: collapse the home prefix to `~`, keep forward slashes.
fn posix_display_path(abs: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if abs == home {
        return "~".to_string();
    }
    // Accept both separators when stripping the home prefix.
    for prefix in [format!("{home}/"), format!("{home}\\")] {
        if let Some(rest) = abs.strip_prefix(prefix.as_str()) {
            return format!("~/{}", rest.replace('\\', "/"));
        }
    }
    abs.to_string()
}

/// Windows display form: environment-variable placeholders and backslashes.
///
/// Matching is case-insensitive (Windows semantics) while the tail keeps the
/// original casing. Kept unconditional so it can be unit-tested on any OS.
fn windows_display_path(abs: &str, home: &str) -> String {
    let abs_norm = abs.replace('/', "\\");
    let home_norm = home.replace('/', "\\");
    let home_trim = home_norm.trim_end_matches('\\');
    let abs_lower = abs_norm.to_ascii_lowercase();
    let home_lower = home_trim.to_ascii_lowercase();

    for (suffix, token) in [
        ("AppData\\Local", "%LOCALAPPDATA%"),
        ("AppData\\Roaming", "%APPDATA%"),
    ] {
        let prefix = format!("{home_lower}\\{}", suffix.to_ascii_lowercase());
        if abs_lower == prefix {
            return token.to_string();
        }
        let prefix_with_sep = format!("{prefix}\\");
        if abs_lower.starts_with(&prefix_with_sep) {
            return format!("{token}\\{}", &abs_norm[prefix_with_sep.len()..]);
        }
    }

    if abs_lower == home_lower {
        return "%USERPROFILE%".to_string();
    }
    let home_sep = format!("{home_lower}\\");
    if abs_lower.starts_with(&home_sep) {
        return format!("%USERPROFILE%\\{}", &abs_norm[home_sep.len()..]);
    }
    abs_norm
}

/* ===== PATH / executables ===== */

/// Candidate executable names for PATH search on the current OS.
pub fn candidate_executable_names(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    if name.is_empty() {
        return out;
    }
    #[cfg(windows)]
    {
        // PATHEXT order (default if unset).
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into());
        let mut exts: Vec<String> = pathext
            .split(';')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if exts.is_empty() {
            exts = vec![".EXE".into(), ".CMD".into(), ".BAT".into(), ".COM".into()];
        }
        // If the name already has an extension matching PATHEXT, keep as-is first.
        let has_ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                let dotted = format!(".{}", e);
                exts.iter().any(|x| x.eq_ignore_ascii_case(&dotted))
            })
            .unwrap_or(false);
        if has_ext {
            out.push(name.to_string());
        } else {
            for ext in &exts {
                out.push(format!("{name}{ext}"));
            }
            // Bare name last (may still resolve via associations).
            out.push(name.to_string());
        }
    }
    #[cfg(not(windows))]
    {
        out.push(name.to_string());
    }
    out
}

fn find_in_dirs<I, F>(dirs: I, binary_name: &str, is_shim: F) -> Option<PathBuf>
where
    I: IntoIterator<Item = PathBuf>,
    F: Fn(&str) -> bool + Copy,
{
    for dir in dirs {
        let dir_s = dir.to_string_lossy();
        if is_shim(dir_s.as_ref()) {
            continue;
        }
        for name in candidate_executable_names(binary_name) {
            let full = dir.join(&name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// Search `PATH` for `binary_name`, applying PATHEXT on Windows and skipping shim dirs.
///
/// On Windows, if the process PATH does not contain `binary_name`, falls back to the
/// user and machine registry PATH so agents installed after launch stay detectable
/// without restarting the app. Non-Windows keeps the process PATH only.
pub fn find_in_path<F>(binary_name: &str, is_shim: F) -> Option<PathBuf>
where
    F: Fn(&str) -> bool + Copy,
{
    find_in_path_with(
        std::env::var_os("PATH"),
        windows_registry_path_dirs,
        binary_name,
        is_shim,
    )
}

fn find_in_path_with<F, R>(
    process_path: Option<std::ffi::OsString>,
    registry_dirs: R,
    binary_name: &str,
    is_shim: F,
) -> Option<PathBuf>
where
    F: Fn(&str) -> bool + Copy,
    R: FnOnce() -> Vec<PathBuf>,
{
    let process_dirs: Vec<PathBuf> = process_path
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    if let Some(found) = find_in_dirs(process_dirs.iter().cloned(), binary_name, is_shim) {
        return Some(found);
    }
    let extra_dirs = registry_dirs();
    if extra_dirs.is_empty() {
        return None;
    }
    let process_keys: Vec<String> = process_dirs.iter().map(|d| path_dedup_key(d)).collect();
    let unseen: Vec<PathBuf> = dedup_path_dirs(extra_dirs)
        .into_iter()
        .filter(|d| !process_keys.contains(&path_dedup_key(d)))
        .collect();
    find_in_dirs(unseen, binary_name, is_shim)
}

/* ===== Windows registry PATH ===== */

/// Directory dedup key. Windows compares paths case-insensitively and treats both
/// separators as equal; other platforms keep the raw string so behaviour is unchanged.
fn path_dedup_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if cfg!(windows) {
        raw.replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    } else {
        raw.to_string()
    }
}

/// Drop empty and duplicate directories, keeping first-occurrence order.
pub fn dedup_path_dirs(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for dir in dirs {
        let key = path_dedup_key(&dir);
        if key.is_empty() || seen.iter().any(|k| k == &key) {
            continue;
        }
        seen.push(key);
        out.push(dir);
    }
    out
}

/// Process PATH directories first, registry directories after; deduplicated.
#[cfg_attr(not(test), allow(dead_code))]
fn merge_path_dirs(process: Vec<PathBuf>, registry: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut all = process;
    all.extend(registry);
    dedup_path_dirs(all)
}

/// Expand `%VAR%` references. A variable the lookup cannot resolve or that expands
/// to empty makes the whole entry unusable, so the caller drops it instead of
/// probing a literal `%VAR%` or relative/root path.
#[cfg_attr(not(windows), allow(dead_code))]
fn expand_percent_vars(raw: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        out.push_str(&rest[..start]);
        let val = lookup(&after[..end])?;
        if val.is_empty() {
            return None;
        }
        out.push_str(&val);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Parse a raw registry PATH value: `;` separated entries, optionally quoted and
/// possibly containing `%VAR%` references.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_registry_path_value(
    raw: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    raw.split(';')
        .map(|entry| entry.trim().trim_matches('"'))
        .filter(|entry| !entry.is_empty())
        .filter_map(|entry| expand_percent_vars(entry, lookup))
        .map(PathBuf::from)
        .collect()
}

#[cfg(windows)]
fn open_reg_env_key(hive: winreg::HKEY, subkey: &str) -> Option<winreg::RegKey> {
    winreg::RegKey::predef(hive).open_subkey(subkey).ok()
}

#[cfg(windows)]
fn reg_nonempty_string(key: &winreg::RegKey, name: &str) -> Option<String> {
    let value: String = key.get_value(name).ok()?;
    if value.trim().is_empty() {
        return None;
    }
    Some(value)
}

/// Directories from the user and machine registry PATH. Any read failure yields an
/// empty list so scanning silently falls back to the process PATH.
#[cfg(windows)]
pub fn windows_registry_path_dirs() -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let hkcu_env = open_reg_env_key(HKEY_CURRENT_USER, "Environment");
    let hklm_env = open_reg_env_key(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    );

    let process_lookup = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let lookup = |name: &str| {
        if let Some(v) = process_lookup(name) {
            return Some(v);
        }
        for key in [&hkcu_env, &hklm_env].into_iter().flatten() {
            if let Some(raw) = reg_nonempty_string(key, name) {
                // 1-level expand against process env to avoid cycles between registry vars.
                return expand_percent_vars(&raw, &process_lookup).filter(|v| !v.is_empty());
            }
        }
        None
    };

    let mut dirs = Vec::new();
    for key in [&hkcu_env, &hklm_env].into_iter().flatten() {
        if let Some(raw) = reg_nonempty_string(key, "Path") {
            dirs.extend(parse_registry_path_value(&raw, &lookup));
        }
    }
    dirs
}

#[cfg(not(windows))]
pub fn windows_registry_path_dirs() -> Vec<PathBuf> {
    Vec::new()
}

fn push_unique_path(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_dir() && !paths.iter().any(|existing| existing == &path) {
        paths.push(path);
    }
}

fn append_version_bin_dirs(paths: &mut Vec<PathBuf>, root: &Path, suffix: &[&str]) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let mut bin = entry.path();
        for part in suffix {
            bin.push(part);
        }
        push_unique_path(paths, bin);
    }
}

fn managed_cli_bin_dirs_for_home(home: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // Common user-level package-manager and version-manager shims.
    for relative in [
        ".local/bin",
        ".bun/bin",
        ".volta/bin",
        ".asdf/shims",
        ".nodenv/shims",
        ".nodebrew/current/bin",
        ".npm-global/bin",
        ".yarn/bin",
        ".config/yarn/global/node_modules/.bin",
        ".local/share/pnpm",
        ".local/share/mise/shims",
        ".mise/shims",
        "Library/pnpm",
    ] {
        push_unique_path(&mut dirs, home.join(relative));
    }

    // nvm keeps each active Node version's global binaries in its own bin dir.
    append_version_bin_dirs(&mut dirs, &home.join(".nvm/versions/node"), &["bin"]);

    // fnm uses a different layout on Unix/macOS installations.
    append_version_bin_dirs(
        &mut dirs,
        &home.join(".local/share/fnm/node-versions"),
        &["installation", "bin"],
    );
    append_version_bin_dirs(
        &mut dirs,
        &home.join("Library/Application Support/fnm/node-versions"),
        &["installation", "bin"],
    );

    #[cfg(windows)]
    {
        windows_managed_bin_dirs_for_home(home, &|var| windows_env_path(var, ""), &mut dirs);
    }

    dirs
}

/// `managed_cli_bin_dirs_for_home` 的 Windows 分支；env 由调用方注入，便于跨平台单测。
#[cfg(any(windows, test))]
fn windows_managed_bin_dirs_for_home(
    home: &Path,
    env: &dyn Fn(&str) -> Option<PathBuf>,
    dirs: &mut Vec<PathBuf>,
) {
    for relative in [
        "AppData/Roaming/npm",
        "AppData/Local/pnpm",
        "AppData/Local/Volta/bin",
        // Agent 官方安装器的默认落盘目录（这些安装器不一定写 PATH）
        ".pi/agent/bin",
        "AppData/Local/omp",
        ".opencode/bin",
        "scoop/shims",
        ".cargo/bin",
        "AppData/Local/Yarn/bin",
    ] {
        push_unique_path(dirs, home.join(relative));
    }

    for var in ["NVM_HOME", "NVM_SYMLINK", "PNPM_HOME"] {
        if let Some(dir) = env(var) {
            push_unique_path(dirs, dir);
        }
    }

    // fnm 的 Windows 布局是 `<fnm-dir>\node-versions\<version>\installation`，没有 bin 子层。
    append_version_bin_dirs(
        dirs,
        &home.join("AppData/Roaming/fnm/node-versions"),
        &["installation"],
    );
    if let Some(fnm_dir) = env("FNM_DIR") {
        append_version_bin_dirs(dirs, &fnm_dir.join("node-versions"), &["installation"]);
    }
}

/// Find a CLI in known user-level package/version-manager directories.
///
/// Desktop apps often do not inherit shell startup files, so relying only on
/// `PATH` misses CLIs installed by nvm/fnm and similar tools. The directory
/// list is deliberately explicit and shallow to avoid treating arbitrary home
/// directory files as installed agents.
pub fn find_in_managed_bin_dirs<F>(binary_name: &str, is_shim: F) -> Option<PathBuf>
where
    F: Fn(&str) -> bool + Copy,
{
    let home = home_dir().ok()?;
    find_in_dirs(managed_cli_bin_dirs_for_home(&home), binary_name, is_shim)
}

/* ===== Open / reveal ===== */

/// Open a file or directory with the system default handler.
/// Path is always passed as a separate argv element (never shell-concatenated).
pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("路径不存在: {}", path.display()));
    }

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg("--")
            .arg(path.as_os_str())
            .status()
            .map_err(|e| format!("打开失败: {e}"))?;
        if !status.success() {
            return Err(format!("打开失败（退出码: {:?}）", status.code()));
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        // `cmd /c start "" <path>` can mishandle paths; use explorer / ShellExecute via `start`.
        // Prefer `explorer.exe` for directories; for files use `cmd /C start "" path`.
        if path.is_dir() {
            let status = Command::new("explorer.exe")
                .arg(path.as_os_str())
                .status()
                .map_err(|e| format!("打开失败: {e}"))?;
            // explorer often returns non-zero even on success; only fail on spawn error.
            let _ = status;
            return Ok(());
        }
        // For files: use `cmd /C start "" <path>` with CREATE_NO_WINDOW-friendly args.
        let status = Command::new("cmd")
            .args(["/C", "start", "", "/B"])
            .arg(path.as_os_str())
            .status()
            .map_err(|e| format!("打开失败: {e}"))?;
        if !status.success() {
            // Fallback: explorer with the file path.
            let _ = Command::new("explorer.exe").arg(path.as_os_str()).status();
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let status = Command::new("xdg-open")
            .arg(path.as_os_str())
            .status()
            .map_err(|e| format!("打开失败: {e}"))?;
        if !status.success() {
            return Err(format!("打开失败（退出码: {:?}）", status.code()));
        }
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = path;
        Err("当前平台不支持打开路径".into())
    }
}

/// Reveal a path in the file manager (select file when possible).
pub fn reveal_path(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if path.exists() {
            let status = Command::new("open")
                .arg("-R")
                .arg(path.as_os_str())
                .status()
                .map_err(|e| format!("在 Finder 中显示失败: {e}"))?;
            if !status.success() {
                return Err(format!(
                    "在 Finder 中显示失败（退出码: {:?}）",
                    status.code()
                ));
            }
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            return open_path(parent);
        }
        return Err(format!("路径不存在: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        if path.exists() {
            if path.is_file() {
                // explorer /select,<path> — comma must be glued to the path.
                let arg = format!("/select,{}", path.display());
                let _ = Command::new("explorer.exe")
                    .arg(arg)
                    .status()
                    .map_err(|e| format!("在资源管理器中显示失败: {e}"))?;
                return Ok(());
            }
            return open_path(path);
        }
        if let Some(parent) = path.parent().filter(|p| p.exists()) {
            return open_path(parent);
        }
        return Err(format!("路径不存在: {}", path.display()));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if path.is_dir() && path.exists() {
            return open_path(path);
        }
        if let Some(parent) = path.parent().filter(|p| p.exists()) {
            return open_path(parent);
        }
        if path.exists() {
            return open_path(path);
        }
        return Err(format!("路径不存在: {}", path.display()));
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = path;
        Err("当前平台不支持显示路径".into())
    }
}

/// Open an http(s) URL in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(format!("不支持的链接协议: {trimmed}"));
    }

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg("--")
            .arg(trimmed)
            .status()
            .map_err(|e| format!("打开链接失败: {e}"))?;
        if !status.success() {
            return Err(format!("打开链接失败（退出码 {:?}）", status.code()));
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let status = Command::new("cmd")
            .args(["/C", "start", "", "/B"])
            .arg(trimmed)
            .status()
            .map_err(|e| format!("打开链接失败: {e}"))?;
        if !status.success() {
            return Err(format!("打开链接失败（退出码 {:?}）", status.code()));
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let status = Command::new("xdg-open")
            .arg(trimmed)
            .status()
            .map_err(|e| format!("打开链接失败: {e}"))?;
        if !status.success() {
            return Err(format!("打开链接失败（退出码 {:?}）", status.code()));
        }
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        Err("当前平台不支持打开链接".into())
    }
}

/* ===== Permissions ===== */

/// Restrict a file to owner-only access (`0o600` on Unix). No-op on Windows.
pub fn set_owner_only_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Restrict a directory to owner-only access (`0o700` on Unix). No-op on Windows.
#[allow(dead_code)] // used by backup / future ACL paths; kept for API symmetry
pub fn set_owner_only_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Set unix mode bits when available; no-op on Windows.
pub fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
    }
}

/// Read current unix mode bits; `None` on Windows or if metadata fails.
pub fn current_mode(path: &Path) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).ok().map(|m| m.permissions().mode())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// After an atomic rewrite: restore previous mode if known, else owner-only file.
pub fn restore_or_private_file(path: &Path, previous_mode: Option<u32>) {
    if let Some(mode) = previous_mode {
        set_mode(path, mode);
    } else {
        set_owner_only_file(path);
    }
}

/* ===== Symlink / copy ===== */

/// Create a directory symlink (or file symlink when `source` is a file).
/// On Windows this requires privilege / Developer Mode for `symlink_dir`.
///
/// **Caveat:** on Windows the dir/file choice uses `source.is_dir()`, which for a
/// *relative* `source` is resolved against the process CWD — not `dest`'s parent.
/// Prefer [`symlink_dir`] when the link target is known to be a directory
/// (especially with relative sources like `../.agents/commands`).
pub fn symlink_any(source: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(source, dest).map_err(|e| format!("创建软链接失败: {e}"))
    }
    #[cfg(windows)]
    {
        if source.is_dir() {
            symlink_dir(source, dest)
        } else {
            std::os::windows::fs::symlink_file(source, dest)
                .map_err(|e| format!("创建文件软链接失败: {e}"))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (source, dest);
        Err("当前平台不支持软链接".into())
    }
}

/// Create a **directory** symlink. `source` is stored as-is (absolute or relative);
/// this never probes `source.is_dir()` against the process CWD.
///
/// On Windows this falls back to a directory **junction** when the symbol-link call
/// fails (no Developer Mode / no elevation). See [`junction_dir`] for why that is safe
/// here and what it does not support.
pub fn symlink_dir(source: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(source, dest).map_err(|e| format!("创建软链接失败: {e}"))
    }
    #[cfg(windows)]
    {
        match std::os::windows::fs::symlink_dir(source, dest) {
            Ok(()) => Ok(()),
            Err(link_err) => junction_dir(source, dest).map_err(|junction_err| {
                format!("创建目录软链接失败: {link_err}；junction 回退也失败: {junction_err}")
            }),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (source, dest);
        Err("当前平台不支持软链接".into())
    }
}

/// Create a directory **junction** (`IO_REPARSE_TAG_MOUNT_POINT`).
///
/// Windows 上普通用户没有开发者模式时 `symlink_dir` 会失败，junction 不需要任何权限，
/// 因此作为回退路径。限制：目标必须是本地已存在的目录（不支持网络路径 / 文件），
/// 正好覆盖 `~/.agents/skills/<id>` → `~/.octopus/skills/<id>` 这类同盘目录场景。
///
/// 已实测（Windows 10.0.26300，2026-12）：junction 在 Rust 里 `is_symlink()` 为 `true`、
/// `read_link()` 能读出目标、`file_type().is_dir()` 为 `false`；`remove_file` 删不掉它
/// （`DeleteFileW` 返回 ACCESS_DENIED），必须走 `remove_dir`（`RemoveDirectoryW`）。
/// 因此上层「是不是指向技能库的链接」判定无需为 junction 单开分支。
#[cfg(windows)]
pub fn junction_dir(source: &Path, dest: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    // IO_REPARSE_TAG_MOUNT_POINT（winnt.h）。自己写常量是为了少开一个 feature。
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    // junction 不解析相对路径，目标必须先规范化成绝对路径。
    let target =
        std::fs::canonicalize(source).map_err(|e| format!("解析 junction 目标失败: {e}"))?;
    if !target.is_dir() {
        return Err("junction 目标必须是已存在的目录".into());
    }

    // 闭包而不是内部 fn：内部 fn 不继承外层 `use OsStrExt` 的 trait 导入。
    let wide = |p: &Path| -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    // 先建一个空目录，再把该目录本身改成 reparse point。
    if let Err(e) = std::fs::create_dir(dest) {
        return Err(format!("创建 junction 占位目录失败: {e}"));
    }

    // SubstituteName 用 NT 形式 `\??\C:\path`，PrintName 用普通路径。
    let subst: Vec<u16> = {
        let mut v: Vec<u16> = "\\??\\".encode_utf16().collect();
        v.extend(target.as_os_str().encode_wide());
        v
    };
    let print: Vec<u16> = target.as_os_str().encode_wide().collect();

    let subst_bytes = subst.len() * 2;
    let print_bytes = print.len() * 2;
    let path_buffer = subst_bytes + 2 + print_bytes + 2;
    let reparse_data_len = 8 + path_buffer; // MOUNT_POINT_REPARSE_BUFFER 头 + PathBuffer
    let total = 8 + reparse_data_len; // REPARSE_DATA_BUFFER 头 + 数据
    if reparse_data_len > u16::MAX as usize {
        let _ = std::fs::remove_dir(dest);
        return Err("junction 路径过长".into());
    }

    let mut buf = vec![0u8; total];
    buf[0..4].copy_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf[4..6].copy_from_slice(&(reparse_data_len as u16).to_le_bytes());
    // buf[6..8]: Reserved
    buf[8..10].copy_from_slice(&0u16.to_le_bytes()); // SubstituteNameOffset
    buf[10..12].copy_from_slice(&(subst_bytes as u16).to_le_bytes()); // SubstituteNameLength
    buf[12..14].copy_from_slice(&((subst_bytes + 2) as u16).to_le_bytes()); // PrintNameOffset
    buf[14..16].copy_from_slice(&(print_bytes as u16).to_le_bytes()); // PrintNameLength

    let mut off = 16usize;
    for w in &subst {
        buf[off..off + 2].copy_from_slice(&w.to_le_bytes());
        off += 2;
    }
    off += 2; // SubstituteName 的 NUL 终止符
    for w in &print {
        buf[off..off + 2].copy_from_slice(&w.to_le_bytes());
        off += 2;
    }

    let dest_w = wide(dest);
    let handle = unsafe {
        CreateFileW(
            dest_w.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        let e = std::io::Error::last_os_error();
        let _ = std::fs::remove_dir(dest);
        return Err(format!("打开 junction 占位目录失败: {e}"));
    }

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_REPARSE_POINT,
            buf.as_ptr().cast(),
            total as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    unsafe { CloseHandle(handle) };

    if ok == 0 {
        let e = std::io::Error::last_os_error();
        let _ = std::fs::remove_dir(dest);
        return Err(format!("设置 junction 重解析点失败: {e}"));
    }
    Ok(())
}

/// 只删除目录链接本身，绝不碰它指向的任何内容。
///
/// 返回 `Ok(true)` 表示确实删掉了一个链接；目标不存在或本来就是真实目录 / 文件时返回
/// `Ok(false)`，不做任何事——真实目录必须原样保留。
///
/// 绝不能改用递归删除目录的 API：它会顺着链接把被指向目录（可能是主环境）的内容一起删掉。
/// 删除前用 `symlink_metadata` 确认目标确实是链接，Unix 上符号链接用 `remove_file` 删；
/// Windows 上 junction 只能被 `RemoveDirectoryW` 删掉（见 [`junction_dir`] 的实测说明），
/// 目录符号链接同理，所以先试 `remove_dir` 再退回 `remove_file`。
pub fn remove_dir_link(path: &Path) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("读取链接信息失败 {}: {e}", path.display())),
    };
    if !meta.file_type().is_symlink() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        fs::remove_file(path).map_err(|e| format!("删除目录链接失败 {}: {e}", path.display()))?;
    }
    #[cfg(windows)]
    {
        fs::remove_dir(path)
            .or_else(|_| fs::remove_file(path))
            .map_err(|e| format!("删除目录链接失败 {}: {e}", path.display()))?;
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        return Err("当前平台不支持删除目录链接".into());
    }
    if fs::symlink_metadata(path).is_ok() {
        return Err(format!("目录链接删除后仍然存在: {}", path.display()));
    }
    Ok(true)
}

/// 启动外部可执行文件用的「程序 + 前置参数」。
///
/// Windows 上**不要**自己包 `cmd.exe /C`：std 的 `Command::new` 指向 `.bat` / `.cmd` 时，
/// `CreateProcessW` 会自动转成 `cmd.exe /c`，并且 std 会按 cmd.exe 规则转义参数
/// （CVE-2024-24576 之后；转义不了的参数会在 spawn 时报错）。一旦把程序换成 `cmd.exe`，
/// 这套保护就不生效，参数会被 cmd 二次解析拆坏（claude 路径带空格 + 本地 marketplace 路径
/// 带空格，或路径本身含 `&`）。所以一律原样返回可执行文件本身。
pub fn process_launch_target(exe: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    (exe.to_path_buf(), Vec::new())
}

/// Recursive directory copy (files + dirs only; skips symlink entries).
pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Err(format!("源不是目录: {}", src.display()));
    }
    fs::create_dir_all(dst).map_err(|e| format!("创建目标目录失败: {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| format!("读取源目录失败: {e}"))? {
        let entry = entry.map_err(|e| format!("读取目录项失败: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("读取文件类型失败: {e}"))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败: {e}"))?;
            }
            fs::copy(&from, &to).map_err(|e| format!("复制文件失败: {e}"))?;
        }
    }
    Ok(())
}

/* ===== Folder picker (native dialogs) ===== */

/// 去掉 macOS `POSIX path of` 在目录/包别名结尾追加的 `/`（如 `/Applications/`）。
/// 根目录 `/` 单独保留，避免被裁成空串。
fn strip_trailing_slash(path: &str) -> String {
    if path.len() > 1 {
        path.trim_end_matches('/').to_string()
    } else {
        path.to_string()
    }
}

/// Open a native folder picker. Returns `Ok(None)` when the user cancels.
pub fn pick_folder(prompt: &str) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "macos")]
    {
        // Escape double quotes in AppleScript string literal.
        let safe = prompt.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "try\nPOSIX path of (choose folder with prompt \"{safe}\")\non error number -128\nreturn \"\"\nend try"
        );
        let output = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .map_err(|e| format!("无法打开文件夹选择器: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "文件夹选择失败".into()
            } else {
                err
            });
        }
        let path = strip_trailing_slash(&String::from_utf8_lossy(&output.stdout).trim());
        if path.is_empty() {
            return Ok(None);
        }
        return Ok(Some(PathBuf::from(path)));
    }

    #[cfg(target_os = "windows")]
    {
        // PowerShell FolderBrowserDialog — works without extra crates.
        let safe = prompt.replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = '{safe}'; \
             $d.ShowNewFolderButton = $true; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ \
               [Console]::Out.Write($d.SelectedPath) \
             }}"
        );
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps,
            ])
            .output()
            .map_err(|e| format!("无法打开文件夹选择器: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "文件夹选择失败".into()
            } else {
                err
            });
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            return Ok(None);
        }
        return Ok(Some(PathBuf::from(path)));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Prefer zenity, then kdialog.
        let try_zenity = Command::new("zenity")
            .args(["--file-selection", "--directory", "--title", prompt])
            .output();
        if let Ok(output) = try_zenity {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if path.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(PathBuf::from(path)));
            }
            // Cancel often exits non-zero with empty stdout.
            if output.stdout.is_empty() {
                return Ok(None);
            }
        }
        let try_kdialog = Command::new("kdialog")
            .args(["--getexistingdirectory", ".", "--title", prompt])
            .output();
        if let Ok(output) = try_kdialog {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if path.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(PathBuf::from(path)));
            }
            if output.stdout.is_empty() {
                return Ok(None);
            }
        }
        return Err("未找到文件夹选择器（需要 zenity 或 kdialog）".into());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = prompt;
        Err("当前平台不支持文件夹选择器".into())
    }
}

/* ===== File picker (native dialogs) ===== */

/// Open a native file picker (single file). Returns `Ok(None)` when the user cancels.
///
/// macOS 的 `choose file` 默认 `showing package contents = false`，即 `.app` 等包
/// 作为普通文件展示并可被选中，因此二进制与 App 均可选择。
pub fn pick_file(prompt: &str) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "macos")]
    {
        // Escape double quotes in AppleScript string literal.
        let safe = prompt.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "try\nPOSIX path of (choose file with prompt \"{safe}\")\non error number -128\nreturn \"\"\nend try"
        );
        let output = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .map_err(|e| format!("无法打开文件选择器: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "文件选择失败".into()
            } else {
                err
            });
        }
        let path = strip_trailing_slash(&String::from_utf8_lossy(&output.stdout).trim());
        if path.is_empty() {
            return Ok(None);
        }
        return Ok(Some(PathBuf::from(path)));
    }

    #[cfg(target_os = "windows")]
    {
        // PowerShell OpenFileDialog — works without extra crates.
        let safe = prompt.replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title = '{safe}'; \
             $d.Filter = 'All files (*.*)|*.*'; \
             $d.CheckFileExists = $true; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ \
               [Console]::Out.Write($d.FileName) \
             }}"
        );
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps,
            ])
            .output()
            .map_err(|e| format!("无法打开文件选择器: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "文件选择失败".into()
            } else {
                err
            });
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            return Ok(None);
        }
        return Ok(Some(PathBuf::from(path)));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Prefer zenity, then kdialog.
        let try_zenity = Command::new("zenity")
            .args(["--file-selection", "--title", prompt])
            .output();
        if let Ok(output) = try_zenity {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if path.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(PathBuf::from(path)));
            }
            // Cancel often exits non-zero with empty stdout.
            if output.stdout.is_empty() {
                return Ok(None);
            }
        }
        let try_kdialog = Command::new("kdialog")
            .args(["--getopenfilename", ".", "--title", prompt])
            .output();
        if let Ok(output) = try_kdialog {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if path.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(PathBuf::from(path)));
            }
            if output.stdout.is_empty() {
                return Ok(None);
            }
        }
        return Err("未找到文件选择器（需要 zenity 或 kdialog）".into());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = prompt;
        Err("当前平台不支持文件选择器".into())
    }
}

/* ===== Env helpers for Windows path candidates ===== */

/// Resolve a Windows env-based path fragment, e.g. `LOCALAPPDATA` + `Programs/Claude`.
/// Returns `None` when the env var is missing.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_env_path(var: &str, relative: &str) -> Option<PathBuf> {
    let base = std::env::var_os(var)?;
    if base.is_empty() {
        return None;
    }
    let mut p = PathBuf::from(base);
    if !relative.is_empty() {
        for part in relative.split(['/', '\\']) {
            if !part.is_empty() {
                p.push(part);
            }
        }
    }
    Some(p)
}

/* ===== Tests ===== */

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证 junction 回退的实际行为（Windows only）：
    /// - `is_symlink() == true`、`read_link()` 可读、`file_type().is_dir() == false`
    /// - `remove_file` 失败（DeleteFileW 对 junction 返回 ACCESS_DENIED）
    /// - `remove_dir` 成功且不连带删除目标内容
    ///
    /// 依据的实测环境：Windows 10.0.26300，2026-12。
    #[cfg(windows)]
    #[test]
    fn junction_dir_roundtrip_is_visible_as_symlink() {
        let base =
            std::env::temp_dir().join(format!("octopus-junction-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let target = base.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("SKILL.md"), "# demo\n").unwrap();
        let link = base.join("link");

        junction_dir(&target, &link).expect("创建 junction 失败");

        let meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(meta.file_type().is_symlink(), "junction 应被识别为 symlink");
        assert!(
            !meta.file_type().is_dir(),
            "junction 的 is_dir() 应为 false，才会走 remove_file 分支"
        );

        let resolved = std::fs::read_link(&link).expect("read_link 应能读出 junction 目标");
        assert_eq!(
            std::fs::canonicalize(&resolved).unwrap(),
            std::fs::canonicalize(&target).unwrap(),
            "read_link 的目标必须等于源目录"
        );
        // 通过链接能读到目标内容
        assert!(link.join("SKILL.md").exists());

        assert!(
            std::fs::remove_file(&link).is_err(),
            "remove_file 对 junction 应失败（这正是回退存在的原因）"
        );
        std::fs::remove_dir(&link).expect("remove_dir 应能删除 junction");
        assert!(!link.exists(), "junction 应已被移除");
        assert!(
            target.join("SKILL.md").exists(),
            "删除链接时不得连带删除目标内容"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn expand_home_tilde() {
        let home = home_dir().expect("home");
        assert_eq!(expand_home("~").unwrap(), home);
        assert_eq!(expand_home("~/foo/bar").unwrap(), home.join("foo/bar"));
    }

    #[test]
    fn expand_home_plain() {
        assert_eq!(expand_home("/tmp/x").unwrap(), PathBuf::from("/tmp/x"));
    }

    #[test]
    fn display_path_strips_home() {
        let home = home_dir().expect("home");
        let abs = home.join("a/b").to_string_lossy().to_string();
        let d = display_path(&abs);
        #[cfg(windows)]
        {
            assert_eq!(d, "%USERPROFILE%\\a\\b");
        }
        #[cfg(not(windows))]
        {
            assert!(d.starts_with("~/"), "got {d}");
            assert!(d.contains("a/b") || d.contains("a\\b"));
        }
    }

    #[test]
    fn posix_display_path_collapses_home() {
        let home = "/Users/alice";
        assert_eq!(
            posix_display_path("/Users/alice/projects/Octopus", home),
            "~/projects/Octopus"
        );
        assert_eq!(posix_display_path("/Users/alice", home), "~");
        assert_eq!(posix_display_path("/Users/alice/", home), "~/");
        assert_eq!(
            posix_display_path("/home/alice/.config", "/home/alice"),
            "~/.config"
        );
        assert_eq!(
            posix_display_path("/opt/homebrew/bin", home),
            "/opt/homebrew/bin"
        );
        assert_eq!(
            posix_display_path("/Volumes/External/octopus", home),
            "/Volumes/External/octopus"
        );
    }

    #[test]
    fn windows_display_path_uses_env_tokens() {
        let home = r"C:\Users\alice";
        assert_eq!(
            windows_display_path(r"C:\Users\alice\AppData\Local\Octopus\skills", home),
            r"%LOCALAPPDATA%\Octopus\skills"
        );
        assert_eq!(
            windows_display_path("C:/Users/alice/AppData/Local/Octopus", home),
            r"%LOCALAPPDATA%\Octopus"
        );
        assert_eq!(
            windows_display_path(r"C:\Users\alice\AppData\Roaming\Claude", home),
            r"%APPDATA%\Claude"
        );
        assert_eq!(
            windows_display_path(r"C:\Users\alice\.claude\config.json", home),
            r"%USERPROFILE%\.claude\config.json"
        );
        assert_eq!(
            windows_display_path(r"c:\users\ALICE\appdata\local\Octopus", home),
            r"%LOCALAPPDATA%\Octopus"
        );
        assert_eq!(
            windows_display_path(r"C:\Users\alice", home),
            "%USERPROFILE%"
        );
        assert_eq!(
            windows_display_path(r"C:\Users\alice\AppData\Local\", home),
            r"%LOCALAPPDATA%\"
        );
        assert_eq!(
            windows_display_path(r"D:\data\project", home),
            r"D:\data\project"
        );
        assert_eq!(
            windows_display_path(r"\\server\share\dir", home),
            r"\\server\share\dir"
        );
    }

    #[test]
    fn candidate_names_include_original() {
        let names = candidate_executable_names("codex");
        assert!(!names.is_empty());
        assert!(names
            .iter()
            .any(|n| n == "codex" || n.starts_with("codex.")));
    }

    #[test]
    fn managed_dirs_include_nvm_and_fnm_version_bins() {
        let base =
            std::env::temp_dir().join(format!("octopus-managed-bin-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let nvm_bin = base.join(".nvm/versions/node/v22.1.0/bin");
        let fnm_bin = base.join(".local/share/fnm/node-versions/v22.1.0/installation/bin");
        fs::create_dir_all(&nvm_bin).unwrap();
        fs::create_dir_all(&fnm_bin).unwrap();

        let dirs = managed_cli_bin_dirs_for_home(&base);
        assert!(dirs.contains(&nvm_bin));
        assert!(dirs.contains(&fnm_bin));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn windows_managed_dirs_cover_agent_installers_and_version_managers() {
        let base = std::env::temp_dir().join(format!(
            "octopus-windows-managed-bin-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let expected = [
            "AppData/Roaming/npm",
            "AppData/Local/pnpm",
            "AppData/Local/Volta/bin",
            ".pi/agent/bin",
            "AppData/Local/omp",
            ".opencode/bin",
            "scoop/shims",
            ".cargo/bin",
            "AppData/Local/Yarn/bin",
            "nvm-current",
            "pnpm-home",
            "AppData/Roaming/fnm/node-versions/v22.1.0/installation",
            "custom-fnm/node-versions/v24.0.0/installation",
        ];
        for relative in expected {
            fs::create_dir_all(base.join(relative)).unwrap();
        }

        let mut dirs = Vec::new();
        windows_managed_bin_dirs_for_home(
            &base,
            &|name: &str| match name {
                "NVM_SYMLINK" => Some(base.join("nvm-current")),
                "PNPM_HOME" => Some(base.join("pnpm-home")),
                "FNM_DIR" => Some(base.join("custom-fnm")),
                _ => None,
            },
            &mut dirs,
        );

        for relative in expected {
            assert!(
                dirs.contains(&base.join(relative)),
                "缺少 {relative}: {dirs:?}"
            );
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn find_in_dirs_finds_cli_without_path_environment() {
        let base = std::env::temp_dir().join(format!(
            "octopus-managed-bin-find-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let bin = base.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let pi = bin.join("pi");
        fs::write(&pi, "#!/usr/bin/env node\n").unwrap();

        let found = find_in_dirs(vec![bin], "pi", |_| false);
        assert_eq!(found, Some(pi));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_registry_path_expands_percent_vars() {
        let env = |name: &str| match name {
            "USERPROFILE" => Some(r"C:\Users\alice".to_string()),
            _ => None,
        };
        let dirs = parse_registry_path_value(
            r#"%USERPROFILE%\.pi\agent\bin;C:\Tools;%NOPE%\bin;;"C:\Program Files\Git\cmd""#,
            &env,
        );
        assert_eq!(
            dirs,
            vec![
                PathBuf::from(r"C:\Users\alice\.pi\agent\bin"),
                PathBuf::from(r"C:\Tools"),
                PathBuf::from(r"C:\Program Files\Git\cmd"),
            ]
        );
    }

    #[test]
    fn parse_registry_path_skips_unusable_entries() {
        let env = |name: &str| match name {
            "EMPTY" => Some(String::new()),
            _ => None,
        };
        assert_eq!(
            parse_registry_path_value(r"%NOPE%\bin;%EMPTY%\bin;C:\Tools", &env),
            vec![PathBuf::from(r"C:\Tools")]
        );
        // Unterminated `%` cannot be expanded, so the entry is dropped.
        assert!(parse_registry_path_value(r"C:\%FOO", &env).is_empty());
        assert!(parse_registry_path_value("", &env).is_empty());
        assert!(parse_registry_path_value("  ;  ", &env).is_empty());
    }

    #[test]
    fn find_in_path_with_skips_registry_on_hit_and_handles_missing_process_path() {
        use std::cell::Cell;
        let base = std::env::temp_dir().join(format!(
            "octopus-find-in-path-with-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let proc_dir = base.join("proc");
        let reg_dir = base.join("reg");
        fs::create_dir_all(&proc_dir).unwrap();
        fs::create_dir_all(&reg_dir).unwrap();
        let proc_bin = proc_dir.join("pi");
        let reg_bin = reg_dir.join("omp");
        fs::write(&proc_bin, "").unwrap();
        fs::write(&reg_bin, "").unwrap();

        // 进程 PATH 命中时不读取注册表
        let called = Cell::new(false);
        let hit = find_in_path_with(
            Some(std::env::join_paths([&proc_dir]).unwrap()),
            || {
                called.set(true);
                vec![reg_dir.clone()]
            },
            "pi",
            |_| false,
        );
        assert_eq!(hit, Some(proc_bin));
        assert!(!called.get());

        // 进程 PATH 未命中时才回退注册表
        let hit_reg = find_in_path_with(
            Some(std::env::join_paths([&proc_dir]).unwrap()),
            || vec![proc_dir.clone(), reg_dir.clone()],
            "omp",
            |_| false,
        );
        assert_eq!(hit_reg, Some(reg_bin.clone()));

        // 进程 PATH 缺失时仍能搜到注册表目录
        let hit_no_env = find_in_path_with(None, || vec![reg_dir.clone()], "omp", |_| false);
        assert_eq!(hit_no_env, Some(reg_bin));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_path_dirs_keeps_process_first_and_dedups() {
        let process = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let registry = vec![PathBuf::from("/b"), PathBuf::from("/c")];
        assert_eq!(
            merge_path_dirs(process, registry),
            vec![
                PathBuf::from("/a"),
                PathBuf::from("/b"),
                PathBuf::from("/c")
            ]
        );
    }

    #[test]
    fn dedup_path_dirs_drops_empty_and_duplicate_entries() {
        assert_eq!(
            dedup_path_dirs(vec![
                PathBuf::from(""),
                PathBuf::from("/a"),
                PathBuf::from("/a")
            ]),
            vec![PathBuf::from("/a")]
        );
    }

    #[cfg(windows)]
    #[test]
    fn dedup_path_dirs_is_case_insensitive_on_windows() {
        assert_eq!(
            dedup_path_dirs(vec![
                PathBuf::from(r"C:\Tools"),
                PathBuf::from(r"c:\tools\")
            ]),
            vec![PathBuf::from(r"C:\Tools")]
        );
    }

    #[cfg(windows)]
    #[test]
    fn registry_path_value_returns_none_for_missing_key() {
        use winreg::enums::HKEY_CURRENT_USER;
        assert!(open_reg_env_key(HKEY_CURRENT_USER, r"Software\__octopus_no_such_key__").is_none());
    }

    #[cfg(not(windows))]
    #[test]
    fn windows_registry_path_dirs_is_empty_off_windows() {
        assert!(windows_registry_path_dirs().is_empty());
    }

    #[test]
    fn copy_dir_recursive_roundtrip() {
        let base =
            std::env::temp_dir().join(format!("octopus-platform-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        let dst = base.join("dst");
        fs::create_dir_all(src.join("nested")).unwrap();
        fs::write(src.join("nested/file.txt"), b"hi").unwrap();
        copy_dir_recursive(&src, &dst).unwrap();
        assert_eq!(
            fs::read_to_string(dst.join("nested/file.txt")).unwrap(),
            "hi"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn strip_trailing_slash_normalizes_picker_paths() {
        // macOS `POSIX path of` 对目录/包别名会追加结尾 `/`
        assert_eq!(
            strip_trailing_slash("/Applications/Cisco/"),
            "/Applications/Cisco"
        );
        assert_eq!(
            strip_trailing_slash("/Applications/AndDrive.app/"),
            "/Applications/AndDrive.app"
        );
        // 根目录与普通文件不受影响
        assert_eq!(strip_trailing_slash("/"), "/");
        assert_eq!(
            strip_trailing_slash("/usr/local/bin/myagent"),
            "/usr/local/bin/myagent"
        );
        assert_eq!(strip_trailing_slash(""), "");
    }

    #[test]
    fn remove_dir_link_keeps_linked_content() {
        let base =
            std::env::temp_dir().join(format!("octopus-remove-dir-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let main_plugins = base.join("main/plugins");
        fs::create_dir_all(&main_plugins).unwrap();
        fs::write(main_plugins.join("SENTINEL"), b"sentinel").unwrap();
        let env = base.join("env");
        fs::create_dir_all(&env).unwrap();
        let link = env.join("plugins");
        symlink_dir(&main_plugins, &link).unwrap();
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());

        assert!(remove_dir_link(&link).unwrap());
        assert!(fs::symlink_metadata(&link).is_err(), "链接本身应被删除");
        assert_eq!(
            fs::read(main_plugins.join("SENTINEL")).unwrap(),
            b"sentinel",
            "解除链接不得删掉被指向目录里的内容"
        );

        // 编排随后在原位置建立目标环境自己的独立目录
        fs::create_dir_all(&link).unwrap();
        let meta = fs::symlink_metadata(&link).unwrap();
        assert!(!meta.file_type().is_symlink());
        assert!(meta.file_type().is_dir());
        assert!(fs::read_dir(&link).unwrap().next().is_none());
        assert_eq!(
            fs::read(main_plugins.join("SENTINEL")).unwrap(),
            b"sentinel"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_dir_link_leaves_real_dir_untouched() {
        let base =
            std::env::temp_dir().join(format!("octopus-remove-real-dir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let real = base.join("plugins");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("KEEP"), b"keep").unwrap();

        assert!(
            !remove_dir_link(&real).unwrap(),
            "真实目录不能被当成链接删掉"
        );
        assert_eq!(fs::read(real.join("KEEP")).unwrap(), b"keep");
        assert!(!remove_dir_link(&base.join("missing")).unwrap());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn process_launch_target_keeps_real_executables() {
        let (program, prefix) = process_launch_target(Path::new("/usr/local/bin/claude"));
        assert_eq!(program, PathBuf::from("/usr/local/bin/claude"));
        assert!(prefix.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn process_launch_target_keeps_batch_files_unwrapped() {
        // 不再包 cmd.exe /C：包了会绕开 std 的批处理转义（CVE-2024-24576）。
        let (program, prefix) = process_launch_target(Path::new("C:\\npm\\claude.CMD"));
        assert_eq!(program, PathBuf::from("C:\\npm\\claude.CMD"));
        assert!(prefix.is_empty());
    }
}
