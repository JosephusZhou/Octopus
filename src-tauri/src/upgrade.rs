//! 启动时的配置升级：按版本顺序执行各版本的适配清理工作。
//!
//! `config::run_startup_config_upgrade` 持有 config.json 锁并驱动本模块：
//! 读取存量配置版本，与当前运行版本比较后，**按升序**执行所有高于存量版本、
//! 且不高于运行版本的适配步骤（见 `upgrade_steps` 注册表）；全部步骤成功后才
//! 把运行版本号写回 `config.json`。
//!
//! 基石版本为 `BASELINE_VERSION`（0.2.1）：该版本本身没有此适配机制，适配步骤
//! 从它之后的版本开始登记。**当前登记的适配版本为 0.3.0**（首个携带适配工作的
//! 发布版本）。用户跨多个版本升级时，所有介于存量版本与运行版本之间的登记
//! 步骤会按升序补齐执行（例如存量 0.2.1 → 运行 0.3.0，执行 0.3.0 的适配工作；
//! 存量 0.2.1 → 运行 0.4.0 时若无 0.3.x~0.4.x 登记版本，则无需执行任何适配）。

use serde_json::Value;
use std::fs;

/// 引入版本升级适配机制的基石版本：该版本本身没有此功能，
/// 登记在它之后的适配步骤才会上场。
pub const BASELINE_VERSION: &str = "0.2.1";

/// 单个版本的适配升级步骤。
pub struct UpgradeStep {
    /// 引入本步骤适配工作的 app 版本号（点分语义版本）。
    pub version: &'static str,
    /// 本版本的适配清理逻辑。可同时改写 config.json 根对象与执行外部清理
    /// （数据库、遗留文件）。返回 Err 时整轮升级中止、版本号不推进，下次启动
    /// 从存量版本重新按序重试（各适配逻辑均为幂等操作，重复执行无害）。
    pub apply: fn(&mut Value) -> Result<(), String>,
}

/// 已从注册表移除、需要在适配升级时从配置与数据库中清掉的 agent 标识。
/// 覆盖：国际版 codebuddy、CodeBuddy CN（codebuddy-cn）。Oh-My-Pi 已重新支持，不再清理。
const REMOVED_AGENT_NAMES: &[&str] = &["codebuddy", "codebuddy-cn"];

/// 判断配置键名是否涉及已下线 agent（大小写不敏感；兼容 camelCase / kebab / snake 写法）。
/// - `codebuddy`：任意位置子串（含 codebuddy-cn / CodeBuddyCN 等变体）
fn is_legacy_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| *c != '-' && *c != '_').collect();
    compact.contains("codebuddy")
}

/// 递归剔除 JSON 对象中键名涉及已下线 agent 的字段，返回移除数量。
/// 只处理对象键名，不动字符串值（避免误伤代理口令等合法内容）。
pub fn scrub_legacy_agent_keys(root: &mut Value) -> usize {
    fn walk(v: &mut Value, removed: &mut usize) {
        let Value::Object(map) = v else {
            return;
        };
        let drop: Vec<String> = map.keys().filter(|k| is_legacy_key(k)).cloned().collect();
        for key in drop {
            if map.remove(&key).is_some() {
                *removed += 1;
            }
        }
        for child in map.values_mut() {
            walk(child, removed);
        }
    }
    let mut removed = 0usize;
    walk(root, &mut removed);
    removed
}

/// 清理数据库中已下线 agent 的残留：agents 缓存行、MCP 关联、供应商绑定。
pub fn clean_legacy_agent_data() -> Result<(), String> {
    let purged = crate::db::purge_removed_agents(REMOVED_AGENT_NAMES)?;
    let scrubbed = crate::db::scrub_mcp_applied_agents(REMOVED_AGENT_NAMES)?;
    let removed_bindings =
        crate::db::delete_agent_provider_bindings_by_agent_type(REMOVED_AGENT_NAMES)?;
    let total = purged + scrubbed + removed_bindings;
    if total > 0 {
        eprintln!(
            "[octopus] 配置升级：清理 {} 条 agent 缓存、{} 条 MCP 关联、{} 条供应商绑定",
            purged, scrubbed, removed_bindings
        );
    }
    Ok(())
}

