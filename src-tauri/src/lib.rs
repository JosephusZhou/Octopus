// Suppress `unexpected cfg` warnings from the `objc` 0.2 crate macros
// (msg_send!, class! use `cfg!(feature = "cargo-clippy")` which is outdated).
#![allow(unexpected_cfgs)]

mod about;
mod agent_model_config;
mod agent_open;
mod agents;
mod ai_provider;
mod backup;
mod backup_schedule;
mod claude_env;
mod claude_plugins;
mod codex_env;
mod config;
mod config_sync_io;
mod crypto;
mod db;
mod http_client;
mod mcp_config;
mod minimax_model_config;
mod opencode_config;
mod pi_model_config;
mod platform;
mod project_config;
mod provider_sync;
mod route_aggregation;
mod skills;
mod sniff;
mod upgrade;
mod webdav;

#[tauri::command]
async fn get_app_config() -> Result<config::AppConfig, String> {
    config::load_app_config()
}

#[tauri::command]
async fn set_theme(theme: String) -> Result<config::AppConfig, String> {
    config::set_theme(theme)
}

/// Set the native window appearance so OS-drawn chrome matches the page theme:
/// macOS inactive traffic lights (gray for dark, light-gray for light) and
/// Windows immersive dark title bar.
/// category: "system" 恢复跟随系统（macOS setAppearance:nil / Windows DWM -1），
/// "light" / "dark" 显式指定。
///
/// 重要：macOS 上 WKWebView 的 prefers-color-scheme 跟随窗口 NSAppearance 而非系统，
/// 因此从 light/dark 切回 system 时**必须**把 appearance 重置为 nil，否则 CSS 的
/// 深色媒体查询会一直命中（表现为「跟随系统」仍停留在深色）。
#[tauri::command]
async fn set_window_appearance(category: String, app: tauri::AppHandle) -> Result<(), String> {
    let mode = match category.as_str() {
        "system" => None,
        "dark" => Some(true),
        _ => Some(false),
    };
    #[cfg(target_os = "macos")]
    {
        set_ns_window_appearance(&app, mode);
    }
    #[cfg(target_os = "windows")]
    {
        set_windows_titlebar_appearance(&app, mode);
    }
    let _ = mode;
    Ok(())
}

#[tauri::command]
async fn set_text_size(percent: u32, app: tauri::AppHandle) -> Result<config::AppConfig, String> {
    let cfg = config::set_text_size(percent)?;
    apply_zoom(&app, cfg.text_size);
    Ok(cfg)
}

/// 将文字大小应用到主窗口的 webview 页面缩放（magpie 同款：100/110/125/150 %）。
/// 页面整体（文字、布局、控件、间距）等比缩放；CSS 里的 `--zoom` 变量另行
/// 反算修正 macOS traffic lights 等原生元素的对齐（见 index.css）。
fn apply_zoom(app: &tauri::AppHandle, percent: u32) {
    let zoom = f64::from(percent) / 100.0;
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_zoom(zoom);
    }
}

#[tauri::command]
async fn get_network_settings() -> Result<config::NetworkSettings, String> {
    config::load_network_settings()
}

#[tauri::command]
async fn update_network_settings(
    settings: config::NetworkSettings,
) -> Result<config::NetworkSettings, String> {
    config::save_network_settings(settings)
}

#[tauri::command]
async fn sniff_agents() -> Result<Vec<sniff::SniffResult>, String> {
    let results = sniff::sniff_agents();
    db::save_agents(&results)?;
    Ok(results)
}

#[tauri::command]
async fn agent_open_targets(name: String) -> Result<agent_open::AgentOpenTargets, String> {
    Ok(agent_open::open_targets(&name))
}

#[tauri::command]
async fn reveal_agent_config_dir(name: String) -> Result<agent_open::AgentOpenResult, String> {
    tauri::async_runtime::spawn_blocking(move || agent_open::reveal_config_dir(name))
        .await
        .map_err(|e| format!("打开配置目录任务失败: {e}"))?
}

#[tauri::command]
async fn open_agent_config_file(
    name: String,
    kind: String,
) -> Result<agent_open::AgentOpenResult, String> {
    tauri::async_runtime::spawn_blocking(move || agent_open::open_config_file(name, kind))
        .await
        .map_err(|e| format!("打开配置文件任务失败: {e}"))?
}

#[tauri::command]
async fn read_agent_prompt(name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || agent_open::read_agent_prompt(&name))
        .await
        .map_err(|e| format!("读取全局提示词任务失败: {e}"))?
}

#[tauri::command]
async fn write_agent_prompt(
    name: String,
    content: String,
) -> Result<agent_open::AgentOpenResult, String> {
    tauri::async_runtime::spawn_blocking(move || agent_open::write_agent_prompt(&name, &content))
        .await
        .map_err(|e| format!("保存全局提示词任务失败: {e}"))?
}

/// 扫描时兜底执行 Antigravity 旧全局提示词迁移（启动升级步骤之外的第二处触发点）。
/// 失败只回传原因，不阻断扫描。
#[tauri::command]
async fn migrate_antigravity_prompt() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(agent_open::migrate_antigravity_legacy_prompt)
        .await
        .map_err(|e| format!("迁移旧提示词任务失败: {e}"))?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentConfigStat {
    name: String,
    mcp_count: usize,
    skill_count: usize,
}

#[tauri::command]
async fn get_agent_config_stats(names: Vec<String>) -> Result<Vec<AgentConfigStat>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // 一次扫描上下文贯穿全部 Agent，避免每个 Agent 各读一遍技能库
        let ctx = skills::ScanCtx::new();
        names
            .iter()
            .map(|name| AgentConfigStat {
                name: name.clone(),
                mcp_count: mcp_config::count_agent_mcp_entries(name),
                skill_count: skills::count_agent_skills_in(&ctx, name),
            })
            .collect()
    })
    .await
    .map_err(|e| format!("读取 Agent 配置统计任务失败: {e}"))
}

/// One MCP entry shown on the agent detail page (secrets like env/headers omitted).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentMcpInfo {
    title: String,
    transport: String,
    command: String,
    args: Vec<String>,
    url: String,
}

/// Everything the agent detail page shows for one agent.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentDetail {
    name: String,
    display_name: String,
    icon: String,
    found: bool,
    install_paths: Vec<String>,
    config_dirs: Vec<String>,
    config_dir: Option<String>,
    mcp_file: Option<String>,
    settings_file: Option<String>,
    prompt_file: Option<String>,
    /// 该 Agent 的 MCP 是否由 Octopus 统一管理（false 时详情页隐藏 MCP 板块）。
    mcp_supported: bool,
    /// 该 Agent 是否支持 Skills（false 时详情页隐藏 Skills 板块）。
    skills_supported: bool,
    mcps: Vec<AgentMcpInfo>,
    skills: Vec<skills::AgentSkillInfo>,
    /// 私有 skills 目录里存在、但不属于本应用技能库的外部技能（只给「另有 N 个」提示）。
    external_skills: Vec<skills::AgentExternalSkill>,
}

#[tauri::command]
async fn get_agent_detail(name: String) -> Result<AgentDetail, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Base info comes from the cached scan (same source as the list view);
        // strip stale shim paths like `get_cached_agents` does.
        let cached = db::load_agents().unwrap_or_default();
        let row = cached.into_iter().find(|a| a.name == name);
        let (display_name, icon, found, mut install_paths, config_dirs) = match row {
            Some(a) => (
                a.display_name,
                a.icon,
                a.found,
                a.install_paths,
                a.config_dirs,
            ),
            // 缓存缺失时也以注册表为准，避免详情页标题回退成内部 id（如 `omo`）。
            None => {
                let spec = crate::agents::find(&name);
                (
                    spec.map(|s| s.display_name.to_string())
                        .unwrap_or_else(|| name.clone()),
                    spec.map(|s| s.icon.to_string())
                        .unwrap_or_else(|| "?".to_string()),
                    false,
                    Vec::new(),
                    Vec::new(),
                )
            }
        };
        install_paths.retain(|p| !sniff::is_shim_path(p));

        let targets = agent_open::open_targets(&name);

        let (mcp_supported, skills_supported) = crate::agents::find(&name)
            .map(|spec| (spec.mcp_managed, spec.skills_supported))
            .unwrap_or((false, false));

        let mcps = if mcp_supported {
            mcp_config::list_agent_mcp_entries(&name)
                .into_iter()
                .map(|(title, draft)| AgentMcpInfo {
                    title,
                    transport: draft.transport,
                    command: draft.command,
                    args: draft.args,
                    url: draft.url,
                })
                .collect()
        } else {
            Vec::new()
        };

        let (skills, external_skills) = if skills_supported {
            skills::agent_detail_skills(&name)
        } else {
            (Vec::new(), Vec::new())
        };

        AgentDetail {
            name,
            display_name,
            icon,
            found,
            install_paths,
            config_dirs,
            config_dir: targets.config_dir,
            mcp_file: targets.mcp_file,
            settings_file: targets.settings_file,
            prompt_file: targets.prompt_file,
            mcp_supported,
            skills_supported,
            mcps,
            skills,
            external_skills,
        }
    })
    .await
    .map_err(|e| format!("读取 Agent 详情任务失败: {e}"))
}

/// 哪些已注册 Agent 会直接读取跨 Agent 公共 Skills 目录 `~/.agents/skills`。
///
/// 前端用它把「应用到 Agent」弹窗里这些 Agent 渲染成「已跟随全局」的灰勾态，
/// 而不是把它们当成可单独勾选的目标。数据源是 `agents.rs` 的登记位，不另维护一份。
#[tauri::command]
async fn list_shared_skills_agents() -> Vec<String> {
    crate::agents::agents()
        .iter()
        .filter(|spec| spec.skills_supported && spec.reads_shared_skills)
        .map(|spec| spec.name.to_string())
        .collect()
}

#[tauri::command]
async fn get_cached_agents() -> Result<Vec<sniff::SniffResult>, String> {
    let mut agents = db::load_agents()?;
    // Cached scans taken while a CLI interceptor (e.g. cmux) was active may hold
    // stale shim paths. Strip them on read so the display self-heals without a
    // manual rescan; `found`/config dirs are left as stored, and the next real
    // sniff overwrites the row with clean paths.
    for agent in &mut agents {
        agent.install_paths.retain(|p| !sniff::is_shim_path(p));
    }
    Ok(agents)
}

#[tauri::command]
async fn add_agent_manual(
    name: String,
    cli_path: Option<String>,
    config_dir: Option<String>,
) -> Result<sniff::SniffResult, String> {
    let initials = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>();
    let icon = if initials.is_empty() {
        "?".to_string()
    } else {
        initials.to_uppercase()
    };

    let install_paths: Vec<String> = cli_path.into_iter().collect();
    let config_dirs: Vec<String> = config_dir.into_iter().collect();

    let agent = sniff::SniffResult {
        name: name.to_lowercase().replace(' ', "-"),
        display_name: name,
        icon,
        found: true,
        install_paths,
        config_dirs,
    };

    // Save to DB
    db::save_agents(&[agent.clone()])?;

    Ok(agent)
}

#[tauri::command]
async fn apply_mcp_to_agents(
    draft: mcp_config::McpDraft,
    agents: Vec<String>,
) -> Result<mcp_config::McpBatchResult, String> {
    Ok(mcp_config::apply_mcp_to_agents(&draft, &agents))
}

#[tauri::command]
async fn remove_mcp_from_agents(
    title: String,
    agents: Vec<String>,
) -> Result<mcp_config::McpBatchResult, String> {
    Ok(mcp_config::remove_mcp_from_agents(&title, &agents))
}

#[tauri::command]
async fn sniff_mcp_servers() -> Result<mcp_config::McpSniffResult, String> {
    let sniffed = mcp_config::sniff_mcp_servers();
    let existing = db::load_mcp_servers().unwrap_or_default();
    let merged = mcp_config::merge_sniffed_servers(&existing, &sniffed.servers);
    db::replace_mcp_servers(&merged)?;
    Ok(mcp_config::McpSniffResult {
        servers: merged,
        scanned_agents: sniffed.scanned_agents,
        found_entries: sniffed.found_entries,
        message: sniffed.message,
    })
}

#[tauri::command]
async fn get_mcp_servers() -> Result<Vec<mcp_config::McpServerRecord>, String> {
    db::load_mcp_servers()
}

#[tauri::command]
async fn save_mcp_servers(servers: Vec<mcp_config::McpServerRecord>) -> Result<(), String> {
    db::replace_mcp_servers(&servers)
}

#[tauri::command]
async fn delete_mcp_server(id: String) -> Result<(), String> {
    db::delete_mcp_server(&id)
}

#[tauri::command]
async fn test_mcp_connection(
    draft: mcp_config::McpDraft,
) -> Result<mcp_config::McpTestResult, String> {
    // Spawns a child process / blocking HTTP probe — offload from the async runtime.
    tauri::async_runtime::spawn_blocking(move || mcp_config::test_mcp_connection(draft))
        .await
        .map_err(|e| format!("MCP 连通性测试任务失败: {}", e))
}

#[tauri::command]
async fn get_webdav_connections() -> Result<Vec<webdav::WebDavConnection>, String> {
    webdav::list_connections()
}

#[tauri::command]
async fn upsert_webdav_connection(
    payload: webdav::WebDavUpsertPayload,
) -> Result<webdav::WebDavConnection, String> {
    webdav::upsert_connection(payload)
}

#[tauri::command]
async fn delete_webdav_connection(id: String) -> Result<(), String> {
    webdav::delete_connection(id)
}

#[tauri::command]
async fn test_webdav_connection(id: String) -> Result<webdav::WebDavTestResult, String> {
    // Blocking HTTP probe — offload from the async runtime.
    tauri::async_runtime::spawn_blocking(move || webdav::test_connection(id))
        .await
        .map_err(|e| format!("WebDAV 测试任务失败: {}", e))?
}

#[tauri::command]
async fn test_webdav_connection_draft(
    draft: webdav::WebDavDraftProbe,
) -> Result<webdav::WebDavTestResult, String> {
    tauri::async_runtime::spawn_blocking(move || webdav::test_connection_draft(draft))
        .await
        .map_err(|e| format!("WebDAV 测试任务失败: {}", e))?
}

#[tauri::command]
async fn list_backup_units() -> Result<Vec<backup::BackupUnitNode>, String> {
    tauri::async_runtime::spawn_blocking(backup::list_backup_units)
        .await
        .map_err(|e| format!("探测备份源任务失败: {}", e))?
}

#[tauri::command]
async fn get_backup_settings() -> Result<config::BackupSettings, String> {
    backup::get_backup_settings()
}

#[tauri::command]
async fn update_backup_settings(
    settings: config::BackupSettings,
) -> Result<config::BackupSettings, String> {
    backup::update_backup_settings(settings)
}

#[tauri::command]
async fn run_backup_upload(
    app: tauri::AppHandle,
    payload: backup::BackupRunPayload,
) -> Result<backup::BackupRunResult, String> {
    tauri::async_runtime::spawn_blocking(move || backup::run_backup_upload(app, payload))
        .await
        .map_err(|e| format!("备份任务失败: {}", e))?
}

#[tauri::command]
async fn list_remote_backups(
    payload: backup::ListRemoteBackupsPayload,
) -> Result<Vec<backup::RemoteBackupItem>, String> {
    tauri::async_runtime::spawn_blocking(move || backup::list_remote_backups(payload))
        .await
        .map_err(|e| format!("列举远程备份任务失败: {}", e))?
}

#[tauri::command]
async fn restore_remote_backup(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    payload: backup::RestoreBackupPayload,
) -> Result<backup::RestoreBackupResult, String> {
    // Lock before extraction as well, so a user start/stop/key edit cannot race the
    // restored disk snapshot and its subsequent in-memory application.
    let _lifecycle = state.lifecycle.lock().await;
    let event_app = app.clone();
    let mut result =
        tauri::async_runtime::spawn_blocking(move || backup::restore_remote_backup(app, payload))
            .await
            .map_err(|e| format!("恢复备份任务失败: {e}"))??;
    if result.restored_files > 0 {
        let loaded =
            tauri::async_runtime::spawn_blocking(config::load_route_aggregation_config_strict)
                .await
                .map_err(|e| format!("重载恢复配置任务失败: {e}"));
        match loaded {
            Ok(Ok(config)) => {
                if let Err(error) = state.apply_runtime_config(config).await {
                    result.warnings.push(error);
                }
            }
            Ok(Err(error)) | Err(error) => result.warnings.push(error),
        }
        result.warnings.extend(state.refresh_restored_pools().await);
        if !result.warnings.is_empty() {
            result
                .message
                .push_str("；部分重载或同步未完成，请查看下方警告");
        }
    }
    {
        use tauri::Emitter;
        let _ = event_app.emit("provider-sources-changed", ());
    }
    Ok(result)
}

#[tauri::command]
async fn get_auto_backup_settings() -> Result<backup_schedule::AutoBackupSettingsDto, String> {
    backup_schedule::get_auto_backup_settings()
}

#[tauri::command]
async fn update_auto_backup_settings(
    update: backup_schedule::AutoBackupSettingsUpdate,
) -> Result<backup_schedule::AutoBackupSettingsDto, String> {
    backup_schedule::update_auto_backup_settings(update)
}

#[tauri::command]
async fn set_backup_passphrase(
    passphrase: Option<String>,
) -> Result<backup_schedule::BackupPassphraseStatusDto, String> {
    tauri::async_runtime::spawn_blocking(move || backup_schedule::set_backup_passphrase(passphrase))
        .await
        .map_err(|e| format!("保存备份口令任务失败: {}", e))?
}

#[tauri::command]
async fn get_auto_backup_status() -> Result<backup_schedule::AutoBackupStatus, String> {
    tauri::async_runtime::spawn_blocking(backup_schedule::get_auto_backup_status)
        .await
        .map_err(|e| format!("查询自动备份状态任务失败: {}", e))?
}

#[tauri::command]
async fn run_auto_backup_now(app: tauri::AppHandle) -> Result<backup::BackupRunResult, String> {
    tauri::async_runtime::spawn_blocking(move || backup_schedule::run_auto_backup_now(app))
        .await
        .map_err(|e| format!("自动备份任务失败: {}", e))?
}

#[tauri::command]
async fn list_skills() -> Result<skills::SkillsListResult, String> {
    tauri::async_runtime::spawn_blocking(skills::list_skills)
        .await
        .map_err(|e| format!("列出 skills 任务失败: {}", e))?
}

#[tauri::command]
async fn sniff_skills() -> Result<skills::SkillSniffResult, String> {
    tauri::async_runtime::spawn_blocking(skills::sniff_skills)
        .await
        .map_err(|e| format!("嗅探 skills 任务失败: {}", e))?
}

#[tauri::command]
async fn preview_sniff_skills() -> Result<skills::SniffPreviewResult, String> {
    tauri::async_runtime::spawn_blocking(skills::preview_sniff_skills)
        .await
        .map_err(|e| format!("预览嗅探 skills 任务失败: {}", e))?
}

#[tauri::command]
async fn import_sniffed_skills(keys: Vec<String>) -> Result<skills::SniffImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || skills::import_sniffed_skills(keys))
        .await
        .map_err(|e| format!("导入嗅探 skills 任务失败: {}", e))?
}

#[tauri::command]
async fn check_skill_updates() -> Result<skills::SkillUpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(skills::check_skill_updates)
        .await
        .map_err(|e| format!("检查 skills 更新任务失败: {}", e))?
}

#[tauri::command]
async fn scan_skill_repo_changes() -> Result<skills::SkillRepoChangesResult, String> {
    tauri::async_runtime::spawn_blocking(skills::scan_skill_repo_changes)
        .await
        .map_err(|e| format!("扫描仓库差异任务失败: {}", e))?
}

#[tauri::command]
async fn import_repo_candidates(
    selections: Vec<skills::RepoCandidateInput>,
    tag: Option<String>,
) -> Result<skills::BatchSkillResult, String> {
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || skills::import_repo_candidates(selections, tag))
        .await
        .map_err(|e| format!("导入远端候选任务失败: {}", e))?
}

#[tauri::command]
async fn add_skill_local(
    path: String,
    tag: Option<String>,
    overwrite_ids: Option<Vec<String>>,
) -> Result<skills::SkillActionResult, String> {
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || skills::add_skill_local(path, tag, overwrite_ids))
        .await
        .map_err(|e| format!("导入本地 skill 任务失败: {}", e))?
}

#[tauri::command]
async fn check_skill_local_duplicate(
    path: String,
) -> Result<skills::SkillDuplicateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || skills::check_skill_local_duplicate(path))
        .await
        .map_err(|e| format!("检查本地 skill 重复任务失败: {}", e))?
}

#[tauri::command]
async fn pick_and_add_skill_local(
    tag: Option<String>,
) -> Result<skills::SkillActionResult, String> {
    // Folder picker must run on a blocking thread; osascript is sync.
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || skills::pick_local_skill_folder(tag))
        .await
        .map_err(|e| format!("选择 skill 目录任务失败: {}", e))?
}