/// 最佳努力清理遗留 `skills-meta.json`（已迁移进 SQLite）中的相关键。
pub fn scrub_legacy_skills_meta() -> Result<(), String> {
    let path = crate::config::app_dir()?.join("skills-meta.json");
    if !path.exists() {
        return Ok(());
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("读取 skills-meta.json 失败: {e}"))?;
    let mut root: Value =
        serde_json::from_str(&raw).map_err(|e| format!("解析 skills-meta.json 失败: {e}"))?;
    let removed = scrub_legacy_agent_keys(&mut root);
    if removed == 0 {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("序列化 skills-meta.json 失败: {e}"))?;
    fs::write(&path, format!("{text}\n"))
        .map_err(|e| format!("写入 skills-meta.json 失败: {e}"))?;
    eprintln!("[octopus] 配置升级：清理 skills-meta.json 中 {removed} 个相关键");
    Ok(())
}

/* ===== 各版本适配步骤 ===== */

/// 0.3.0：清理已下线 agent（仅 codebuddy 系列）在配置文件与数据库中的残留。
/// Oh-My-Pi 已重新支持，本步骤不再清理其配置键与数据库绑定。
fn migrate_v_0_3_0(root: &mut Value) -> Result<(), String> {
    clean_legacy_agent_data()?;
    scrub_legacy_skills_meta()?;
    let removed = scrub_legacy_agent_keys(root);
    if removed > 0 {
        eprintln!("[octopus] 配置升级：清理 config.json 中 {removed} 个相关键");
    }
    Ok(())
}

/// 0.4.0：品牌升级 AgentBuddy → Octopus。
///
/// - 将 `backup.auto.unit_ids` 中的 `app:agentbuddy*` 替换为 `app:octopus*`
/// - 将 `backup.defaultRemoteDir` 仍为旧默认值 `"AgentBuddy"` 时改为 `"Octopus"`
///
/// 注意：配置目录本身的改名（.agentbuddy → .octopus）在 platform::migrate_legacy_data_dir
/// 中、读取 config.json 之前已完成。本步骤只处理 config.json 内部的品牌字段。
fn migrate_v_0_4_0(root: &mut Value) -> Result<(), String> {
    // 1. 迁移自动备份的 unit_ids
    if let Some(auto) = root
        .get_mut("backup")
        .and_then(|b| b.get_mut("auto"))
        .and_then(|a| a.get_mut("unitIds"))
        .and_then(|u| u.as_array_mut())
    {
        let mut changed = 0usize;
        for id in auto.iter_mut() {
            if let Some(s) = id.as_str() {
                if let Some(rest) = s.strip_prefix("app:agentbuddy") {
                    *id = Value::String(format!("app:octopus{rest}"));
                    changed += 1;
                }
            }
        }
        if changed > 0 {
            eprintln!("[octopus] 配置升级：迁移 {changed} 个备份单元 ID (agentbuddy → octopus)");
        }
    }

    // 2. 迁移默认远端目录名（仅当仍是旧默认值时）
    if let Some(dir) = root
        .get_mut("backup")
        .and_then(|b| b.get_mut("defaultRemoteDir"))
    {
        if dir.as_str() == Some("AgentBuddy") {
            *dir = Value::String("Octopus".to_string());
            eprintln!("[octopus] 配置升级：远端备份目录 AgentBuddy → Octopus");
        }
    }

    Ok(())
}

/// 0.7.2：把修复前落库的点号技能目录（`~/.octopus/skills/.name`）迁移成归一 id。
///
/// 这类目录在读取侧被当作内部条目跳过，导致技能导入后永久不可见（D-015）。
/// 迁移本身幂等：目录已改名、目标已存在或无遗留目录时都不会重复改动。
fn migrate_v_0_7_2(_root: &mut Value) -> Result<(), String> {
    crate::skills::migrate_hidden_skill_dirs()?;
    Ok(())
}