#[tauri::command]
async fn pick_skill_folder_path(title: Option<String>) -> Result<Option<String>, String> {
    let title = title.unwrap_or_else(|| "选择目录".into());
    let result = tauri::async_runtime::spawn_blocking(move || crate::platform::pick_folder(&title))
        .await
        .map_err(|e| format!("选择目录任务失败: {}", e))??;
    Ok(result.map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
async fn add_skill_github(
    url: String,
    tag: Option<String>,
) -> Result<skills::SkillActionResult, String> {
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || skills::add_skill_github(url, tag))
        .await
        .map_err(|e| format!("从 GitHub 导入 skill 任务失败: {}", e))?
}

#[tauri::command]
async fn add_skill_gitcode(
    url: String,
    tag: Option<String>,
) -> Result<skills::SkillActionResult, String> {
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || skills::add_skill_gitcode(url, tag))
        .await
        .map_err(|e| format!("从 GitCode 导入 skill 任务失败: {}", e))?
}

#[tauri::command]
async fn update_skill(skill_id: String) -> Result<skills::SkillActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || skills::update_skill(skill_id))
        .await
        .map_err(|e| format!("更新 skill 任务失败: {}", e))?
}

#[tauri::command]
async fn update_skills_batch(ids: Vec<String>) -> Result<skills::BatchSkillResult, String> {
    tauri::async_runtime::spawn_blocking(move || skills::update_skills_batch(ids))
        .await
        .map_err(|e| format!("批量更新 skills 任务失败: {}", e))?
}

#[tauri::command]
async fn check_export_duplicates(
    skill_ids: Vec<String>,
) -> Result<skills::ExportDuplicateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || skills::check_export_duplicates(skill_ids))
        .await
        .map_err(|e| format!("检查导出重复任务失败: {}", e))?
}

#[tauri::command]
async fn export_skills_to_dir(
    skill_ids: Vec<String>,
    install_mode: Option<String>,
    target_dir: String,
    overwrite_ids: Option<Vec<String>>,
) -> Result<skills::BatchSkillResult, String> {
    let install_mode = skills::SkillInstallMode::from_wire(install_mode.as_deref());
    let overwrite_ids = overwrite_ids.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        skills::export_skills_to_dir(skill_ids, install_mode, target_dir, overwrite_ids)
    })
    .await
    .map_err(|e| format!("应用 skill 到目录任务失败: {}", e))?
}

#[tauri::command]
async fn open_external_url(url: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || skills::open_external_url(url))
        .await
        .map_err(|e| format!("打开链接任务失败: {}", e))?
}

#[tauri::command]
async fn delete_skill(
    skill_id: String,
    delete_agent_copies: Option<bool>,
) -> Result<skills::SkillActionResult, String> {
    let delete_copies = delete_agent_copies.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || skills::delete_skill(skill_id, delete_copies))
        .await
        .map_err(|e| format!("删除 skill 任务失败: {}", e))?
}

#[tauri::command]
async fn apply_skill_to_agents(
    skill_id: String,
    agents: Vec<String>,
    tag: Option<String>,
    install_mode: Option<String>,
    global_applied: Option<bool>,
    confirmed: Option<bool>,
) -> Result<skills::SkillApplyResult, String> {
    let tag = tag.unwrap_or_default();
    let install_mode = skills::SkillInstallMode::from_wire(install_mode.as_deref());
    let global_applied = global_applied.unwrap_or(false);
    let confirmed = confirmed.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        skills::apply_skill_to_agents(
            skill_id,
            agents,
            tag,
            install_mode,
            global_applied,
            confirmed,
        )
    })
    .await
    .map_err(|e| format!("应用 skill 到 Agent 任务失败: {}", e))?
}

/// 备份恢复后检查公共目录与技能库的一致性，返回需要重新应用的技能 id。
#[tauri::command]
async fn check_shared_skills_consistency() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(skills::shared_skills_needing_resync)
        .await
        .map_err(|e| format!("检查全局技能一致性任务失败: {}", e))?
}

/// 让公共目录回到与技能库一致的状态（备份恢复后的「清理并重建全局技能」）。
#[tauri::command]
async fn resync_shared_skills() -> Result<skills::SharedResyncResult, String> {
    tauri::async_runtime::spawn_blocking(skills::resync_shared_skills)
        .await
        .map_err(|e| format!("重建全局技能任务失败: {}", e))?
}

/// 公共目录里不属于技能库的技能（只读展示，可逐条导入）。
#[tauri::command]
async fn list_external_shared_skills() -> Result<Vec<skills::ExternalSharedSkill>, String> {
    tauri::async_runtime::spawn_blocking(skills::list_external_shared_skills)
        .await
        .map_err(|e| format!("读取外部技能任务失败: {}", e))?
}

/// 把公共目录里的外部技能导入技能库（不动公共目录原条目）。
#[tauri::command]
async fn import_external_shared_skill(
    skill_id: String,
    tag: Option<String>,
) -> Result<skills::SkillActionResult, String> {
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        skills::import_external_shared_skill(skill_id, tag)
    })
    .await
    .map_err(|e| format!("导入外部技能任务失败: {}", e))?
}

/// 手动合并：删掉某 Agent 私有目录里与全局重复的副本（唯一能删真实目录的入口）。
#[tauri::command]
async fn merge_skill_copy_into_shared(
    skill_id: String,
    agent: String,
) -> Result<skills::SkillActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        skills::merge_private_copy_into_shared(skill_id, agent)
    })
    .await
    .map_err(|e| format!("合并私有副本任务失败: {}", e))?
}

#[tauri::command]
async fn batch_delete_skills(
    skill_ids: Vec<String>,
    delete_agent_copies: Option<bool>,
) -> Result<skills::BatchSkillResult, String> {
    let delete_copies = delete_agent_copies.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        skills::batch_delete_skills(skill_ids, delete_copies)
    })
    .await
    .map_err(|e| format!("批量删除 skill 任务失败: {}", e))?
}

#[tauri::command]
async fn batch_apply_skills_to_agents(
    skill_ids: Vec<String>,
    agents: Vec<String>,
    mode: String,
    install_mode: Option<String>,
    global_applied: Option<bool>,
    confirmed: Option<bool>,
) -> Result<skills::BatchSkillResult, String> {
    // 未知模式一律退回到「追加」，避免误触发覆盖导致解除现有应用。
    let apply_mode = if mode == "replace" {
        skills::BatchApplyMode::Replace
    } else {
        skills::BatchApplyMode::Add
    };
    let install_mode = skills::SkillInstallMode::from_wire(install_mode.as_deref());
    let global_applied = global_applied.unwrap_or(false);
    let confirmed = confirmed.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        skills::batch_apply_skills_to_agents(
            skill_ids,
            agents,
            apply_mode,
            install_mode,
            global_applied,
            confirmed,
        )
    })
    .await
    .map_err(|e| format!("批量应用 skill 到 Agent 任务失败: {}", e))?
}

#[tauri::command]
async fn batch_set_skill_tag(
    skill_ids: Vec<String>,
    tag: Option<String>,
) -> Result<skills::BatchSkillResult, String> {
    let tag = tag.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || skills::batch_set_skill_tag(skill_ids, tag))
        .await
        .map_err(|e| format!("批量设置 skill 标签任务失败: {}", e))?
}

#[tauri::command]
async fn list_claude_environments() -> Result<Vec<claude_env::ClaudeEnvironment>, String> {
    tauri::async_runtime::spawn_blocking(claude_env::list_environments)
        .await
        .map_err(|e| format!("列出 Claude 环境任务失败: {}", e))?
}

#[tauri::command]
async fn sniff_claude_environments() -> Result<claude_env::ClaudeEnvSniffResult, String> {
    tauri::async_runtime::spawn_blocking(claude_env::sniff_environments)
        .await
        .map_err(|e| format!("扫描 Claude 环境任务失败: {}", e))?
}

#[tauri::command]
async fn import_claude_environment(
    payload: claude_env::ClaudeEnvImportPayload,
) -> Result<claude_env::ClaudeEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::import_environment(payload))
        .await
        .map_err(|e| format!("导入 Claude 环境任务失败: {}", e))?
}

#[tauri::command]
async fn clone_claude_environment(
    payload: claude_env::ClaudeEnvClonePayload,
) -> Result<claude_env::ClaudeEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::clone_environment(payload))
        .await
        .map_err(|e| format!("复制 Claude 环境任务失败: {}", e))?
}

#[tauri::command]
async fn upsert_claude_environment(
    payload: claude_env::ClaudeEnvUpsertPayload,
) -> Result<claude_env::ClaudeEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::upsert_environment(payload))
        .await
        .map_err(|e| format!("更新 Claude 环境任务失败: {}", e))?
}

#[tauri::command]
async fn delete_claude_environment(
    id: String,
    delete_files: bool,
) -> Result<claude_env::ClaudeEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::delete_environment(id, delete_files))
        .await
        .map_err(|e| format!("删除 Claude 环境任务失败: {}", e))?
}

#[tauri::command]
async fn install_claude_env_alias(id: String) -> Result<claude_env::ClaudeEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::install_env_alias(id))
        .await
        .map_err(|e| format!("写入 shell 别名任务失败: {}", e))?
}

#[tauri::command]
async fn remove_claude_env_alias(id: String) -> Result<claude_env::ClaudeEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::remove_env_alias(id))
        .await
        .map_err(|e| format!("移除 shell 别名任务失败: {}", e))?
}

#[tauri::command]
async fn remove_all_claude_env_aliases() -> Result<claude_env::ClaudeEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(claude_env::remove_all_aliases)
        .await
        .map_err(|e| format!("清除 shell 别名任务失败: {}", e))?
}

#[tauri::command]
async fn get_claude_env_shell_status() -> Result<claude_env::ClaudeEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(claude_env::get_shell_status)
        .await
        .map_err(|e| format!("读取 shell 状态任务失败: {}", e))?
}

#[tauri::command]
async fn reveal_claude_env_dir(id: String) -> Result<claude_env::ClaudeEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::reveal_dir(id))
        .await
        .map_err(|e| format!("打开目录任务失败: {}", e))?
}

#[tauri::command]
async fn open_claude_env_settings(id: String) -> Result<claude_env::ClaudeEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::open_settings(id))
        .await
        .map_err(|e| format!("打开配置文件任务失败: {}", e))?
}

#[tauri::command]
async fn get_claude_env_secret(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::get_env_secret(id))
        .await
        .map_err(|e| format!("读取环境密钥任务失败: {}", e))?
}

#[tauri::command]
async fn sync_claude_env_mcp(id: String) -> Result<claude_env::ClaudeEnvMcpSyncResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::sync_mcp_to_environment(id))
        .await
        .map_err(|e| format!("同步 MCP 任务失败: {}", e))?
}

#[tauri::command]
async fn sync_claude_env_skills(
    id: String,
) -> Result<claude_env::ClaudeEnvSkillsSyncResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::sync_skills_to_environment(id))
        .await
        .map_err(|e| format!("同步 Claude skills 任务失败: {e}"))?
}

#[tauri::command]
async fn sync_all_claude_env_mcp() -> Result<claude_env::ClaudeEnvMcpSyncResult, String> {
    tauri::async_runtime::spawn_blocking(claude_env::sync_mcp_to_all_environments)
        .await
        .map_err(|e| format!("批量同步 MCP 任务失败: {}", e))?
}

#[tauri::command]
async fn get_claude_env_mcp_status() -> Result<claude_env::ClaudeEnvMcpStatusResult, String> {
    tauri::async_runtime::spawn_blocking(claude_env::get_mcp_sync_status)
        .await
        .map_err(|e| format!("读取 MCP 同步状态任务失败: {}", e))?
}

#[tauri::command]
async fn list_claude_env_plugins(
    id: String,
) -> Result<claude_plugins::ClaudeEnvPluginsResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_plugins::list_plugins_for_env(id))
        .await
        .map_err(|e| format!("读取 Claude 环境插件任务失败: {e}"))?
}

/// 把主环境的插件同步到某个自定义环境（默认环境直接拒绝）。同步只走官方安装命令。
#[tauri::command]
async fn sync_claude_env_plugins(
    id: String,
) -> Result<claude_plugins::ClaudeEnvPluginSyncResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_plugins::sync_plugins_for_env(id))
        .await
        .map_err(|e| format!("同步 Claude 环境插件任务失败: {e}"))?
}

/// 远端拉取模型列表。仅服务于"临时配置"路径：Claude 环境 / Codex 环境 / OpenCode 配置、
/// Pi 配置页在用户不关联供应商库、手填 baseUrl + apiKey 时调用。
/// **不**适用于"已配置供应商"——后者以 `custom_models_json` 为唯一来源。
#[tauri::command]
async fn fetch_claude_env_remote_models(
    base_url: String,
    api_key: Option<String>,
) -> Result<claude_env::ClaudeEnvRemoteModelsResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::fetch_remote_models(base_url, api_key))
        .await
        .map_err(|e| format!("拉取远端模型任务失败: {e}"))?
}

/* ===== Agent 通用模型配置（OpenCode / Pi / Oh-My-Pi）===== */

#[tauri::command]
async fn get_agent_model_config(
    agent: String,
) -> Result<opencode_config::AgentModelConfigView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        provider_sync::get_agent(agent_model_config::ModelConfigAgent::parse(&agent)?)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_agent_model_defaults(
    agent: String,
    payload: opencode_config::SetDefaultsPayload,
) -> Result<opencode_config::AgentActionResult, String> {
    // 文件写入与锁等待放阻塞线程池，避免占住异步 worker（MiniMax 写入前最多等 500ms 锁）。
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        use agent_model_config::ModelConfigAgent;
        match ModelConfigAgent::parse(&agent)? {
            ModelConfigAgent::Opencode => opencode_config::set_defaults(payload),
            ModelConfigAgent::MinimaxCode => minimax_model_config::set_defaults(payload),
            a => pi_model_config::set_defaults(a, payload),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn upsert_agent_provider(
    app: tauri::AppHandle,
    agent: String,
    payload: opencode_config::UpsertProviderPayload,
    source_id: Option<String>,
) -> Result<opencode_config::AgentActionResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        provider_sync::save_agent_provider(
            agent_model_config::ModelConfigAgent::parse(&agent)?,
            payload,
            source_id,
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(result)
}

#[tauri::command]
async fn delete_agent_provider(
    agent: String,
    provider_id: String,
    delete_auth: bool,
) -> Result<opencode_config::AgentActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        use agent_model_config::ModelConfigAgent;
        let target = provider_id.clone();
        let result = match ModelConfigAgent::parse(&agent)? {
            ModelConfigAgent::Opencode => {
                opencode_config::delete_provider(provider_id, delete_auth)
            }
            ModelConfigAgent::MinimaxCode => {
                minimax_model_config::delete_provider(provider_id, delete_auth)
            }
            a => pi_model_config::delete_provider(a, provider_id, delete_auth),
        }?;
        db::clear_agent_target_binding(&agent, &target)?;
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn upsert_agent_model(
    agent: String,
    payload: opencode_config::UpsertModelPayload,
) -> Result<opencode_config::AgentActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        if db::agent_target_source(&agent, &payload.provider_id)?.is_some() {
            let view =
                provider_sync::get_agent(agent_model_config::ModelConfigAgent::parse(&agent)?)?;
            let exists = view
                .providers
                .iter()
                .find(|p| p.id == payload.provider_id)
                .map(|p| p.models.iter().any(|m| m.id == payload.id))
                .unwrap_or(false);
            if payload
                .extra_options
                .as_ref()
                .is_some_and(|options| options.contains_key("id"))
            {
                return Err("绑定模型的额外参数不能覆盖模型 ID".into());
            }
            if !exists
                || payload
                    .previous_id
                    .as_ref()
                    .is_some_and(|id| id != &payload.id)
            {
                return Err("绑定模型列表由供应商维护，不能单独新增或重命名模型".into());
            }
        }
        use agent_model_config::ModelConfigAgent;
        match ModelConfigAgent::parse(&agent)? {
            ModelConfigAgent::Opencode => opencode_config::upsert_model(payload),
            ModelConfigAgent::MinimaxCode => minimax_model_config::upsert_model(payload),
            a => pi_model_config::upsert_model(a, payload),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_agent_model(
    agent: String,
    provider_id: String,
    model_id: String,
) -> Result<opencode_config::AgentActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        if db::agent_target_source(&agent, &provider_id)?.is_some() {
            return Err("绑定模型请在供应商管理中删除".into());
        }
        use agent_model_config::ModelConfigAgent;
        match ModelConfigAgent::parse(&agent)? {
            ModelConfigAgent::Opencode => opencode_config::delete_model(provider_id, model_id),
            ModelConfigAgent::MinimaxCode => {
                minimax_model_config::delete_model(provider_id, model_id)
            }
            a => pi_model_config::delete_model(a, provider_id, model_id),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_agent_provider_secret(agent: String, provider_id: String) -> Result<String, String> {
    use agent_model_config::ModelConfigAgent;
    match ModelConfigAgent::parse(&agent)? {
        ModelConfigAgent::Opencode => opencode_config::get_provider_secret(provider_id),
        ModelConfigAgent::MinimaxCode => minimax_model_config::get_provider_secret(provider_id),
        a => pi_model_config::get_provider_secret(a, provider_id),
    }
}

#[tauri::command]
async fn set_agent_provider_secret(
    agent: String,
    provider_id: String,
    api_key: String,
) -> Result<opencode_config::AgentActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        if db::agent_target_source(&agent, &provider_id)?.is_some() {
            return Err("绑定供应商凭据请在供应商管理中修改".into());
        }
        use agent_model_config::ModelConfigAgent;
        match ModelConfigAgent::parse(&agent)? {
            ModelConfigAgent::Opencode => {
                opencode_config::set_provider_secret(provider_id, api_key)
            }
            ModelConfigAgent::MinimaxCode => {
                minimax_model_config::set_provider_secret(provider_id, api_key)
            }
            a => pi_model_config::set_provider_secret(a, provider_id, api_key),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn fetch_models_dev_catalog(
    force: bool,
) -> Result<opencode_config::ModelsDevCatalog, String> {
    tauri::async_runtime::spawn_blocking(move || opencode_config::fetch_models_dev_catalog(force))
        .await
        .map_err(|e| format!("拉取目录任务失败: {e}"))?
}

#[tauri::command]
async fn probe_models_endpoint(
    base_url: String,
) -> Result<opencode_config::ProbeModelsResult, String> {
    tauri::async_runtime::spawn_blocking(move || opencode_config::probe_models_endpoint(base_url))
        .await
        .map_err(|e| format!("探测任务失败: {e}"))?
}

#[tauri::command]
async fn reveal_agent_model_config(
    agent: String,
) -> Result<opencode_config::AgentActionResult, String> {
    use agent_model_config::ModelConfigAgent;
    match ModelConfigAgent::parse(&agent)? {
        ModelConfigAgent::Opencode => opencode_config::reveal_config(),
        ModelConfigAgent::MinimaxCode => minimax_model_config::reveal_config(),
        a => pi_model_config::reveal_config(a),
    }
}

/// OpenCode 1.x 残留（顶层 `provider` / 旧版 auth.json 密钥）一键迁移到 2.x。
/// Pi 家族没有 1.x → 2.x 的迁移场景，直接拒绝，避免前端误调用时静默改盘。
#[tauri::command]
async fn migrate_agent_model_config(
    agent: String,
) -> Result<opencode_config::AgentActionResult, String> {
    let _guard = provider_sync::lock()?;
    use agent_model_config::ModelConfigAgent;
    match ModelConfigAgent::parse(&agent)? {
        ModelConfigAgent::Opencode => opencode_config::migrate_legacy_config(),
        a => Err(format!("{} 不支持 1.x 配置迁移", a.id())),
    }
}

/* ===== Codex multi-env (CODEX_HOME) ===== */

#[tauri::command]
async fn list_codex_environments() -> Result<Vec<codex_env::CodexEnvironment>, String> {
    tauri::async_runtime::spawn_blocking(codex_env::list_environments)
        .await
        .map_err(|e| format!("列出 Codex 环境任务失败: {}", e))?
}

#[tauri::command]
async fn sniff_codex_environments() -> Result<codex_env::CodexEnvSniffResult, String> {
    tauri::async_runtime::spawn_blocking(codex_env::sniff_environments)
        .await
        .map_err(|e| format!("扫描 Codex 环境任务失败: {}", e))?
}

#[tauri::command]
async fn import_codex_environment(
    payload: codex_env::CodexEnvImportPayload,
) -> Result<codex_env::CodexEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::import_environment(payload))
        .await
        .map_err(|e| format!("导入 Codex 环境任务失败: {}", e))?
}

#[tauri::command]
async fn clone_codex_environment(
    payload: codex_env::CodexEnvClonePayload,
) -> Result<codex_env::CodexEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::clone_environment(payload))
        .await
        .map_err(|e| format!("复制 Codex 环境任务失败: {}", e))?
}

#[tauri::command]
async fn upsert_codex_environment(
    payload: codex_env::CodexEnvUpsertPayload,
) -> Result<codex_env::CodexEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::upsert_environment(payload))
        .await
        .map_err(|e| format!("更新 Codex 环境任务失败: {}", e))?
}

#[tauri::command]
async fn delete_codex_environment(
    id: String,
    delete_files: bool,
) -> Result<codex_env::CodexEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::delete_environment(id, delete_files))
        .await
        .map_err(|e| format!("删除 Codex 环境任务失败: {}", e))?
}

#[tauri::command]
async fn install_codex_env_alias(id: String) -> Result<codex_env::CodexEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::install_env_alias(id))
        .await
        .map_err(|e| format!("写入 Codex shell 别名任务失败: {}", e))?
}