/// 0.7.3：Antigravity 配置目录收窄到官方共享配置目录 `~/.gemini/config`。
///
/// 顺序固定：**先修数据库缓存，再做两件可选的文件搬运**。
///
/// - 修正数据库缓存行里等于 `~/.gemini` 的配置目录：`resolve_config_dir` 优先读缓存，
///   不改写会让已装用户继续看到旧目录、并继续把旧位置的 `AGENTS.md` 当全局提示词。
///   这是功能依赖，失败必须返回 Err（下次启动重试）。
/// - 把旧 CLI 根的技能目录搬到 `~/.gemini/config/skills`
///   （`skills::migrate_antigravity_cli_skills`，幂等、不覆盖）。
/// - 把旧位置 `~/.gemini/AGENTS.md` 的全局提示词合并进 `~/.gemini/config/AGENTS.md` 并删除旧文件
///   （`agent_open::migrate_antigravity_legacy_prompt`，幂等）。
///
/// 后两件是**尽力而为**：坏了只告警，不返回 Err。否则一个可选文件的权限/编码问题
/// 会让版本号永远停在旧值、并连带堵死后续所有版本的适配步骤。
fn migrate_v_0_7_3(_root: &mut Value) -> Result<(), String> {
    let rewritten =
        crate::db::rewrite_agent_config_dir("antigravity", "~/.gemini", "~/.gemini/config")?;
    if rewritten > 0 {
        eprintln!(
            "[octopus] 配置升级：Antigravity 缓存配置目录改写为 ~/.gemini/config（{rewritten} 条）"
        );
    }

    match crate::skills::migrate_antigravity_cli_skills() {
        Ok(report) if !report.moved.is_empty() || !report.skipped.is_empty() => eprintln!(
            "[octopus] 配置升级：Antigravity CLI 技能迁移到 ~/.gemini/config/skills（搬 {} 个，跳过 {} 个）",
            report.moved.len(),
            report.skipped.len()
        ),
        Ok(_) => {}
        Err(err) => eprintln!("[octopus] 配置升级：Antigravity CLI 技能迁移未完成，已跳过：{err}"),
    }

    match crate::agent_open::migrate_antigravity_legacy_prompt() {
        Ok(true) => eprintln!(
            "[octopus] 配置升级：Antigravity 旧全局提示词已合并到 ~/.gemini/config/AGENTS.md"
        ),
        Ok(false) => {}
        Err(err) => eprintln!("[octopus] 配置升级：Antigravity 旧提示词迁移未完成，已跳过：{err}"),
    }
    Ok(())
}

/// 适配步骤注册表：**必须按版本升序排列**。
/// 当前登记的适配版本为 0.3.0、0.4.0、0.7.2、0.7.3；新增适配版本时，在末尾追加 `UpgradeStep`
/// 并实现对应的 `migrate_v_*` 函数（版本号必须是真实发布的版本）。
pub fn upgrade_steps() -> &'static [UpgradeStep] {
    let steps: &'static [UpgradeStep] = &[
        UpgradeStep {
            version: "0.3.0",
            apply: migrate_v_0_3_0,
        },
        UpgradeStep {
            version: "0.4.0",
            apply: migrate_v_0_4_0,
        },
        UpgradeStep {
            version: "0.7.2",
            apply: migrate_v_0_7_2,
        },
        UpgradeStep {
            version: "0.7.3",
            apply: migrate_v_0_7_3,
        },
    ];
    // 适配步骤必须登记在基石版本（BASELINE_VERSION）之后；
    // 严格升序由 `steps_start_after_baseline_and_are_ascending` 测试保证。
    debug_assert!(
        crate::config::compare_versions(steps[0].version, BASELINE_VERSION)
            == std::cmp::Ordering::Greater,
        "upgrade steps must be registered after the baseline version"
    );
    steps
}