#[tauri::command]
async fn remove_codex_env_alias(id: String) -> Result<codex_env::CodexEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::remove_env_alias(id))
        .await
        .map_err(|e| format!("移除 Codex shell 别名任务失败: {}", e))?
}

#[tauri::command]
async fn remove_all_codex_env_aliases() -> Result<codex_env::CodexEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(codex_env::remove_all_aliases)
        .await
        .map_err(|e| format!("清除 Codex shell 别名任务失败: {}", e))?
}

#[tauri::command]
async fn get_codex_env_shell_status() -> Result<codex_env::CodexEnvShellStatus, String> {
    tauri::async_runtime::spawn_blocking(codex_env::get_shell_status)
        .await
        .map_err(|e| format!("读取 Codex shell 状态任务失败: {}", e))?
}

#[tauri::command]
async fn reveal_codex_env_dir(id: String) -> Result<codex_env::CodexEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::reveal_dir(id))
        .await
        .map_err(|e| format!("打开 Codex 目录任务失败: {}", e))?
}

#[tauri::command]
async fn open_codex_env_config(id: String) -> Result<codex_env::CodexEnvActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::open_config(id))
        .await
        .map_err(|e| format!("打开 Codex 配置文件任务失败: {}", e))?
}

#[tauri::command]
async fn get_codex_env_secret(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::get_env_secret(id))
        .await
        .map_err(|e| format!("读取 Codex 环境密钥任务失败: {}", e))?
}

#[tauri::command]
async fn sync_codex_env_mcp(id: String) -> Result<codex_env::CodexEnvMcpSyncResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::sync_mcp_to_environment(id))
        .await
        .map_err(|e| format!("同步 Codex MCP 任务失败: {}", e))?
}

#[tauri::command]
async fn sync_codex_env_skills(id: String) -> Result<codex_env::CodexEnvSkillsSyncResult, String> {
    tauri::async_runtime::spawn_blocking(move || codex_env::sync_skills_to_environment(id))
        .await
        .map_err(|e| format!("同步 Codex skills 任务失败: {e}"))?
}

#[tauri::command]
async fn sync_all_codex_env_mcp() -> Result<codex_env::CodexEnvMcpSyncResult, String> {
    tauri::async_runtime::spawn_blocking(codex_env::sync_mcp_to_all_environments)
        .await
        .map_err(|e| format!("批量同步 Codex MCP 任务失败: {}", e))?
}

/// 远端拉取模型列表（Codex 环境专用变体；走 OpenAI 兼容路径）。
#[tauri::command]
async fn fetch_codex_env_remote_models(
    base_url: String,
    api_key: Option<String>,
) -> Result<claude_env::ClaudeEnvRemoteModelsResult, String> {
    tauri::async_runtime::spawn_blocking(move || claude_env::fetch_remote_models(base_url, api_key))
        .await
        .map_err(|e| format!("拉取 Codex 远端模型任务失败: {e}"))?
}

/* ===== AI providers (上游模型供应商库) ===== */

#[tauri::command]
async fn list_ai_providers() -> Result<Vec<ai_provider::AiProvider>, String> {
    tauri::async_runtime::spawn_blocking(ai_provider::list_providers)
        .await
        .map_err(|e| format!("列出供应商任务失败: {e}"))?
}

#[tauri::command]
async fn upsert_ai_provider(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    payload: ai_provider::AiProviderUpsertPayload,
) -> Result<ai_provider::AiProviderActionResult, String> {
    let mut result =
        tauri::async_runtime::spawn_blocking(move || ai_provider::upsert_provider(payload))
            .await
            .map_err(|e| format!("保存供应商任务失败: {e}"))??;
    if let Err(error) = refresh_sources(&state).await {
        result
            .message
            .push_str(&format!("；来源已保存，但路由刷新或关联同步失败：{error}"));
        result.sync_results.push(provider_sync::SyncResult {
            target: "路由聚合".into(),
            ok: false,
            message: error,
        });
    }
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(result)
}

#[tauri::command]
async fn delete_ai_provider(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    id: String,
    confirmed: Option<bool>,
) -> Result<ai_provider::AiProviderActionResult, String> {
    if confirmed != Some(true) {
        return Err("请确认删除供应商及关联配置".into());
    }
    let mut result = tauri::async_runtime::spawn_blocking(move || ai_provider::delete_provider(id))
        .await
        .map_err(|e| format!("删除供应商任务失败: {e}"))??;
    if let Err(error) = refresh_sources(&state).await {
        result
            .message
            .push_str(&format!("；来源已保存，但路由刷新或关联同步失败：{error}"));
        result.sync_results.push(provider_sync::SyncResult {
            target: "路由聚合".into(),
            ok: false,
            message: error,
        });
    }
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(result)
}

#[tauri::command]
async fn get_ai_provider_secret(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || ai_provider::get_provider_secret(id))
        .await
        .map_err(|e| format!("读取供应商密钥任务失败: {e}"))?
}

#[tauri::command]
async fn get_ai_provider_secrets(id: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || ai_provider::get_provider_secrets(id))
        .await
        .map_err(|e| format!("读取供应商密钥任务失败: {e}"))?
}

#[tauri::command]
async fn reorder_ai_providers(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    ids: Vec<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || ai_provider::reorder_providers(ids))
        .await
        .map_err(|e| format!("供应商排序任务失败: {e}"))??;
    refresh_sources(&state).await?;
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(())
}

async fn refresh_sources(state: &route_aggregation::RouteAggregationState) -> Result<(), String> {
    for group in route_aggregation::RouteGroup::ALL {
        state.provider_router.refresh_pool_fast(group).await?;
    }
    tauri::async_runtime::spawn_blocking(|| {
        let _guard = provider_sync::lock()?;
        db::mark_provider_sync(provider_sync::ROUTE_ID, false)?;
        provider_sync::run_pending()
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(())
}
#[tauri::command]
async fn get_provider_source_models(
    source_id: String,
    protocol: String,
) -> Result<provider_sync::SourceView, String> {
    provider_sync::source_view(&source_id, &protocol)
}
#[tauri::command]
async fn get_provider_delete_impact(id: String) -> Result<Vec<String>, String> {
    provider_sync::impact(&id)
}
#[tauri::command]
async fn get_paused_provider_bindings() -> Result<Vec<db::PausedProviderBinding>, String> {
    db::paused_provider_bindings()
}
#[tauri::command]
async fn get_provider_sync_status() -> Result<Vec<provider_sync::SyncResult>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let _guard = provider_sync::lock()?;
        provider_sync::reconcile_agent_bindings()?;
        let _ = provider_sync::migrate_bindings();
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut results: Vec<provider_sync::SyncResult> = db::provider_sync_states()?
        .into_iter()
        .filter(|(_, _, pending, _)| *pending)
        .map(|(target, deleting, _, message)| provider_sync::SyncResult {
            target,
            ok: false,
            message: if message.is_empty() {
                if deleting {
                    "等待清理关联配置".into()
                } else {
                    "等待同步".into()
                }
            } else {
                message
            },
        })
        .collect();
    let migration_error = db::binding_migration_error()?;
    for (target, message) in db::target_migration_errors()? {
        results.push(provider_sync::SyncResult {
            target: format!("旧配置绑定迁移/{target}"),
            ok: false,
            message,
        });
    }
    if !migration_error.is_empty() {
        results.push(provider_sync::SyncResult {
            target: "旧配置绑定迁移".into(),
            ok: false,
            message: migration_error,
        });
    }
    for (target, path, message) in db::failed_sync_files()? {
        results.push(provider_sync::SyncResult {
            target: format!("{target}：{path}"),
            ok: false,
            message,
        });
    }
    Ok(results)
}
#[tauri::command]
async fn retry_provider_sync() -> Result<Vec<provider_sync::SyncResult>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let _guard = provider_sync::lock()?;
        db::resume_provider_bindings()?;
        let _ = provider_sync::migrate_bindings();
        for (id, deleting, pending, _) in db::provider_sync_states()? {
            if pending {
                db::mark_provider_sync(&id, deleting)?;
            }
        }
        let mut results = provider_sync::run_pending()?;
        for paused in db::paused_provider_bindings()? {
            let target = format!("{}/{}", paused.agent, paused.target);
            if !results.iter().any(|r| r.target == target && !r.ok) {
                results.push(provider_sync::SyncResult {
                    target,
                    ok: false,
                    message: paused.message,
                });
            }
        }
        for (target, message) in db::target_migration_errors()? {
            results.push(provider_sync::SyncResult {
                target: format!("旧配置绑定迁移/{target}"),
                ok: false,
                message,
            });
        }
        Ok(results)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn unbind_agent_provider(agent: String, provider_id: String) -> Result<(), String> {
    let _guard = provider_sync::lock()?;
    agent_model_config::ModelConfigAgent::parse(&agent)?;
    let source = db::agent_target_source(&agent, &provider_id)?;
    db::clear_agent_target_binding(&agent, &provider_id)?;
    if let Some(source) = source {
        db::mark_provider_sync(&source, false)?;
        provider_sync::run_source(&source)?;
    }
    Ok(())
}

/* ===== Agent provider bindings (全局供应商 → opencode/pi 绑定) ===== */

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProviderBindingView {
    pub agent_type: String,
    pub agent_provider_id: String,
}

#[tauri::command]
async fn list_agent_provider_bindings(
    ai_provider_id: String,
) -> Result<Vec<AgentProviderBindingView>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let rows = db::load_agent_provider_bindings(&ai_provider_id)?;
        Ok(rows
            .into_iter()
            .map(|r| AgentProviderBindingView {
                agent_type: r.agent_type,
                agent_provider_id: r.agent_provider_id,
            })
            .collect::<Vec<_>>())
    })
    .await
    .map_err(|e| format!("读取绑定列表任务失败: {e}"))?
}

#[tauri::command]
async fn add_agent_provider_binding(
    ai_provider_id: String,
    agent_type: String,
    agent_provider_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        let agent = agent_model_config::ModelConfigAgent::parse(&agent_type)?;
        let view = provider_sync::get_agent(agent)?;
        let target = view
            .providers
            .iter()
            .find(|p| p.id == agent_provider_id)
            .ok_or("Agent 供应商不存在")?;
        provider_sync::resolve(
            &ai_provider_id,
            provider_sync::protocol(target.api.as_deref())?,
            false,
        )?;
        db::upsert_agent_provider_binding(&ai_provider_id, &agent_type, &agent_provider_id)?;
        db::mark_provider_sync(&ai_provider_id, false)?;
        provider_sync::run_source(&ai_provider_id)?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("添加绑定任务失败: {e}"))??;
    Ok(())
}

#[tauri::command]
async fn remove_agent_provider_binding(
    ai_provider_id: String,
    agent_type: String,
    agent_provider_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = provider_sync::lock()?;
        db::delete_agent_provider_binding(&ai_provider_id, &agent_type, &agent_provider_id)?;
        db::mark_binding_migrated(&format!("agent:{agent_type}:{agent_provider_id}"))
    })
    .await
    .map_err(|e| format!("删除绑定任务失败: {e}"))??;
    Ok(())
}

/* ===== Route aggregation (local proxy server) ===== */

#[tauri::command]
async fn get_route_aggregation_status(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<route_aggregation::RouteAggregationStatus, String> {
    // Refresh pools so newly added/toggled providers show up without restart.
    for group in route_aggregation::RouteGroup::ALL {
        state.provider_router.refresh_pool_fast(group).await?;
    }
    Ok(state.get_status().await)
}

#[tauri::command]
async fn get_route_aggregation_config(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<route_aggregation::RouteAggregationConfig, String> {
    Ok(state.config.read().await.clone())
}

#[tauri::command]
async fn update_route_aggregation_config(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    config: route_aggregation::RouteAggregationConfig,
) -> Result<route_aggregation::RouteAggregationStatus, String> {
    let _lifecycle = state.lifecycle.lock().await;
    let config = route_aggregation::config::normalize_config(config)?;
    route_aggregation::config::save_config(&config)?;

    state.apply_runtime_config(config).await?;

    // Refresh provider pools for both API formats
    for group in route_aggregation::RouteGroup::ALL {
        state.provider_router.refresh_pool_fast(group).await?;
    }

    refresh_sources(&state).await?;
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(state.get_status().await)
}

#[tauri::command]
async fn start_route_aggregation(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<route_aggregation::RouteAggregationStatus, String> {
    let _lifecycle = state.lifecycle.lock().await;
    if state.server.read().await.is_some() {
        return Ok(state.get_status().await);
    }
    // Refresh provider pools for both API formats
    for group in route_aggregation::RouteGroup::ALL {
        state.provider_router.refresh_pool_fast(group).await?;
    }

    let server = route_aggregation::server::RouteAggregationServer::start(
        state.config.clone(),
        state.provider_router.clone(),
        state.log_store.clone(),
    )
    .await?;
    *state.server.write().await = Some(std::sync::Arc::new(server));

    // Remember that the server was running, so it auto-starts next launch.
    {
        let mut config = state.config.write().await;
        config.auto_start = true;
        route_aggregation::config::save_config(&config)?;
    }

    Ok(state.get_status().await)
}

#[tauri::command]
async fn stop_route_aggregation(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<(), String> {
    let _lifecycle = state.lifecycle.lock().await;
    let previous = state.server.write().await.take();
    if let Some(server) = previous {
        server.stop().await;
    }
    let mut config = state.config.write().await;
    config.auto_start = false;
    route_aggregation::config::save_config(&config)?;
    Ok(())
}

#[tauri::command]
async fn toggle_provider_route(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    provider_id: String,
    enabled: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        db::upsert_provider_route_toggle(&provider_id, enabled, 0)
    })
    .await
    .map_err(|e| format!("切换供应商路由开关任务失败: {e}"))??;
    // Refresh in-memory provider pools so status reflects the new toggle state
    for group in route_aggregation::RouteGroup::ALL {
        state.provider_router.refresh_pool_fast(group).await?;
    }
    refresh_sources(&state).await?;
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(())
}

#[tauri::command]
async fn reset_circuit_breaker(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    provider_id: String,
) -> Result<(), String> {
    for group in route_aggregation::RouteGroup::ALL {
        state
            .provider_router
            .reset_breaker(&provider_id, group)
            .await;
    }
    Ok(())
}

/// Add a new endpoint API key (generated, appended and persisted).
/// Returns the newly generated key.
#[tauri::command]
async fn add_route_aggregation_api_key(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<String, String> {
    let _lifecycle = state.lifecycle.lock().await;
    let api_key = route_aggregation::config::generate_api_key();
    let mut config = state.config.write().await;
    config.api_keys.push(api_key.clone());
    route_aggregation::config::save_config(&config)?;
    Ok(api_key)
}

/// Delete an endpoint API key by index.
/// The primary key (index 0) cannot be deleted — only regenerated.
#[tauri::command]
async fn delete_route_aggregation_api_key(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    index: usize,
) -> Result<(), String> {
    let _lifecycle = state.lifecycle.lock().await;
    let mut config = state.config.write().await;
    if index == 0 {
        return Err("主 API Key 不能删除，只能重新生成".to_string());
    }
    if index >= config.api_keys.len() {
        return Err(format!("无效的 API Key 索引: {}", index));
    }
    config.api_keys.remove(index);
    route_aggregation::config::save_config(&config)?;
    Ok(())
}

/// Regenerate the endpoint API key at the given index.
/// Returns the newly generated key.
#[tauri::command]
async fn regenerate_route_aggregation_api_key(
    app: tauri::AppHandle,
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    index: usize,
) -> Result<String, String> {
    let _lifecycle = state.lifecycle.lock().await;
    let api_key = route_aggregation::config::generate_api_key();
    let mut config = state.config.write().await;
    if index >= config.api_keys.len() {
        return Err(format!("无效的 API Key 索引: {}", index));
    }
    config.api_keys[index] = api_key.clone();
    route_aggregation::config::save_config(&config)?;
    drop(config);
    refresh_sources(&state).await?;
    {
        use tauri::Emitter;
        let _ = app.emit("provider-sources-changed", ());
    }
    Ok(api_key)
}

/// Snapshot of route aggregation log entries, newest last.
///
/// 返回内存 ring 的全部条目（App 运行期间产生），并回填磁盘当天日志的最近
/// 10 条——App 重启后内存从空开始，列表默认仍能看到当天最新记录。合并按 id
/// 去重（内存行优先，磁盘行只补充内存中不存在的 id），按时间升序返回。
/// 磁盘回填仅取预览（body 64KB 截断），完整内容仍由 `get_route_log_detail`
/// 按需读取。
#[tauri::command]
async fn get_route_aggregation_logs(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<Vec<route_aggregation::LogEntry>, String> {
    let mut entries = state.log_store.snapshot().await;
    if let Some(log_file) = state.log_store.file() {
        let disk_entries = tokio::task::spawn_blocking(move || log_file.read_recent_entries(10))
            .await
            .map_err(|e| format!("读取本地日志失败: {e}"))?;
        for disk in disk_entries {
            if !entries.iter().any(|e| e.id == disk.id) {
                entries.push(disk.to_preview());
            }
        }
        entries.sort_by_key(|e| e.timestamp_ms);
    }
    Ok(entries)
}

/// Clear all in-memory route aggregation log entries.
#[tauri::command]
async fn clear_route_aggregation_logs(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<(), String> {
    state.log_store.clear().await;
    Ok(())
}

/// Read back the full on-disk entry for a log id — the complete request/response
/// body is stored in the daily JSONL file, not in memory. Loading happens on
/// demand (opening a log detail) and the result is never cached: memory is
/// released as soon as the UI closes the detail view.
#[tauri::command]
async fn get_route_log_detail(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
    id: u64,
) -> Result<Option<route_aggregation::log::DiskLogEntry>, String> {
    let log_file = state.log_store.file();
    let Some(log_file) = log_file else {
        return Ok(None);
    };
    let entry = tokio::task::spawn_blocking(move || log_file.read_entry_by_id(id))
        .await
        .map_err(|e| format!("读取日志详情失败: {e}"))?;
    Ok(entry)
}

/// Path of the on-disk route aggregation log file, if a sink was attached
/// during setup. The file is JSONL (one entry per line) and is the durable
/// source of truth — the in-memory ring is just a fast UI window.
#[tauri::command]
fn get_route_aggregation_log_file_path(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Option<String> {
    state
        .log_store
        .file_path()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Reveal the route aggregation log file in the OS file manager (Finder on
/// macOS, Explorer on Windows). Soft-fails if the file hasn't been created
/// yet (e.g. nobody has hit the proxy).
#[tauri::command]
fn reveal_route_aggregation_log_file(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<(), String> {
    let path = state
        .log_store
        .file_path()
        .ok_or_else(|| "本地日志文件未挂载".to_string())?;
    crate::platform::reveal_path(&path)
}

/// Open the route aggregation log file with the system default handler
/// (e.g. the default text editor on macOS / Windows). Soft-fails if the file
/// hasn't been created yet.
#[tauri::command]
fn open_route_aggregation_log_file(
    state: tauri::State<'_, route_aggregation::RouteAggregationState>,
) -> Result<(), String> {
    let path = state
        .log_store
        .file_path()
        .ok_or_else(|| "本地日志文件未挂载".to_string())?;
    crate::platform::open_path(&path)
}

/// App metadata for the About page: version / platform / arch / real config dir.
#[tauri::command]
async fn get_about_info() -> Result<about::AboutInfo, String> {
    tauri::async_runtime::spawn_blocking(about::app_info)
        .await
        .map_err(|e| format!("读取应用信息失败: {e}"))?
}

/// Check the latest GitHub release. HTTP goes through `http_client` so the app
/// network proxy settings apply (the renderer never calls GitHub directly).
#[tauri::command]
async fn check_latest_release() -> Result<about::UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(about::check_latest_release)
        .await
        .map_err(|e| format!("检查更新任务失败: {e}"))?
}

/// Reveal the Octopus config directory in the system file manager
/// (Finder / Explorer / Nautilus). Returns a result DTO so failures reach the UI.
#[tauri::command]
async fn reveal_octopus_config_dir() -> Result<about::AboutActionResult, String> {
    tauri::async_runtime::spawn_blocking(about::reveal_config_dir)
        .await
        .map_err(|e| format!("打开目录任务失败: {e}"))
}

/// Get the effective model list of a provider for the route aggregation UI.
///
/// 来源唯一：`ai_providers.custom_models_json`（用户在供应商编辑页手动配置的
/// 模型列表）。即使该列表为空也**不**再向供应商远端 /v1/models 拉取——配置侧的
/// 自定义列表即为对外暴露的全部模型。
#[tauri::command]
async fn get_route_provider_models(provider_id: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let rows = db::load_ai_provider_rows()?;
        let row = rows
            .iter()
            .find(|r| r.id == provider_id)
            .ok_or_else(|| format!("未找到供应商: {}", provider_id))?;

        // 唯一来源：custom_models_json。alias_id 优先于 model；空列表直接返回空。
        let custom: Vec<ai_provider::CustomModel> =
            serde_json::from_str(&row.custom_models_json).unwrap_or_default();
        Ok(ai_provider::effective_custom_model_ids(custom))
    })
    .await
    .map_err(|e| format!("获取供应商模型列表任务失败: {e}"))?
}

/// Get the aggregated model list of the route aggregation virtual provider.
///
/// 路由聚合作为特殊供应商，其对外模型列表 = 所有已勾选（启用）供应商的
/// `custom_models_json` 有效模型 ID 的去重并集，与 `GET /v1/models` 暴露的
/// 列表完全一致。唯一来源仍是供应商编辑页的自定义列表，**不**向远端拉取。
#[tauri::command]
async fn get_route_aggregation_models(protocol: Option<String>) -> Result<Vec<String>, String> {
    if let Some(api) = protocol {
        return Ok(
            provider_sync::resolve(provider_sync::ROUTE_ID, &api, false)?
                .models
                .into_iter()
                .map(|m| m.id)
                .collect(),
        );
    }
    let toggles = db::load_provider_route_toggles()?;
    let mut ids = Vec::new();
    for row in db::load_ai_provider_rows()? {
        if toggles
            .iter()
            .any(|t| t.provider_id == row.id && !t.enabled)
        {
            continue;
        }
        let custom: Vec<ai_provider::CustomModel> =
            serde_json::from_str(&row.custom_models_json)
                .map_err(|_| "供应商模型列表格式无效".to_string())?;
        for id in ai_provider::effective_custom_model_ids(custom) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    Ok(ids)
}

#[tauri::command]
async fn pick_project_folder() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        platform::pick_folder("选择项目目录")
            .map(|opt| opt.map(|pb| pb.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("选择目录任务失败: {e}"))?
}

/// 手动添加 Agent 弹窗：选择 CLI 可执行文件或 App（.app 包）。
#[tauri::command]
async fn pick_agent_cli_path() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        platform::pick_file("选择 CLI 可执行文件或 App")
            .map(|opt| opt.map(|pb| pb.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("选择 CLI/App 路径任务失败: {e}"))?
}

/// 手动添加 Agent 弹窗：选择配置目录。
#[tauri::command]
async fn pick_agent_config_dir() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        platform::pick_folder("选择配置目录")
            .map(|opt| opt.map(|pb| pb.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("选择配置目录任务失败: {e}"))?
}

#[tauri::command]
async fn check_project_config_exists(
    target_dir: String,
    selected_agents: Vec<project_config::AgentConfigRequest>,
    mode: project_config::InitMode,
    skill_ids: Vec<String>,
    skills_global: Option<bool>,
) -> Result<project_config::CheckResult, String> {
    let skills_global = skills_global.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        project_config::check_project_config_exists(
            &target_dir,
            &selected_agents,
            &mode,
            &skill_ids,
            skills_global,
        )
    })
    .await
    .map_err(|e| format!("检查项目配置任务失败: {e}"))?
}

#[tauri::command]
async fn init_project_config(
    target_dir: String,
    selected_agents: Vec<project_config::AgentConfigRequest>,
    mode: project_config::InitMode,
    overwrite: bool,
    mcp_servers: Vec<mcp_config::McpDraft>,
    skill_ids: Vec<String>,
    skill_mode: Option<String>,
    skills_global: Option<bool>,
) -> Result<project_config::InitResult, String> {
    let skills_global = skills_global.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        project_config::init_project_config(
            &target_dir,
            &selected_agents,
            &mode,
            overwrite,
            &mcp_servers,
            &skill_ids,
            skills::SkillInstallMode::from_wire(skill_mode.as_deref()),
            skills_global,
        )
    })
    .await
    .map_err(|e| format!("初始化项目配置任务失败: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
// ── 原生窗口外观 helper（macOS traffic lights / Windows 标题栏） ──────────

/// Set the Windows title bar immersive dark mode via DWM:
/// Some(true) → 深色标题栏；Some(false) → 浅色；None → -1 跟随系统
/// （DWM 随系统主题切换自动更新）。页面 CSS 由 WebView2 跟随系统渲染，
/// 不受此调用影响。
#[cfg(target_os = "windows")]
fn set_windows_titlebar_appearance(app: &tauri::AppHandle, mode: Option<bool>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tauri::Manager;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

    if let Some(window) = app.get_webview_window("main") {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        // 0 = 浅色标题栏，1 = 深色标题栏，-1 = 跟随系统。
        let value: i32 = match mode {
            Some(true) => 1,
            Some(false) => 0,
            None => -1,
        };
        unsafe {
            let _ = DwmSetWindowAttribute(
                win32.hwnd.get() as *mut std::ffi::c_void,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &value as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

/// Set the NSWindow's appearance: Some(true) → DarkAqua，Some(false) → Aqua，
/// None → setAppearance:nil（跟随系统，WKWebView 的 prefers-color-scheme
/// 随之恢复跟随系统）。
/// This controls how macOS renders inactive traffic lights:
/// – DarkAqua → medium gray circles when window loses focus
/// – Aqua     → light gray circles when window loses focus
///
/// All objc calls are dispatched to the main thread via run_on_main_thread,
/// because macOS UI APIs are not safe to call from a tokio worker thread.
#[cfg(target_os = "macos")]
fn set_ns_window_appearance(app: &tauri::AppHandle, mode: Option<bool>) {
    use tauri::Manager;
    let app = app.clone();
    // run_on_main_thread borrows `app` (&self), so the closure must capture
    // a separate clone to avoid "cannot move out of borrowed" error.
    let handler = app.clone();
    let _ = app.run_on_main_thread(move || {
        use objc::{class, msg_send, sel, sel_impl};
        if let Some(window) = handler.get_webview_window("main") {
            if let Ok(ns_window_ptr) = window.ns_window() {
                unsafe {
                    let ns_window = ns_window_ptr as *mut objc::runtime::Object;
                    let _: () = match mode {
                        Some(dark) => {
                            let name: &[u8] = if dark {
                                b"NSAppearanceNameDarkAqua\0"
                            } else {
                                b"NSAppearanceNameAqua\0"
                            };
                            let ns_name: *mut objc::runtime::Object = msg_send![
                                class!(NSString),
                                stringWithUTF8String: name.as_ptr() as *const i8
                            ];
                            let appearance: *mut objc::runtime::Object = msg_send![
                                class!(NSAppearance),
                                appearanceNamed: ns_name
                            ];
                            msg_send![ns_window, setAppearance: appearance]
                        }
                        None => {
                            let nil_appearance: *mut objc::runtime::Object = std::ptr::null_mut();
                            msg_send![ns_window, setAppearance: nil_appearance]
                        }
                    };
                }
            }
        }
    });
}

// ── Menu bar tray icon ────────────────────────────────────────────────────
// 菜单栏托盘图标（macOS 菜单栏 / Windows 托盘）。关闭窗口时隐藏到托盘保持后台
// 运行，通过托盘菜单「打开窗口」恢复，「退出应用」才真正退出。

/// Tray icon id（同时用于判断「关闭即隐藏」是否可用）。
const TRAY_ID: &str = "main";

/// Create the menu bar tray icon with "打开窗口" / "退出应用" actions.
/// Best-effort: a failure is logged and the app continues without a tray.
fn setup_tray(app: &tauri::AppHandle) {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    let result = (|| -> tauri::Result<()> {
        let open = MenuItem::with_id(app, "tray-open", "打开窗口", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "tray-quit", "退出应用", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&open, &quit])?;

        // 单色模板图标（黑色 + alpha）：macOS 会根据菜单栏深浅自动反色，
        // Windows 上按原样显示为黑色轮廓。
        let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;

        TrayIconBuilder::with_id(TRAY_ID)
            .icon(icon)
            .icon_as_template(true)
            .tooltip("Octopus")
            .menu(&menu)
            .show_menu_on_left_click(true)
            .build(app)?;
        Ok(())
    })();

    if let Err(err) = result {
        eprintln!("[octopus] failed to create tray icon: {err}");
    }
}

/// Show and focus the main window (used by the tray menu and Dock reopen).
fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    use tauri::Manager;
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            sniff_agents,
            get_cached_agents,
            list_shared_skills_agents,
            get_agent_config_stats,
            get_agent_detail,
            add_agent_manual,
            agent_open_targets,
            reveal_agent_config_dir,
            open_agent_config_file,
            read_agent_prompt,
            write_agent_prompt,
            migrate_antigravity_prompt,
            apply_mcp_to_agents,
            remove_mcp_from_agents,
            sniff_mcp_servers,
            get_mcp_servers,
            save_mcp_servers,
            delete_mcp_server,
            test_mcp_connection,
            get_app_config,
            set_theme,
            set_window_appearance,
            set_text_size,
            get_network_settings,
            update_network_settings,
            get_webdav_connections,
            upsert_webdav_connection,
            delete_webdav_connection,
            test_webdav_connection,
            test_webdav_connection_draft,
            list_backup_units,
            get_backup_settings,
            update_backup_settings,
            run_backup_upload,
            list_remote_backups,
            restore_remote_backup,
            get_auto_backup_settings,
            update_auto_backup_settings,
            set_backup_passphrase,
            get_auto_backup_status,
            run_auto_backup_now,
            list_skills,
            sniff_skills,
            preview_sniff_skills,
            import_sniffed_skills,
            check_skill_updates,
            scan_skill_repo_changes,
            import_repo_candidates,
            add_skill_local,
            pick_and_add_skill_local,
            pick_skill_folder_path,
            check_skill_local_duplicate,
            add_skill_github,
            add_skill_gitcode,
            update_skill,
            update_skills_batch,
            check_export_duplicates,
            export_skills_to_dir,
            open_external_url,
            delete_skill,
            apply_skill_to_agents,
            batch_delete_skills,
            merge_skill_copy_into_shared,
            list_external_shared_skills,
            check_shared_skills_consistency,
            resync_shared_skills,
            import_external_shared_skill,
            batch_apply_skills_to_agents,
            batch_set_skill_tag,
            list_claude_environments,
            sniff_claude_environments,
            import_claude_environment,
            clone_claude_environment,
            upsert_claude_environment,
            delete_claude_environment,
            install_claude_env_alias,
            remove_claude_env_alias,
            remove_all_claude_env_aliases,
            get_claude_env_shell_status,
            reveal_claude_env_dir,
            open_claude_env_settings,
            get_claude_env_secret,
            sync_claude_env_mcp,
            sync_claude_env_skills,
            sync_all_claude_env_mcp,
            get_claude_env_mcp_status,
            list_claude_env_plugins,
            sync_claude_env_plugins,
            fetch_claude_env_remote_models,
            list_codex_environments,
            sniff_codex_environments,
            import_codex_environment,
            clone_codex_environment,
            upsert_codex_environment,
            delete_codex_environment,
            install_codex_env_alias,
            remove_codex_env_alias,
            remove_all_codex_env_aliases,
            get_codex_env_shell_status,
            reveal_codex_env_dir,
            open_codex_env_config,
            get_codex_env_secret,
            sync_codex_env_mcp,
            sync_codex_env_skills,
            sync_all_codex_env_mcp,
            fetch_codex_env_remote_models,
            get_agent_model_config,
            set_agent_model_defaults,
            upsert_agent_provider,
            delete_agent_provider,
            upsert_agent_model,
            delete_agent_model,
            get_agent_provider_secret,
            set_agent_provider_secret,
            fetch_models_dev_catalog,
            probe_models_endpoint,
            reveal_agent_model_config,
            migrate_agent_model_config,
            pick_project_folder,
            pick_agent_cli_path,
            pick_agent_config_dir,
            check_project_config_exists,
            init_project_config,
            list_ai_providers,
            upsert_ai_provider,
            delete_ai_provider,
            get_ai_provider_secret,
            get_ai_provider_secrets,
            reorder_ai_providers,
            get_provider_source_models,
            get_provider_delete_impact,
            retry_provider_sync,
            get_provider_sync_status,
            get_paused_provider_bindings,
            unbind_agent_provider,
            list_agent_provider_bindings,
            add_agent_provider_binding,
            remove_agent_provider_binding,
            get_route_aggregation_status,
            get_route_aggregation_config,
            update_route_aggregation_config,
            start_route_aggregation,
            stop_route_aggregation,
            toggle_provider_route,
            reset_circuit_breaker,
            add_route_aggregation_api_key,
            delete_route_aggregation_api_key,
            regenerate_route_aggregation_api_key,
            get_route_provider_models,
            get_route_aggregation_models,
            get_route_aggregation_logs,
            clear_route_aggregation_logs,
            get_route_log_detail,
            get_route_aggregation_log_file_path,
            reveal_route_aggregation_log_file,
            open_route_aggregation_log_file,
            reveal_octopus_config_dir,
            get_about_info,
            check_latest_release,
        ])
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray-open" => show_main_window(app),
            "tray-quit" => app.exit(0),
            _ => {}
        })
        .on_window_event(|window, event| {
            // 关闭主窗口不退出：只要托盘图标存在就改为隐藏，进程继续在后台运行。
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let tray_exists = window
                    .app_handle()
                    .tray_by_id(&tauri::tray::TrayIconId::new(TRAY_ID))
                    .is_some();
                if tray_exists {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|_app| {
            // 菜单栏托盘图标：打开窗口 / 退出应用；失败仅告警，不影响启动。
            setup_tray(_app.handle());

            // 品牌升级迁移：若旧 .agentbuddy 目录存在而新 .octopus 不存在，先改名。
            // 必须在任何 config / DB 访问之前执行。
            if let Err(err) = platform::migrate_legacy_data_dir() {
                eprintln!("[octopus] failed to migrate data directory: {}", err);
            }

            // Ensure ~/.octopus, skills/, and config.json exist before the UI loads.
            if let Err(err) = config::ensure_app_config() {
                eprintln!("[octopus] failed to ensure app config: {}", err);
            }

            // 版本升级适配清理：读取 config.json 的 version 字段，按升序执行
            // 存量版本与运行版本之间的各版本适配步骤（清理配置与数据库中的
            // 历史下线 agent 残留等），全部成功后把运行版本写回配置。
            if let Err(err) = config::run_startup_config_upgrade() {
                eprintln!("[octopus] failed to run startup config upgrade: {}", err);
            }

            let sync_app = _app.handle().clone();
            std::thread::spawn(move || {
                use tauri::Emitter;
                let mut first = true;
                let mut migration_pending = true;
                loop {
                    let outcome = (|| -> Result<Vec<provider_sync::SyncResult>, String> {
                        let _guard = provider_sync::lock()?;
                        if migration_pending {
                            migration_pending = provider_sync::migrate_bindings().is_err();
                        }
                        if first {
                            // Queue startup reconciliation once; migration errors must not reset retry backoff.
                            for row in db::load_ai_provider_rows()? {
                                db::mark_provider_sync(&row.id, false)?;
                            }
                            db::mark_provider_sync(provider_sync::ROUTE_ID, false)?;
                            first = false;
                        }
                        provider_sync::run_pending()
                    })();
                    match outcome {
                        Ok(items) if !items.is_empty() => {
                            let _ = sync_app.emit("provider-sources-changed", items);
                        }
                        Err(_) => {
                            let _ = sync_app.emit(
                                "provider-sync-error",
                                "供应商配置校验失败，请查看同步状态并重试",
                            );
                        }
                        _ => {}
                    }
                    std::thread::sleep(std::time::Duration::from_secs(30));
                }
            });

            // Models.dev 目录由后端统一维护：启动时优先使用 7 天内的磁盘缓存，
            // 过期或缺失时后台刷新一次，避免各页面首次打开时重复请求。
            tauri::async_runtime::spawn_blocking(|| {
                if let Err(err) = opencode_config::fetch_models_dev_catalog(false) {
                    eprintln!("[octopus] Models.dev catalog refresh failed: {}", err);
                }
            });

            // 清除已从注册表移除的 agent 的历史扫描缓存（save_agents 只 upsert 不删除，
            // 否则 Agent 页会一直展示 kiro / deveco-code 等已下线的 agent）。
            if let Err(err) = db::purge_removed_agents(&["kiro", "deveco-code"]) {
                eprintln!("[octopus] failed to purge removed agents: {}", err);
            }

            // 自动备份调度线程：应用运行期间按 backup.auto 配置周期触发备份，
            // 每 30s tick 热更新设置；未启用时空转。
            backup_schedule::spawn_auto_backup_scheduler(_app.handle().clone());

            // Route aggregation: load config and register global state.
            let mut ra_config = route_aggregation::config::load_config().unwrap_or_default();
            // Auto-generate the primary endpoint API key on first use.
            if ra_config.api_keys.is_empty() {
                ra_config
                    .api_keys
                    .push(route_aggregation::config::generate_api_key());
                let _ = route_aggregation::config::save_config(&ra_config);
            }
            let ra_state = route_aggregation::RouteAggregationState::new(ra_config.clone());
            // Attach an on-disk log file so the user can `tail -f` the route
            // aggregation traffic without depending on the UI. Best-effort:
            // if the app data dir isn't writable we just skip the sink.
            if let Ok(dir) = crate::platform::app_data_dir() {
                let log_path = dir.join("logs").join("route_aggregation.log");
                if let Some(file) = route_aggregation::LogFile::open(&log_path) {
                    eprintln!("[route-aggregation] logging to {}", file.path().display());
                    ra_state.log_store.attach_file(file);
                }
            }
            _app.manage(ra_state);

            // Auto-start server if it was running when the app last exited.
            if ra_config.auto_start {
                let app_handle = _app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<route_aggregation::RouteAggregationState>();
                    let _lifecycle = state.lifecycle.lock().await;
                    if state.server.read().await.is_some() || !state.config.read().await.auto_start
                    {
                        return;
                    }
                    let config = state.config.read().await.clone();
                    // Port pre-check
                    let test_addr = format!("{}:{}", config.listen_address, config.listen_port);
                    if std::net::TcpListener::bind(&test_addr).is_err() {
                        eprintln!(
                            "[route-aggregation] port {} in use, skipping auto-start",
                            config.listen_port
                        );
                        return;
                    }
                    // Refresh pools for both API formats
                    for group in route_aggregation::RouteGroup::ALL {
                        let _ = state.provider_router.refresh_pool_fast(group).await;
                    }
                    match route_aggregation::server::RouteAggregationServer::start(
                        state.config.clone(),
                        state.provider_router.clone(),
                        state.log_store.clone(),
                    )
                    .await
                    {
                        Ok(server) => {
                            *state.server.write().await = Some(std::sync::Arc::new(server));
                            eprintln!("[route-aggregation] auto-started successfully");
                        }
                        Err(e) => {
                            eprintln!("[route-aggregation] auto-start failed: {}", e);
                        }
                    }
                });
            }

            // macOS: fix inactive traffic lights rendering as black instead of gray
            // when using Overlay titleBarStyle. Three things are needed:
            // 1. setOpaque:NO — lets the system composite the title bar correctly
            //    when titlebarAppearsTransparent is true
            // 2. setBackgroundColor: — gives the system a baseline color
            // 3. setAppearance: — set initial appearance from saved theme so
            //    inactive traffic lights use the correct shade (gray for dark
            //    themes, light-gray for light themes). Frontend will call
            //    set_window_appearance to keep it in sync on theme change.
            #[cfg(target_os = "macos")]
            {
                use objc::{class, msg_send, sel, sel_impl};
                use tauri::Manager;
                if let Some(window) = _app.get_webview_window("main") {
                    if let Ok(ns_window_ptr) = window.ns_window() {
                        unsafe {
                            let ns_window = ns_window_ptr as *mut objc::runtime::Object;

                            // 1. setOpaque:NO
                            let _: () = msg_send![ns_window, setOpaque: false];

                            // 2. setBackgroundColor: dark gray (#2C2C2C)
                            let bg_color: *mut objc::runtime::Object = msg_send![
                                class!(NSColor),
                                colorWithCalibratedRed: 0.17f64
                                green: 0.17f64
                                blue: 0.17f64
                                alpha: 1.0f64
                            ];
                            let _: () = msg_send![
                                ns_window,
                                setBackgroundColor: bg_color
                            ];
                        }
                    }

                    // 3. setAppearance based on saved theme (dispatched to main thread).
                    //    system 模式不强制：NSWindow 默认跟随系统外观；仅 light/dark 显式指定。
                    let theme = config::load_app_config()
                        .map(|c| c.theme)
                        .unwrap_or_else(|_| "system".to_string());
                    if theme == "dark" || theme == "light" {
                        let app_handle = _app.handle().clone();
                        set_ns_window_appearance(&app_handle, Some(theme == "dark"));
                    }
                }
            }

            // Windows：按已保存主题设置标题栏沉浸式深色；system 不强制（DWM 跟随系统）。
            #[cfg(target_os = "windows")]
            {
                let theme = config::load_app_config()
                    .map(|c| c.theme)
                    .unwrap_or_else(|_| "system".to_string());
                if theme == "dark" || theme == "light" {
                    set_windows_titlebar_appearance(_app.handle(), Some(theme == "dark"));
                }
            }

            // 文字大小：启动时按已保存的 textSize 应用 webview 页面缩放。
            // 兜底默认与 config.rs 的 default_text_size()（100）保持一致，
            // 避免 load 失败时前端按 100 反算而窗口仍停在 100%。
            let text_size = config::load_app_config()
                .map(|c| c.text_size)
                .unwrap_or(100);
            if text_size != 100 {
                apply_zoom(_app.handle(), text_size);
            }

            // DevTools only in debug builds; Manager is only needed here.
            #[cfg(debug_assertions)]
            {
                if let Some(window) = _app.get_webview_window("main") {
                    window.open_devtools();
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // macOS：点击 Dock 图标时恢复被隐藏的主窗口（关闭窗口驻留菜单栏的配套行为）。
    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        {
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main_window(app_handle);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (app_handle, event);
        }
    });
}