/// 给定存量配置版本与当前运行版本，返回**需要按升序执行**的适配步骤：
/// 步骤版本严格高于存量版本（存量缺失视为 `0.0.0`），且不高于运行版本。
pub fn pending_steps<'a>(
    stored: Option<&str>,
    running: &str,
    steps: &'a [UpgradeStep],
) -> Vec<&'a UpgradeStep> {
    use std::cmp::Ordering;
    let base = stored.unwrap_or("0.0.0");
    steps
        .iter()
        .filter(|s| {
            crate::config::compare_versions(s.version, base) == Ordering::Greater
                && crate::config::compare_versions(s.version, running) != Ordering::Greater
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scrub_keys_recursively() {
        let mut root = json!({
            "theme": "qoder-light",
            "backup": { "enabled": true },
            "codebuddy": { "anything": 1 },
            "omp": "legacy",
            "nested": {
                "ohMyPi": { "providerId": "x" },
                "keep": { "prompt": "ok" }
            }
        });
        let removed = scrub_legacy_agent_keys(&mut root);
        // 只清理 codebuddy；Oh-My-Pi 已重新支持，其键名必须保留。
        assert_eq!(removed, 1);
        assert!(root.get("codebuddy").is_none());
        assert_eq!(root["omp"], "legacy");
        assert_eq!(
            root["nested"]["ohMyPi"]["providerId"],
            serde_json::json!("x")
        );
        assert_eq!(root["nested"]["keep"]["prompt"], "ok");
        assert_eq!(root["backup"]["enabled"], true);
    }

    #[test]
    fn scrub_ignores_clean_keys() {
        let mut root = json!({
            "theme": "dark",
            "backup": { "auto": { "mode": "interval" } },
            "routeAggregation": { "apiKeys": [] }
        });
        let removed = scrub_legacy_agent_keys(&mut root);
        assert_eq!(removed, 0);
        assert!(root.get("theme").is_some());
    }

    #[test]
    fn version_cmp_detects_older_config() {
        // compare_versions 在 config 模块中定义；此处验证语义一致的等价实现。
        assert!(crate::config::compare_versions("0.2.1", "0.2.1").is_eq());
        assert!(crate::config::compare_versions("0.1.9", "0.2.1").is_lt());
        assert!(crate::config::compare_versions("1.0.0", "0.9.9").is_gt());
        assert!(crate::config::compare_versions("0.2.1", "0.10.0").is_lt());
    }

    #[test]
    fn steps_start_after_baseline_and_are_ascending() {
        use std::cmp::Ordering;
        let steps = upgrade_steps();
        // 当前登记 0.3.0、0.4.0、0.7.2、0.7.3 四个适配版本
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[0].version, "0.3.0");
        assert_eq!(steps[1].version, "0.4.0");
        assert_eq!(steps[2].version, "0.7.2");
        assert_eq!(steps[3].version, "0.7.3");
        // 首个步骤版本必须高于基石版本（0.2.1 之后才引入适配机制）
        assert_eq!(
            crate::config::compare_versions(steps[0].version, BASELINE_VERSION),
            Ordering::Greater
        );
        // 注册表必须严格升序，保证升级按序执行
        for w in steps.windows(2) {
            assert_eq!(
                crate::config::compare_versions(w[0].version, w[1].version),
                Ordering::Less
            );
        }
    }

    /// 端到端验证：0.7.1 的 config 启动后会执行 0.7.2 的点号技能目录迁移。
    #[cfg(not(windows))]
    #[test]
    fn startup_upgrade_runs_hidden_skill_migration() {
        let _guard = crate::config::lock_home_for_test();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("octopus-upgrade-{nonce}"));
        fs::create_dir_all(&home).unwrap();
        let prev_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &home);

        let app = home.join(".octopus");
        let lib = app.join("skills");
        fs::create_dir_all(lib.join(".legacy")).unwrap();
        fs::write(
            lib.join(".legacy/SKILL.md"),
            "---\nname: legacy\n---\n# legacy\n",
        )
        .unwrap();
        fs::write(app.join("config.json"), "{\"version\":\"0.7.1\"}\n").unwrap();

        crate::config::run_startup_config_upgrade().unwrap();

        assert!(lib.join("legacy/SKILL.md").is_file());
        assert!(!lib.join(".legacy").exists());
        let raw = fs::read_to_string(app.join("config.json")).unwrap();
        let root: Value = serde_json::from_str(&raw).unwrap();
        // 升级完成后写回的是当前运行版本，别写死版本号（否则每次发版都要改用例）。
        assert_eq!(
            root["version"],
            serde_json::json!(crate::config::current_version())
        );

        match prev_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// 端到端验证：存量 0.7.2 的 config 启动后会执行 0.7.3 的 Antigravity 迁移：
    /// 旧提示词合并进共享配置目录、旧文件删除、缓存行配置目录改写；重试不重复追加。
    #[cfg(not(windows))]
    #[test]
    fn startup_upgrade_runs_antigravity_prompt_migration() {
        let _guard = crate::config::lock_home_for_test();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("octopus-upgrade-ag-{nonce}"));
        fs::create_dir_all(&home).unwrap();
        let prev_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &home);

        let app = home.join(".octopus");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("config.json"), "{\"version\":\"0.7.2\"}\n").unwrap();

        let gemini = home.join(".gemini");
        fs::create_dir_all(gemini.join("config")).unwrap();
        fs::write(gemini.join("AGENTS.md"), "旧规则\n").unwrap();
        fs::write(gemini.join("config/AGENTS.md"), "新规则\n").unwrap();
        // 缓存行仍是旧配置目录（resolve_config_dir 优先读缓存），本步骤必须一并改写。
        crate::db::save_agents(&[crate::sniff::SniffResult {
            name: String::from("antigravity"),
            display_name: String::from("Antigravity"),
            icon: String::from("Ag"),
            found: true,
            install_paths: vec![],
            config_dirs: vec![crate::platform::expand_tilde_lossy("~/.gemini")],
        }])
        .unwrap();

        crate::config::run_startup_config_upgrade().unwrap();

        assert!(!gemini.join("AGENTS.md").exists());
        assert_eq!(
            fs::read_to_string(gemini.join("config/AGENTS.md")).unwrap(),
            "旧规则\n\n新规则\n"
        );
        let rows = crate::db::load_agents().unwrap();
        let row = rows.iter().find(|a| a.name == "antigravity").unwrap();
        assert_eq!(
            row.config_dirs,
            vec![crate::platform::expand_tilde_lossy("~/.gemini/config")]
        );
        let raw = fs::read_to_string(app.join("config.json")).unwrap();
        let root: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            root["version"],
            serde_json::json!(crate::config::current_version())
        );

        // 重试（模拟上次写成功但删失败 / 升级被中断）：旧内容已在共享目录里，不得重复追加。
        fs::write(gemini.join("AGENTS.md"), "旧规则\n").unwrap();
        fs::write(app.join("config.json"), "{\"version\":\"0.7.2\"}\n").unwrap();
        crate::config::run_startup_config_upgrade().unwrap();

        assert!(!gemini.join("AGENTS.md").exists());
        assert_eq!(
            fs::read_to_string(gemini.join("config/AGENTS.md")).unwrap(),
            "旧规则\n\n新规则\n"
        );

        match prev_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// 旧提示词迁移失败（权限/编码类故障）不得阻断版本推进，
    /// 也不能把同一版本里已经修好的数据库缓存目录一起拖累掉。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_prompt_migration_failure_does_not_block_upgrade() {
        let _guard = crate::config::lock_home_for_test();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("octopus-upgrade-ag-fail-{nonce}"));
        fs::create_dir_all(&home).unwrap();
        let prev_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &home);

        let app = home.join(".octopus");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("config.json"), "{\"version\":\"0.7.2\"}\n").unwrap();

        let gemini = home.join(".gemini");
        fs::create_dir_all(gemini.join("config")).unwrap();
        fs::write(gemini.join("AGENTS.md"), "旧规则\n").unwrap();
        // 新位置是目录：读取必然失败，等价于权限/非 UTF-8 这类“迁移不了”的现场。
        fs::create_dir_all(gemini.join("config/AGENTS.md")).unwrap();
        crate::db::save_agents(&[crate::sniff::SniffResult {
            name: String::from("antigravity"),
            display_name: String::from("Antigravity"),
            icon: String::from("Ag"),
            found: true,
            install_paths: vec![],
            config_dirs: vec![crate::platform::expand_tilde_lossy("~/.gemini")],
        }])
        .unwrap();

        // 可选项迁移失败不得让整轮升级返回 Err（否则版本号永远停在旧值，
        // 后续所有版本的适配步骤也会被永久堵死）。
        crate::config::run_startup_config_upgrade().unwrap();

        // 功能依赖的数据库缓存照样被修正。
        let rows = crate::db::load_agents().unwrap();
        let row = rows.iter().find(|a| a.name == "antigravity").unwrap();
        assert_eq!(
            row.config_dirs,
            vec![crate::platform::expand_tilde_lossy("~/.gemini/config")]
        );
        // 先写后删：迁移失败时旧提示词原样保留，不丢内容。
        assert_eq!(
            fs::read_to_string(gemini.join("AGENTS.md")).unwrap(),
            "旧规则\n"
        );
        // 版本号正常推进到运行版本。
        let raw = fs::read_to_string(app.join("config.json")).unwrap();
        let root: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            root["version"],
            serde_json::json!(crate::config::current_version())
        );

        match prev_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// 端到端：0.7.3 会把旧 CLI 根 `~/.gemini/antigravity-cli/skills` 下的技能
    /// 搬进官方共享配置目录（Skills 根收敛后旧根不再扫描，不搬等于技能消失）。
    #[cfg(not(windows))]
    #[test]
    fn startup_upgrade_moves_antigravity_cli_skills() {
        let _guard = crate::config::lock_home_for_test();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("octopus-upgrade-ag-skill-{nonce}"));
        fs::create_dir_all(&home).unwrap();
        let prev_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &home);

        let app = home.join(".octopus");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("config.json"), "{\"version\":\"0.7.2\"}\n").unwrap();

        let gemini = home.join(".gemini");
        let legacy_skill = gemini.join("antigravity-cli/skills/legacy-skill");
        fs::create_dir_all(&legacy_skill).unwrap();
        fs::write(
            legacy_skill.join("SKILL.md"),
            "---\nname: legacy-skill\n---\n# legacy\n",
        )
        .unwrap();

        crate::config::run_startup_config_upgrade().unwrap();

        assert!(gemini.join("config/skills/legacy-skill/SKILL.md").is_file());
        assert!(!legacy_skill.exists());

        match prev_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn pending_steps_picks_versions_between_stored_and_running_in_order() {
        let steps = upgrade_steps();
        let versions =
            |p: Vec<&UpgradeStep>| -> Vec<&'static str> { p.iter().map(|s| s.version).collect() };

        // 存量 0.2.1 → 运行 0.3.0：执行 0.3.0 的适配工作
        assert_eq!(
            versions(pending_steps(Some("0.2.1"), "0.3.0", steps)),
            vec!["0.3.0"]
        );
        // 存量缺失（老版本无 version 字段）：同样执行
        assert_eq!(versions(pending_steps(None, "0.3.0", steps)), vec!["0.3.0"]);
        // 存量低于基石版本（如 0.1.x 时代）：同样执行
        assert_eq!(
            versions(pending_steps(Some("0.1.0"), "0.3.0", steps)),
            vec!["0.3.0"]
        );
        // 存量等于运行版本（已是最新）：无待执行步骤
        assert!(pending_steps(Some("0.3.0"), "0.3.0", steps).is_empty());
        // 存量高于运行版本（异常降级）：不执行任何步骤
        assert!(pending_steps(Some("0.4.0"), "0.3.0", steps).is_empty());
        // 运行版本低于登记的适配版本（如当前开发版本 0.2.1 本体）：不执行
        assert!(pending_steps(Some("0.2.1"), "0.2.1", steps).is_empty());
        // 存量 0.3.0 → 运行 0.4.0：执行 0.4.0 的品牌升级适配
        assert_eq!(
            versions(pending_steps(Some("0.3.0"), "0.4.0", steps)),
            vec!["0.4.0"]
        );
        // 存量 0.2.1 → 运行 0.4.0：按序执行 0.3.0 和 0.4.0
        assert_eq!(
            versions(pending_steps(Some("0.2.1"), "0.4.0", steps)),
            vec!["0.3.0", "0.4.0"]
        );
        // 存量 0.7.1 → 运行 0.7.2：只执行点号技能目录迁移
        assert_eq!(
            versions(pending_steps(Some("0.7.1"), "0.7.2", steps)),
            vec!["0.7.2"]
        );
        // 存量 0.4.0 → 运行 0.7.2：只补 0.7.2 的迁移
        assert_eq!(
            versions(pending_steps(Some("0.4.0"), "0.7.2", steps)),
            vec!["0.7.2"]
        );
        // 存量 0.7.2 → 运行 0.7.3：执行 Antigravity 配置目录收窄与旧提示词迁移
        assert_eq!(
            versions(pending_steps(Some("0.7.2"), "0.7.3", steps)),
            vec!["0.7.3"]
        );
    }
}
