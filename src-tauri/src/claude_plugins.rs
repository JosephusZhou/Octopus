//! Claude 环境插件状态。
//!
//! 只读部分（AC-1 ~ AC-4）：直读环境里的官方状态文件，不写任何文件、不起任何子进程。
//! 官方 `claude plugin list` 存在改写状态文件的可能、且不校验安装目录是否还在，
//! 所以计数与明细都自己读，并自己补「记录无文件 / 指向其他环境」两个标记。

use crate::db;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const BUILTIN_MARKETPLACE: &str = "builtin";

/* ===== DTOs ===== */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeEnvPlugin {
    /// 插件标识，形如 `<name>@<marketplace>`。
    pub id: String,
    pub name: String,
    pub marketplace: String,
    pub version: String,
    pub scope: String,
    pub enabled: bool,
    /// 安装记录指向的目录是否存在（AC-3「记录无文件」）。
    pub install_path_exists: bool,
    /// 安装记录指向的目录是否落在本环境插件根内（AC-3「指向其他环境」）。
    pub install_path_inside_env: bool,
    /// 记录里的绝对安装路径；前端展示须脱敏（主目录换成 `~`）。
    pub install_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeEnvPluginsResult {
    pub ok: bool,
    pub message: String,
    pub plugins: Vec<ClaudeEnvPlugin>,
}

/* ===== 只读路径 ===== */

fn plugins_root(config_dir: &Path) -> PathBuf {
    config_dir.join("plugins")
}

/// 文件缺失 / 读不了 / 坏 JSON 一律按空处理：环境其余信息照常显示，不报错、不猜字段。
fn read_json(path: &Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn string_field(obj: &Map<String, Value>, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .into()
}

struct InstalledRecord {
    scope: String,
    version: String,
    install_path: String,
}

/// 解析 `<plugins 根>/installed_plugins.json` 的 V2 `plugins` 字典。
///
/// 只认「标识 → 记录数组」这一种结构；V1 或其它形态整份按空处理，不猜字段。
fn read_installed_records(root: &Path) -> BTreeMap<String, Vec<InstalledRecord>> {
    let mut out = BTreeMap::new();
    let Some(doc) = read_json(&root.join("installed_plugins.json")) else {
        return out;
    };
    let Some(plugins) = doc.get("plugins").and_then(Value::as_object) else {
        return out;
    };
    for (id, value) in plugins {
        let Some(entries) = value.as_array() else {
            continue;
        };
        let records: Vec<InstalledRecord> = entries
            .iter()
            .filter_map(Value::as_object)
            .map(|record| InstalledRecord {
                scope: string_field(record, "scope"),
                version: string_field(record, "version"),
                install_path: string_field(record, "installPath"),
            })
            .collect();
        if !records.is_empty() {
            out.insert(id.clone(), records);
        }
    }
    out
}

/// 解析 `<configDir>/settings.json` 的 `enabledPlugins`（实测形态是 `{"<id>": true}`）。
fn read_enabled_ids(config_dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(doc) = read_json(&config_dir.join("settings.json")) else {
        return out;
    };
    let Some(enabled) = doc.get("enabledPlugins").and_then(Value::as_object) else {
        return out;
    };
    for (id, value) in enabled {
        if value.as_bool() == Some(true) {
            out.insert(id.clone());
        }
    }
    out
}

fn split_plugin_id(id: &str) -> (String, String) {
    match id.rsplit_once('@') {
        Some((name, marketplace)) => (name.into(), marketplace.into()),
        None => (id.into(), String::new()),
    }
}

/// 同一标识可能有多条安装记录（user / project / local 各一条）。
/// 展示口径固定取 user scope，否则取文件里的第一条，保证同一份状态文件每次读出的明细一致。
fn representative(records: &[InstalledRecord]) -> &InstalledRecord {
    records
        .iter()
        .find(|record| record.scope == "user")
        .unwrap_or(&records[0])
}

/// 尽量解析成真实路径。目标不存在时 `fs::canonicalize` 会失败，
/// 此时退到「最深的存在祖先 + 剩余分量」：`/var` → `/private/var` 这类软链前缀
/// 会让同一目录的字面路径比不相等，把本环境的记录误报成「指向其他环境」。
fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(resolved) = fs::canonicalize(path) {
        return resolved;
    }
    let mut tail: Vec<OsString> = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        let Some(parent) = current.parent().map(Path::to_path_buf) else {
            return path.to_path_buf();
        };
        let Some(name) = current.file_name() else {
            return path.to_path_buf();
        };
        tail.push(name.to_os_string());
        current = parent;
        if let Ok(resolved) = fs::canonicalize(&current) {
            let mut out = resolved;
            for name in tail.iter().rev() {
                out.push(name);
            }
            return out;
        }
    }
}

fn is_inside(root: &Path, candidate: &Path) -> bool {
    if candidate.as_os_str().is_empty() {
        return false;
    }
    resolve_path(candidate).starts_with(resolve_path(root))
}

/// 读某环境的插件明细：按标识去重、排除 `@builtin`，按标识字母序输出。
pub fn read_env_plugins(config_dir: &Path) -> Vec<ClaudeEnvPlugin> {
    let root = plugins_root(config_dir);
    let installed = read_installed_records(&root);
    let enabled = read_enabled_ids(config_dir);
    let mut out = Vec::new();
    for (id, records) in &installed {
        let (name, marketplace) = split_plugin_id(id);
        if marketplace == BUILTIN_MARKETPLACE {
            continue;
        }
        let record = representative(records);
        let install_path = record.install_path.clone();
        let path = Path::new(&install_path);
        out.push(ClaudeEnvPlugin {
            id: id.clone(),
            name,
            marketplace,
            version: record.version.clone(),
            scope: record.scope.clone(),
            enabled: enabled.contains(id),
            install_path_exists: !install_path.is_empty() && path.is_dir(),
            install_path_inside_env: is_inside(&root, path),
            install_path,
        });
    }
    out
}

/// （已安装数, 已启用数）。两个数分开统计，均排除 `@builtin`。
pub fn plugin_counts(config_dir: &Path) -> (u32, u32) {
    let plugins = read_env_plugins(config_dir);
    let enabled = plugins.iter().filter(|plugin| plugin.enabled).count();
    (plugins.len() as u32, enabled as u32)
}

/// 按环境 id 查明细。未知 id 返回可读错误。
pub fn list_plugins_for_env(id: String) -> Result<ClaudeEnvPluginsResult, String> {
    list_plugins_with(&id, |env_id| {
        let row = db::get_claude_environment_row(env_id)?
            .ok_or_else(|| format!("环境不存在: {env_id}"))?;
        Ok(PathBuf::from(row.config_dir))
    })
}

/// 拆出 id → configDir 的解析，便于单测不依赖数据库。
fn list_plugins_with<F>(id: &str, resolve: F) -> Result<ClaudeEnvPluginsResult, String>
where
    F: FnOnce(&str) -> Result<PathBuf, String>,
{
    let config_dir = resolve(id)?;
    let plugins = read_env_plugins(&config_dir);
    let message = if plugins.is_empty() {
        String::from("该环境没有已安装的插件")
    } else {
        format!("已读取 {} 个插件", plugins.len())
    };
    Ok(ClaudeEnvPluginsResult {
        ok: true,
        message,
        plugins,
    })
}

/* ===== 写路径：官方 CLI 执行器 + 同步编排 ===== */
//
// 硬禁令（改这段之前先读，违反其中任何一条都会污染主环境）：
// - 装插件只能靠官方 `claude plugin install`，绝不复制插件目录。
// - 绝不写 `installed_plugins.json` / `known_marketplaces.json`，这两个文件只由官方命令改。
// - 绝不调用 `claude plugin marketplace remove`：官方修复建议里的 remove 会静默删光该
//   marketplace 下已装的全部插件。
// - 解除插件目录链接只用 `platform::remove_dir_link`，绝不用递归删除目录的 API——
//   它会顺着链接把主环境的内容一起删掉。

use crate::platform;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 单条官方命令的墙钟上限：marketplace 克隆默认可能 120s，统一封顶。
const CLI_TIMEOUT: Duration = Duration::from_secs(180);
/// 管道里最多留存的字节数（保留尾部）；超出后继续读但丢弃前部。
/// 不排空管道子进程会卡死，所以丢弃也不能停。
const OUTPUT_CAP: usize = 4 * 1024 * 1024;
/// 进程结束后等管道读线程收尾的上限：孙进程（如 git）可能还握着管道，不能无限等。
const READER_GRACE: Duration = Duration::from_secs(5);
/// 整次同步的总时长预算。单条命令各自有上限，但插件多了最坏会累加到小时级。
const SYNC_TOTAL_BUDGET: Duration = Duration::from_secs(15 * 60);
/// 解除链接前的 `claude --version` 启动探针上限。
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

const STATUS_INSTALLED: &str = "installed";
const STATUS_ALREADY: &str = "already";
const STATUS_FAILED: &str = "failed";
const STATUS_SKIPPED: &str = "skipped";

/// 同步结果里的单条。`status` 固定为 installed / already / failed / skipped 之一。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeEnvPluginSyncItem {
    pub plugin_id: String,
    pub status: String,
    /// 官方失败码；官方没给（超时 / 启动失败 / 没解析到 JSON）时用本地合成码。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeEnvPluginSyncResult {
    pub ok: bool,
    pub message: String,
    /// 本次同步是否解除了目标环境的插件目录链接。
    pub unlinked_plugin_dir: bool,
    pub results: Vec<ClaudeEnvPluginSyncItem>,
    /// 硬边界提示：装的是 marketplace 当前版本；选项 / 密钥 / 持久数据不跟随；解除链接说明。
    pub notices: Vec<String>,
}

fn sync_item(
    id: &str,
    status: &str,
    failure_code: Option<String>,
    message: impl Into<String>,
) -> ClaudeEnvPluginSyncItem {
    ClaudeEnvPluginSyncItem {
        plugin_id: id.to_string(),
        status: status.to_string(),
        failure_code,
        message: message.into(),
    }
}

/// 插件标识与 github 源 marketplace 的严格白名单。
///
/// 只放行 `[A-Za-z0-9._@/-]`：挡住空白、控制字符与 shell 元字符；不允许以 `-` 开头
/// （会被 CLI 当成开关）；不允许出现 `..` 路径段（路径穿越）。参数一律走 `Command::arg`
/// 逐个传，不拼命令行。directory / file 源不走这里，改用 [`validate_local_path`]。
fn is_safe_arg(value: &str) -> bool {
    if value.is_empty() || value.starts_with('-') {
        return false;
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '/' | '-'))
    {
        return false;
    }
    !value.split('/').any(|segment| segment == "..")
}

/// 一次官方命令的原始输出（还没做语义解析）。
#[derive(Debug)]
struct CliRun {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
    timed_out: bool,
}

/// 解析后的结构化结果。
struct CliOutcome {
    ok: bool,
    failure_code: Option<String>,
    message: String,
}

/// 排空一个管道，只保留尾部字节（至少 `OUTPUT_CAP`，最多两倍）。
///
/// 保留尾部而不是头部：结构化结果在 stdout 最后一行，stderr 兜底也只看尾部。
/// 攒到两倍上限才裁一次，避免每读一块就整体搬移（输出大时会退化成平方级）。
fn drain<R: Read>(mut reader: R) -> Vec<u8> {
    let mut kept: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                kept.extend_from_slice(&chunk[..n]);
                if kept.len() > OUTPUT_CAP * 2 {
                    let overflow = kept.len() - OUTPUT_CAP;
                    kept.drain(..overflow);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    kept
}

/// 让 claude 自成进程组，超时才能连它 spawn 的 git 一起杀掉。
///
/// 只杀直接子进程会留下 ppid=1 的孤儿 git 继续往目标环境写，而我们已经在报失败。
#[cfg(unix)]
fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(windows)]
fn configure_process_group(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    // CREATE_NEW_PROCESS_GROUP；windows-sys 当前没开 Win32_System_Threading 特性，直接用常量。
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn configure_process_group(_command: &mut Command) {}

/// 杀掉 claude 连同它 spawn 的子进程（git clone 等）。
///
/// Unix 上对整个进程组发 SIGKILL（`process_group(0)` 保证 pgid = claude 自己的 pid）；
/// Windows 上用 `taskkill /T` 杀整棵树。最后再 `kill()` 一次兜底并由调用方 `wait()` 回收。
fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let pgid = child.id() as i32;
        // 负号 = 整个进程组。
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// 子进程 cwd：系统临时目录下的空目录，与任何 `.claude` 无关。
///
/// cwd 恰为 `$HOME` 时 Claude Code 会把 `~/.claude/settings.json` 当成项目设置，给每个插件
/// 多写一条 `scope: project` 记录，写软链目录时还会报 SymlinkWriteRefusedError。
fn scratch_cwd() -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "octopus-claude-plugin-cwd-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|e| format!("创建临时工作目录失败: {e}"))?;
    Ok(dir)
}

/// 我们自己临时目录的名字前缀：只清带这个前缀、且在系统临时目录下的目录。
const OWN_TEMP_PREFIX: &str = "octopus-claude-plugin-cwd-";

/// 只清理我们自己在系统临时目录下、名字带固定前缀的目录。
///
/// 带深度 / 条目数上限；软链只删链接本身（`symlink_metadata`），绝不穿透到别处。
/// 不用递归删除目录的 API：写路径守门单测禁止那个 API 出现在源码段里，
/// 而且我们需要「只删自己的目录」这层保险。
fn remove_own_temp_dir(dir: &Path) {
    remove_own_temp_dir_in(dir, &std::env::temp_dir());
}

/// `temp_root` 抽成参数只是为了能单测「不在临时根下的目录不得动」。
fn remove_own_temp_dir_in(dir: &Path, temp_root: &Path) {
    let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    if !name.starts_with(OWN_TEMP_PREFIX) || !dir.starts_with(temp_root) {
        return;
    }
    remove_tree_bounded(dir, 0);
}

/// 带上限的递归清理：超过深度或条目数就停手，软链只删链接本身。
fn remove_tree_bounded(dir: &Path, depth: usize) {
    const MAX_DEPTH: usize = 5;
    const MAX_ENTRIES: usize = 500;
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut seen = 0usize;
    for entry in entries.flatten() {
        seen += 1;
        if seen > MAX_ENTRIES {
            return;
        }
        let path = entry.path();
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_dir() => {
                remove_tree_bounded(&path, depth + 1);
                let _ = fs::remove_dir(&path);
            }
            Ok(_) => {
                let _ = fs::remove_file(&path);
            }
            Err(_) => {}
        }
    }
    let _ = fs::remove_dir(dir);
}

/// 探测子进程是否已退出，但**不回收**（pid 仍被僵尸占用，不会被系统复用）。
///
/// `Child::try_wait` 走 `waitpid(WNOHANG)`，返回 `Some` 时子进程已被回收；回收之后再对
/// `-pgid` 发信号有打到无关进程组的风险（std 自己的 `Child::kill` 也正因如此在已回收时
/// 直接返回）。所以先探测、再组 kill、最后才 `wait()`。
#[cfg(unix)]
fn exited_without_reaping(pid: u32) -> Result<bool, String> {
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let rc = unsafe {
        libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if rc != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(info.si_pid != 0)
}

/// 跑一条官方命令：注入目标环境配置目录、关掉 stdin、cwd 指向临时空目录、
/// 边跑边读两个管道、超时杀进程。参数逐个 `arg()` 传，不拼命令行。
fn run_claude_with(
    exe: &Path,
    config_dir: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<CliRun, String> {
    let cwd = scratch_cwd()?;
    let (program, prefix) = platform::process_launch_target(exe);
    let mut command = Command::new(program);
    for arg in prefix {
        command.arg(arg);
    }
    for arg in args {
        command.arg(arg);
    }
    command
        .env("CLAUDE_CONFIG_DIR", config_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir(&cwd);
    configure_process_group(&mut command);

    let mut child = command.spawn().map_err(|e| {
        let _ = fs::remove_dir(&cwd);
        format!("启动 claude 失败（{}）: {e}", exe.display())
    })?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "未拿到 claude 标准输出管道".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "未拿到 claude 标准错误管道".to_string())?;
    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    let out_reader = std::thread::spawn(move || {
        let _ = out_tx.send(drain(stdout));
    });
    let err_reader = std::thread::spawn(move || {
        let _ = err_tx.send(drain(stderr));
    });

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        #[cfg(unix)]
        {
            match exited_without_reaping(child.id()) {
                // 已退出但未回收：趁 pid 还归我们，把整组（claude 派生的 git / 后台助手）杀掉，
                // 再回收拿原始退出码——回收之后就不能再发信号了。
                Ok(true) => {
                    kill_process_tree(&mut child);
                    let waited = child
                        .wait()
                        .map_err(|e| format!("回收 claude 进程失败: {e}"));
                    let _ = fs::remove_dir(&cwd);
                    break waited?;
                }
                Ok(false) => {}
                // 探测出错时 pid 归属已不确定：只回收，绝不发信号。
                Err(e) => {
                    let _ = child.wait();
                    let _ = fs::remove_dir(&cwd);
                    return Err(format!("等待 claude 结束失败: {e}"));
                }
            }
        }
        #[cfg(windows)]
        {
            // Windows 上 `try_wait` 用 `WaitForSingleObject` + `GetExitCodeProcess` 且不关句柄，
            // 句柄未关前 PID 不会被复用，所以回收之后再 `taskkill /PID` 仍然安全。
            match child.try_wait() {
                Ok(Some(status)) => {
                    kill_process_tree(&mut child);
                    break status;
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = child.wait();
                    let _ = fs::remove_dir(&cwd);
                    return Err(format!("等待 claude 结束失败: {e}"));
                }
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = fs::remove_dir(&cwd);
                    return Err(format!("等待 claude 结束失败: {e}"));
                }
            }
        }
        if Instant::now() >= deadline {
            timed_out = true;
            kill_process_tree(&mut child);
            let waited = child
                .wait()
                .map_err(|e| format!("超时后回收 claude 进程失败: {e}"));
            let _ = fs::remove_dir(&cwd);
            break waited?;
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    let stdout = out_rx.recv_timeout(READER_GRACE).unwrap_or_default();
    let stderr = err_rx.recv_timeout(READER_GRACE).unwrap_or_default();
    // 宽限期内没等到 EOF 说明还有进程握着管道写端：管道读端已经在线程里，这里只能显式
    // detach；正常退出与超时两条路径都会整组 kill，写端会关掉，线程随之结束。
    drop(out_reader);
    drop(err_reader);
    // 只删空目录：claude 若在 cwd 里落了东西就留着，绝不递归删。
    let _ = fs::remove_dir(&cwd);

    Ok(CliRun {
        exit_code: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        timed_out,
    })
}

/// 只认 stdout **最后一行**以 `{` 开头的 JSON。
///
/// 官方说明 `--json` 的结果在最后一行，前面可能还有 marketplace 声明命令的输出；
/// 往前找 JSON 会把无关输出当结果，所以只取最后一行。
fn parse_last_json_line(stdout: &str) -> Option<Value> {
    let last = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .last()?;
    if !last.starts_with('{') {
        return None;
    }
    let value = serde_json::from_str::<Value>(last).ok()?;
    value.is_object().then_some(value)
}

fn stderr_tail(stderr: &str) -> String {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        return "（stderr 为空）".to_string();
    }
    let mut tail: Vec<&str> = trimmed.lines().rev().take(5).collect();
    tail.reverse();
    let joined = tail.join(" / ");
    joined.chars().take(500).collect()
}

fn fallback_text(run: &CliRun) -> String {
    format!(
        "未解析到 JSON 结果（退出码 {}），stderr 尾部：{}",
        run.exit_code
            .map(|code| code.to_string())
            .unwrap_or_else(|| "未知".to_string()),
        stderr_tail(&run.stderr)
    )
}

/// 把一次命令的输出变成结构化结果：优先最后一行 JSON，解析不到就用退出码 + stderr 尾部兜底。
fn interpret(run: &CliRun) -> CliOutcome {
    if run.timed_out {
        return CliOutcome {
            ok: false,
            failure_code: Some("timeout".to_string()),
            message: "claude 执行超时，已终止进程".to_string(),
        };
    }
    let Some(value) = parse_last_json_line(&run.stdout) else {
        return CliOutcome {
            ok: false,
            failure_code: Some("no_json".to_string()),
            message: fallback_text(run),
        };
    };
    let outcome = value.get("outcome").and_then(Value::as_str);
    let failure_code = value
        .get("failureCode")
        .and_then(Value::as_str)
        .map(str::to_string);
    let message = value
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let ok = run.exit_code == Some(0) && outcome != Some("failed");
    CliOutcome {
        ok,
        failure_code: if ok { None } else { failure_code },
        message: if message.is_empty() {
            fallback_text(run)
        } else {
            message
        },
    }
}

fn looks_already_installed(message: &str) -> bool {
    message.to_ascii_lowercase().contains("already installed")
}

/// 环境的 marketplace 声明：`known_marketplaces.json` 优先，再看 `settings.json` 的
/// `extraKnownMarketplaces`（官方按「当前配置目录已注册的 marketplace」找插件）。
fn read_marketplace_declarations(config_dir: &Path) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if let Some(doc) = read_json(&config_dir.join("settings.json")) {
        if let Some(obj) = doc.get("extraKnownMarketplaces").and_then(Value::as_object) {
            for (name, value) in obj {
                if value.is_object() {
                    out.insert(name.clone(), value.clone());
                }
            }
        }
    }
    if let Some(doc) = read_json(&plugins_root(config_dir).join("known_marketplaces.json")) {
        // 官方当前是根对象直接按 marketplace 名存条目；若某版本改成
        // `{"version":1,"marketplaces":{...}}`，优先按内层字典解析——否则所有插件会被
        // 静默判成「主环境里找不到 marketplace 声明」而跳过，且不报错。
        let entries = doc
            .get("marketplaces")
            .and_then(Value::as_object)
            .or_else(|| doc.as_object());
        if let Some(obj) = entries {
            for (name, value) in obj {
                if value.is_object() {
                    out.insert(name.clone(), value.clone());
                }
            }
        }
    }
    out
}

/// 一条 marketplace 声明还原出来的 source，校验口径按类型分开。
enum MarketplaceSource {
    /// github 源：`owner/repo`，走严格字符集
    Github(String),
    /// directory / file 源：本地路径，必须存在且是目录
    LocalPath(String),
}

impl MarketplaceSource {
    fn as_arg(&self) -> &str {
        match self {
            MarketplaceSource::Github(value) | MarketplaceSource::LocalPath(value) => value,
        }
    }
}

/// 把一条 marketplace 声明还原成 `claude plugin marketplace add <source>` 的参数。
/// github → `owner/repo`；directory / file → 路径；其它类型（如 url / git）无法还原。
fn marketplace_source(entry: &Value) -> Option<MarketplaceSource> {
    let obj = entry.as_object()?;
    let source = match obj.get("source") {
        Some(Value::Object(inner)) => inner.clone(),
        // 条目本身就是 source 对象（`{"source":"github","repo":"owner/repo"}`）
        Some(Value::String(_)) => obj.clone(),
        _ => return None,
    };
    let kind = source.get("source")?.as_str()?;
    let value = match kind {
        "github" => source.get("repo")?.as_str()?,
        "directory" | "file" => source.get("path")?.as_str()?,
        _ => return None,
    };
    if value.is_empty() {
        return None;
    }
    Some(if kind == "github" {
        MarketplaceSource::Github(value.to_string())
    } else {
        MarketplaceSource::LocalPath(value.to_string())
    })
}

/// source 按类型校验：github 源用严格字符集；directory / file 源按本地路径校验。
/// 不通过时给的是能直接展示给用户的跳过原因。
fn validate_marketplace_source(source: &MarketplaceSource) -> Result<(), String> {
    match source {
        MarketplaceSource::Github(value) => {
            if is_safe_arg(value) {
                Ok(())
            } else {
                Err(format!(
                    "marketplace source「{value}」含非法字符或以开关前缀开头，未执行安装"
                ))
            }
        }
        MarketplaceSource::LocalPath(value) => validate_local_path(value),
    }
}

/// directory / file 源：必须存在且是目录、不得含 `..` 穿越、不得以 `-` 开头。
///
/// 允许 `\` 与 `:`（Windows 盘符路径），也允许 `%` 与 `"`：
/// std 1.96 对批处理参数里的 `"` 双写转义、对 `%` 用 `%%cd:~,%` 挡住 cmd 变量展开，
/// 只有 `\r` / `\n` 会让 spawn 直接失败——那两个字符由下面的控制字符判断挡住。
/// 控制字符一律拒绝：合法路径里不可能出现。仍然一律 `Command::arg` 逐个传参。
fn validate_local_path(value: &str) -> Result<(), String> {
    if value.starts_with('-') {
        return Err(format!(
            "marketplace source「{value}」以开关前缀开头，未执行安装"
        ));
    }
    if value.chars().any(char::is_control) {
        return Err("marketplace source 含控制字符，未执行安装".to_string());
    }
    // Windows 路径两种分隔符都要切，否则 `a\..\b` 会漏判。
    if value.split(['/', '\\']).any(|segment| segment == "..") {
        return Err(format!(
            "marketplace source「{value}」含路径穿越，未执行安装"
        ));
    }
    if !Path::new(value).is_dir() {
        return Err(format!(
            "marketplace source「{value}」不是已存在的目录，未执行安装"
        ));
    }
    Ok(())
}

/// 目标环境缺同名声明时才补 `claude plugin marketplace add <source> --json`。
/// 同一个 marketplace 只试一次，结果缓存给同 marketplace 的其它插件复用。
fn ensure_marketplace(
    exe: &Path,
    target_dir: &Path,
    name: &str,
    source: &str,
    timeout: Duration,
    cache: &mut BTreeMap<String, Result<(), (Option<String>, String)>>,
) -> Result<(), (Option<String>, String)> {
    if let Some(cached) = cache.get(name) {
        return cached.clone();
    }
    let result = match run_claude_with(
        exe,
        target_dir,
        &["plugin", "marketplace", "add", source, "--json"],
        timeout,
    ) {
        Ok(run) => {
            let outcome = interpret(&run);
            if outcome.ok {
                Ok(())
            } else {
                Err((outcome.failure_code, outcome.message))
            }
        }
        Err(e) => Err((Some("spawn_failed".to_string()), e)),
    };
    cache.insert(name.to_string(), result.clone());
    result
}

/// 跳过规则：非 user 范围，以及 `@synced` / `@skills-dir` / `@inline` 这三类不是
/// marketplace 安装的插件。
fn skip_reason(id: &str, scope: &str) -> Option<String> {
    if scope != "user" {
        return Some(if scope.is_empty() {
            "安装记录里没有 scope，只同步 user 范围".to_string()
        } else {
            format!("安装范围是 {scope}，只同步 user 范围")
        });
    }
    for suffix in ["@synced", "@skills-dir", "@inline"] {
        if id.ends_with(suffix) {
            return Some(format!("标识以 {suffix} 结尾，不是 marketplace 安装的插件"));
        }
    }
    None
}

/// 定位 `claude` 可执行文件：PATH → 常见版本管理器目录 → 注册表里的静态安装路径。
/// Windows 上的 `.cmd` 由 `platform::candidate_executable_names` / `process_launch_target` 处理。
fn locate_claude() -> Result<PathBuf, String> {
    let spec = crate::agents::find("claude-code")
        .ok_or_else(|| "agent 注册表里没有 claude-code".to_string())?;
    for name in spec.search_names {
        if let Some(found) = platform::find_in_path(name, crate::sniff::is_shim_path) {
            return Ok(found);
        }
    }
    for name in spec.search_names {
        if let Some(found) = platform::find_in_managed_bin_dirs(name, crate::sniff::is_shim_path) {
            return Ok(found);
        }
    }
    for raw in spec.bin_paths {
        let Ok(expanded) = platform::expand_home(raw) else {
            continue;
        };
        let Some(dir) = expanded.parent() else {
            continue;
        };
        let Some(file) = expanded.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        for candidate in platform::candidate_executable_names(file) {
            let full = dir.join(candidate);
            if full.is_file() {
                return Ok(full);
            }
        }
    }
    Err("找不到 claude 可执行文件，未对目标环境做任何改动".to_string())
}

/// 用一次性临时配置目录跑一次 `claude --version`，确认它真的起得来。
///
/// 判据只看退出码：`--version` 不输出 JSON，走 `interpret()` 会被误判成 `no_json`。
/// 探针必须用临时配置目录，绝不能指向目标环境（否则探针自己就写了目标环境）。
/// 只验文件存在是不够的：无执行位或坏 `.cmd` shim 时，链接已经被解除、环境被清空成无插件，
/// 之后每条才报 `spawn_failed`。
fn probe_claude_startable(exe: &Path) -> Result<(), String> {
    let probe_dir = scratch_cwd()?;
    let probe = run_claude_with(exe, &probe_dir, &["--version"], PROBE_TIMEOUT);
    // 探针目录是配置目录，claude 可能往里落东西（非递归删除会静默失败并永久残留）。
    remove_own_temp_dir(&probe_dir);
    match probe {
        Ok(run) if !run.timed_out && run.exit_code == Some(0) => Ok(()),
        Ok(run) if run.timed_out => Err(format!(
            "claude 启动探针超时（{PROBE_TIMEOUT:?} 内没有返回版本号），未对目标环境做任何改动"
        )),
        Ok(run) => Err(format!(
            "claude 无法正常启动（退出码 {}），未对目标环境做任何改动：{}",
            run.exit_code
                .map(|code| code.to_string())
                .unwrap_or_else(|| "未知".to_string()),
            stderr_tail(&run.stderr)
        )),
        Err(e) => Err(format!("claude 无法启动，未对目标环境做任何改动：{e}")),
    }
}

/// 目标环境这条记录算不算「真的装上了」：必须是 user 范围、路径非空、目录存在、
/// 且落在目标环境自己的插件根内。缺任何一条都继续走官方安装——官方会把记录修好
/// （实测：目录缺失 / 指向其他环境 / 空路径三种形态官方 install 都直接修好）。
fn target_record_healthy(target_root: &Path, records: &[InstalledRecord]) -> bool {
    records.iter().any(|record| {
        record.scope == "user"
            && !record.install_path.is_empty()
            && Path::new(&record.install_path).is_dir()
            && is_inside(target_root, Path::new(&record.install_path))
    })
}

/// 按环境 id 同步：默认环境直接拒绝，主环境取数据库里 `is_default` 的那一行。
pub fn sync_plugins_for_env(id: String) -> Result<ClaudeEnvPluginSyncResult, String> {
    let row = db::get_claude_environment_row(&id)?.ok_or_else(|| format!("环境不存在: {id}"))?;
    let main_dir = db::load_claude_environment_rows()?
        .into_iter()
        .find(|row| row.is_default)
        .map(|row| PathBuf::from(row.config_dir))
        .ok_or_else(|| "找不到主环境（默认环境）".to_string())?;
    sync_entry(
        row.is_default,
        &main_dir,
        Path::new(&row.config_dir),
        locate_claude,
        CLI_TIMEOUT,
    )
}

fn sync_entry<L>(
    is_default: bool,
    main_dir: &Path,
    target_dir: &Path,
    locate: L,
    timeout: Duration,
) -> Result<ClaudeEnvPluginSyncResult, String>
where
    L: FnOnce() -> Result<PathBuf, String>,
{
    if is_default {
        return Err("默认环境就是主环境，不能同步插件".to_string());
    }
    sync_plugins_with(main_dir, target_dir, locate, timeout)
}

/// 同步编排。`locate` 必须在解除链接**之前**调用：找不到 claude 时目标环境与链接都要原样不动。
fn sync_plugins_with<L>(
    main_dir: &Path,
    target_dir: &Path,
    locate: L,
    timeout: Duration,
) -> Result<ClaudeEnvPluginSyncResult, String>
where
    L: FnOnce() -> Result<PathBuf, String>,
{
    sync_plugins_with_budget(main_dir, target_dir, locate, timeout, SYNC_TOTAL_BUDGET)
}

/// 整次同步的总预算还剩多少；`None` 表示已耗尽（不能再起任何命令）。
///
/// 语义：没来得及执行 → `skipped`（可重试）；跑了但被预算掐断 → `failed` + `timeout`（如实反映）。
fn budget_left(started: Instant, budget: Duration) -> Option<Duration> {
    let left = budget.checked_sub(started.elapsed())?;
    (!left.is_zero()).then_some(left)
}

/// 同步编排本体。`budget` 是整次同步的总时长预算，超限后剩余插件逐条记跳过（可重试）。
fn sync_plugins_with_budget<L>(
    main_dir: &Path,
    target_dir: &Path,
    locate: L,
    timeout: Duration,
    budget: Duration,
) -> Result<ClaudeEnvPluginSyncResult, String>
where
    L: FnOnce() -> Result<PathBuf, String>,
{
    if !target_dir.is_dir() {
        return Err(format!("目标环境目录不存在: {}", target_dir.display()));
    }
    if resolve_path(main_dir) == resolve_path(target_dir) {
        return Err("目标环境与主环境是同一个目录，不能同步".to_string());
    }

    // 预算从探针开始算：探针最坏也要 30s，不计入的话总墙钟会超出预算。
    let started = Instant::now();

    // 顺序不能换：先确认找得到 claude 且真的起得来，才允许动目标环境。
    let exe = locate()?;
    probe_claude_startable(&exe)?;

    let target_root = plugins_root(target_dir);
    let unlinked = platform::remove_dir_link(&target_root)?;
    fs::create_dir_all(&target_root).map_err(|e| format!("创建目标环境插件目录失败: {e}"))?;

    let main_installed = read_installed_records(&plugins_root(main_dir));
    let main_marketplaces = read_marketplace_declarations(main_dir);
    let target_marketplaces = read_marketplace_declarations(target_dir);
    let target_installed = read_installed_records(&target_root);

    let mut results: Vec<ClaudeEnvPluginSyncItem> = Vec::new();
    let mut add_cache: BTreeMap<String, Result<(), (Option<String>, String)>> = BTreeMap::new();
    let budget_reason = "本次同步总时长超限，未执行";
    let mut budget_exhausted = false;
    let mut total = 0usize;

    for (id, records) in &main_installed {
        let (_, marketplace) = split_plugin_id(id);
        if marketplace == BUILTIN_MARKETPLACE {
            continue;
        }
        total += 1;
        if budget_exhausted || budget_left(started, budget).is_none() {
            budget_exhausted = true;
            results.push(sync_item(id, STATUS_SKIPPED, None, budget_reason));
            continue;
        }
        if let Some(reason) = skip_reason(id, &representative(records).scope) {
            results.push(sync_item(id, STATUS_SKIPPED, None, reason));
            continue;
        }
        if !is_safe_arg(id) {
            results.push(sync_item(
                id,
                STATUS_SKIPPED,
                None,
                "插件标识含非法字符或以开关前缀开头，未执行安装",
            ));
            continue;
        }
        // 「已存在」必须是记录真的健康（user 范围 + 目录在 + 落在本环境插件根内），且目标环境
        // 已经有这个 marketplace 的声明。记录不健康时不短路，继续走官方安装——官方会把记录
        // 修好；source 相关的三个判断全部排在它后面，否则 source 不合法会把「重复同步视为
        // 成功」降级成跳过。
        let healthy = target_installed
            .get(id)
            .map(|records| target_record_healthy(&target_root, records))
            .unwrap_or(false);
        if healthy && target_marketplaces.contains_key(&marketplace) {
            results.push(sync_item(
                id,
                STATUS_ALREADY,
                None,
                "目标环境已有该插件的安装记录",
            ));
            continue;
        }
        // 记录健康但目标环境缺声明：这不是「主环境 source 有问题」，而是目标环境自己缺声明，
        // 插件可能加载不了。必须把真实原因写给用户，不能只说「source 还原不出来」。
        let declaration_hint = if healthy && !target_marketplaces.contains_key(&marketplace) {
            format!(
                "目标环境缺少 marketplace「{marketplace}」的声明，插件可能无法加载；需要在目标环境手工执行 claude plugin marketplace add <source>；"
            )
        } else {
            String::new()
        };
        let Some(entry) = main_marketplaces.get(&marketplace) else {
            results.push(sync_item(
                id,
                STATUS_SKIPPED,
                None,
                format!(
                    "{declaration_hint}主环境里找不到 marketplace「{marketplace}」的声明，无法还原来源"
                ),
            ));
            continue;
        };
        let Some(source) = marketplace_source(entry) else {
            results.push(sync_item(
                id,
                STATUS_SKIPPED,
                None,
                format!(
                    "{declaration_hint}marketplace「{marketplace}」的 source 类型无法还原成安装参数"
                ),
            ));
            continue;
        };
        if let Err(reason) = validate_marketplace_source(&source) {
            results.push(sync_item(
                id,
                STATUS_SKIPPED,
                None,
                format!("{declaration_hint}{reason}"),
            ));
            continue;
        }
        // 补声明之前再查一次预算：这条命令都没跑成时只能记 skipped，不能记 failed/timeout。
        let Some(add_left) = budget_left(started, budget) else {
            budget_exhausted = true;
            results.push(sync_item(id, STATUS_SKIPPED, None, budget_reason));
            continue;
        };
        if !target_marketplaces.contains_key(&marketplace) {
            if let Err((code, message)) = ensure_marketplace(
                &exe,
                target_dir,
                &marketplace,
                source.as_arg(),
                timeout.min(add_left),
                &mut add_cache,
            ) {
                results.push(sync_item(
                    id,
                    STATUS_FAILED,
                    code,
                    format!("补齐 marketplace「{marketplace}」声明失败：{message}"),
                ));
                continue;
            }
        }
        // 补声明可能已经吃掉全部预算：装插件之前再查一次，各自重算超时，不与上一条叠加。
        let Some(install_left) = budget_left(started, budget) else {
            budget_exhausted = true;
            results.push(sync_item(id, STATUS_SKIPPED, None, budget_reason));
            continue;
        };
        match run_claude_with(
            &exe,
            target_dir,
            &["plugin", "install", id, "--scope", "user", "--json", "-y"],
            timeout.min(install_left),
        ) {
            Ok(run) => {
                let outcome = interpret(&run);
                if !outcome.ok {
                    results.push(sync_item(
                        id,
                        STATUS_FAILED,
                        outcome.failure_code,
                        outcome.message,
                    ));
                } else if looks_already_installed(&outcome.message) {
                    if healthy {
                        results.push(sync_item(id, STATUS_ALREADY, None, outcome.message));
                    } else {
                        // 记录不健康却收到 already：不能算成功，否则坏安装还是修不好。
                        results.push(sync_item(
                            id,
                            STATUS_FAILED,
                            Some("record_unhealthy".to_string()),
                            format!(
                                "目标环境的安装记录不健康（目录缺失或指向其他环境），官方命令拒绝重装，需要手工清理这条记录：{}",
                                outcome.message
                            ),
                        ));
                    }
                } else {
                    results.push(sync_item(id, STATUS_INSTALLED, None, outcome.message));
                }
            }
            Err(e) => results.push(sync_item(id, STATUS_FAILED, Some("spawn_failed".into()), e)),
        }
    }

    let count = |status: &str| results.iter().filter(|item| item.status == status).count();
    let (installed, already, skipped, failed) = (
        count(STATUS_INSTALLED),
        count(STATUS_ALREADY),
        count(STATUS_SKIPPED),
        count(STATUS_FAILED),
    );
    let mut notices = vec![
        "装到目标环境的是 marketplace 的当前版本，不保证与主环境记录的版本一致".to_string(),
        "插件的选项、密钥与持久数据不跟随，需要在目标环境重新配置".to_string(),
        "插件的启用状态由官方安装行为决定，不保证与主环境一致，需要在目标环境自行确认".to_string(),
    ];
    if unlinked {
        notices.push("已解除与主环境的插件目录共享，改为独立安装".to_string());
    }
    let budget_skipped = results
        .iter()
        .filter(|item| item.status == STATUS_SKIPPED && item.message == budget_reason)
        .count();
    let message = if results.is_empty() {
        "主环境没有可同步的插件".to_string()
    } else if budget_skipped > 0 {
        format!(
            "成功 {installed} 个，已存在 {already} 个，跳过 {skipped} 个，失败 {failed} 个；已处理 {}/{}，其余因总时长超限未执行",
            total - budget_skipped,
            total
        )
    } else {
        format!("成功 {installed} 个，已存在 {already} 个，跳过 {skipped} 个，失败 {failed} 个")
    };

    Ok(ClaudeEnvPluginSyncResult {
        ok: failed == 0,
        message,
        unlinked_plugin_dir: unlinked,
        results,
        notices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// 第 2 批的写路径（官方 CLI 执行器）从这个标记之后开始；
    /// 「只读段不起进程」的源码守门只覆盖标记之前的部分。
    const WRITE_PATH_MARKER: &str = "/* ===== 写路径";

    fn temp_base(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "octopus-claude-plugins-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn record(scope: &str, version: &str, install_path: &Path) -> String {
        format!(
            r#"{{"scope":"{scope}","installPath":"{}","version":"{version}","installedAt":"2026-01-01T00:00:00Z"}}"#,
            install_path.display()
        )
    }

    fn write_installed(env: &Path, body: &str) {
        fs::create_dir_all(env.join("plugins")).unwrap();
        fs::write(env.join("plugins/installed_plugins.json"), body).unwrap();
    }

    #[test]
    fn installed_four_enabled_two() {
        let base = temp_base("counts");
        let env = base.join("env");
        let cache = env.join("plugins/cache");
        let ids = ["alpha@m1", "beta@m1", "gamma@m2", "delta@m2"];
        for id in ids {
            fs::create_dir_all(cache.join(id)).unwrap();
        }
        let entries: Vec<String> = ids
            .iter()
            .map(|id| format!(r#""{id}": [{}]"#, record("user", "1.0.0", &cache.join(id))))
            .collect();
        write_installed(
            &env,
            &format!(r#"{{"version":2,"plugins":{{{}}}}}"#, entries.join(",")),
        );
        fs::write(
            env.join("settings.json"),
            r#"{"enabledPlugins":{"alpha@m1":true,"beta@m1":false,"gamma@m2":true,"never@m3":true}}"#,
        )
        .unwrap();

        let plugins = read_env_plugins(&env);
        assert_eq!(plugins.len(), 4);
        assert_eq!(plugin_counts(&env), (4, 2));
        let mut sorted_ids = ids;
        sorted_ids.sort();
        assert_eq!(
            plugins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            sorted_ids
        );
        let alpha = &plugins[0];
        assert_eq!(alpha.name, "alpha");
        assert_eq!(alpha.marketplace, "m1");
        assert_eq!(alpha.version, "1.0.0");
        assert_eq!(alpha.scope, "user");
        assert!(alpha.enabled);
        assert!(!plugins[1].enabled);
        // 设置里启用但没装的插件不计入已启用。
        assert!(plugins.iter().all(|p| p.id != "never@m3"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn no_install_records() {
        let base = temp_base("empty-records");
        let env = base.join("env");
        write_installed(&env, r#"{"version":2,"plugins":{}}"#);
        fs::write(
            env.join("settings.json"),
            r#"{"enabledPlugins":{"alpha@m1":true}}"#,
        )
        .unwrap();

        assert!(read_env_plugins(&env).is_empty());
        assert_eq!(plugin_counts(&env), (0, 0));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_state_files_count_as_zero() {
        let base = temp_base("missing");
        let env = base.join("env");
        fs::create_dir_all(&env).unwrap();

        assert!(read_env_plugins(&env).is_empty());
        assert_eq!(plugin_counts(&env), (0, 0));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn broken_json_and_missing_fields_treated_as_empty() {
        let base = temp_base("broken");

        let bad = base.join("bad");
        write_installed(&bad, "{ this is not json");
        fs::write(bad.join("settings.json"), "not json either").unwrap();
        assert_eq!(plugin_counts(&bad), (0, 0));

        // 根节点不是对象 / plugins 不是字典 / 记录不是数组：整份按空处理。
        for (tag, body) in [
            ("array-root", r#"["alpha@m1"]"#),
            ("v1", r#"{"version":1,"plugins":["alpha@m1"]}"#),
            ("missing-plugins", r#"{"version":2}"#),
        ] {
            let env = base.join(tag);
            write_installed(&env, body);
            assert_eq!(plugin_counts(&env), (0, 0), "{tag} 应按空处理");
        }

        // 缺字段：条目仍列出，字段按空串、两个标记按 false。
        let partial = base.join("partial");
        write_installed(
            &partial,
            r#"{"version":2,"plugins":{"alpha@m1":[{"installedAt":"2026-01-01T00:00:00Z"}]}}"#,
        );
        let plugins = read_env_plugins(&partial);
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].scope, "");
        assert_eq!(plugins[0].version, "");
        assert_eq!(plugins[0].install_path, "");
        assert!(!plugins[0].install_path_exists);
        assert!(!plugins[0].install_path_inside_env);
        assert!(!plugins[0].enabled);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn builtin_plugins_are_excluded() {
        let base = temp_base("builtin");
        let env = base.join("env");
        let cache = env.join("plugins/cache");
        fs::create_dir_all(cache.join("alpha@m1")).unwrap();
        fs::create_dir_all(cache.join("helper@builtin")).unwrap();
        write_installed(
            &env,
            &format!(
                r#"{{"version":2,"plugins":{{"alpha@m1":[{}],"helper@builtin":[{}]}}}}"#,
                record("user", "1.0.0", &cache.join("alpha@m1")),
                record("user", "0.0.1", &cache.join("helper@builtin"))
            ),
        );
        fs::write(
            env.join("settings.json"),
            r#"{"enabledPlugins":{"alpha@m1":true,"helper@builtin":true}}"#,
        )
        .unwrap();

        let plugins = read_env_plugins(&env);
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].id, "alpha@m1");
        assert_eq!(plugin_counts(&env), (1, 1));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn install_path_flags() {
        let base = temp_base("flags");
        let env = base.join("env");
        let other = base.join("other");
        let env_cache = env.join("plugins/cache");
        fs::create_dir_all(env_cache.join("ok@m1")).unwrap();
        fs::create_dir_all(env_cache.join("gone@m1")).unwrap();
        fs::create_dir_all(other.join("plugins/cache/foreign@m1")).unwrap();
        // 记录指向的目录已被删
        fs::remove_dir_all(env_cache.join("gone@m1")).unwrap();

        write_installed(
            &env,
            &format!(
                r#"{{"version":2,"plugins":{{"ok@m1":[{}],"gone@m1":[{}],"foreign@m1":[{}]}}}}"#,
                record("user", "1.0.0", &env_cache.join("ok@m1")),
                record("user", "1.0.0", &env_cache.join("gone@m1")),
                record("user", "1.0.0", &other.join("plugins/cache/foreign@m1"))
            ),
        );

        let plugins = read_env_plugins(&env);
        let by_id = |id: &str| plugins.iter().find(|p| p.id == id).unwrap();
        assert!(by_id("ok@m1").install_path_exists);
        assert!(by_id("ok@m1").install_path_inside_env);
        assert!(!by_id("gone@m1").install_path_exists);
        assert!(by_id("gone@m1").install_path_inside_env);
        assert!(by_id("foreign@m1").install_path_exists);
        assert!(!by_id("foreign@m1").install_path_inside_env);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn read_path_has_no_side_effect() {
        let base = temp_base("no-side-effect");
        let env = base.join("env");
        let cache = env.join("plugins/cache/alpha@m1");
        fs::create_dir_all(&cache).unwrap();
        write_installed(
            &env,
            &format!(
                r#"{{"version":2,"plugins":{{"alpha@m1":[{}]}}}}"#,
                record("user", "1.0.0", &cache)
            ),
        );
        let installed = env.join("plugins/installed_plugins.json");
        let marketplaces = env.join("plugins/known_marketplaces.json");
        let settings = env.join("settings.json");
        fs::write(
            &marketplaces,
            r#"{"m1":{"source":{"source":"github","repo":"owner/repo"},"installLocation":"/tmp/m1"}}"#,
        )
        .unwrap();
        fs::write(&settings, r#"{"enabledPlugins":{"alpha@m1":true}}"#).unwrap();

        let before: Vec<Vec<u8>> = [&installed, &marketplaces, &settings]
            .iter()
            .map(|path| fs::read(path).unwrap())
            .collect();
        let before_dirs: Vec<Vec<String>> = [&installed, &marketplaces, &settings]
            .iter()
            .map(|path| {
                let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap_or_default())
                    .collect();
                names.sort();
                names
            })
            .collect();

        assert_eq!(plugin_counts(&env), (1, 1));
        assert_eq!(read_env_plugins(&env).len(), 1);

        let after: Vec<Vec<u8>> = [&installed, &marketplaces, &settings]
            .iter()
            .map(|path| fs::read(path).unwrap())
            .collect();
        let after_dirs: Vec<Vec<String>> = [&installed, &marketplaces, &settings]
            .iter()
            .map(|path| {
                let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap_or_default())
                    .collect();
                names.sort();
                names
            })
            .collect();
        assert_eq!(before, after);
        assert_eq!(before_dirs, after_dirs);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn read_path_never_spawns_process() {
        // 源码守门：只读段不得出现进程启动类型。needle 拆开拼，避免匹配到本测试自身。
        let needle = concat!("Com", "mand");
        let source = include_str!("claude_plugins.rs");
        let read_region = source.split("#[cfg(test)]").next().unwrap();
        let read_region = read_region.split(WRITE_PATH_MARKER).next().unwrap();
        assert!(!read_region.contains(needle));
        assert!(!read_region.contains("std::process"));
    }

    #[test]
    fn list_plugins_resolves_env_id() {
        let base = temp_base("by-id");
        let env = base.join("env");
        let cache = env.join("plugins/cache/alpha@m1");
        fs::create_dir_all(&cache).unwrap();
        write_installed(
            &env,
            &format!(
                r#"{{"version":2,"plugins":{{"alpha@m1":[{}]}}}}"#,
                record("user", "1.0.0", &cache)
            ),
        );
        fs::write(
            env.join("settings.json"),
            r#"{"enabledPlugins":{"alpha@m1":true}}"#,
        )
        .unwrap();

        let result = list_plugins_with("env-1", |id| {
            if id == "env-1" {
                Ok(env.clone())
            } else {
                Err(format!("环境不存在: {id}"))
            }
        })
        .unwrap();
        assert!(result.ok);
        assert_eq!(result.plugins.len(), 1);
        assert_eq!(result.plugins[0].id, "alpha@m1");

        let error = list_plugins_with("nope", |id| Err(format!("环境不存在: {id}"))).unwrap_err();
        assert!(error.contains("环境不存在"));

        let _ = fs::remove_dir_all(&base);
    }

    /* ===== 写路径单测 ===== */

    /// 假 `claude`：把每次调用的参数追加到 `calls.log`，再跑 `body`。
    /// 脚本里 `$LOG` 就是日志路径，body 可以继续往里追加。
    #[cfg(unix)]
    fn fake_claude(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir_all(dir).unwrap();
        let script = dir.join("claude");
        let log = dir.join("calls.log");
        let content = format!(
            "#!/bin/sh\nLOG='{}'\nprintf '%s\\n' \"$*\" >> \"$LOG\"\n{}\n",
            log.display(),
            body
        );
        fs::write(&script, content).unwrap();
        let mut perms = fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).unwrap();
        script
    }

    #[cfg(unix)]
    fn read_calls(dir: &Path) -> Vec<String> {
        fs::read_to_string(dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| line.to_string())
            .collect()
    }

    fn installed_json(entries: &[(&str, &str)]) -> String {
        let body: Vec<String> = entries
            .iter()
            .map(|(id, scope)| {
                format!(
                    r#""{id}":[{{"scope":"{scope}","installPath":"/tmp/unused","version":"1.0.0"}}]"#
                )
            })
            .collect();
        format!(r#"{{"version":2,"plugins":{{{}}}}}"#, body.join(","))
    }

    fn write_main_env(main: &Path, installed: &str, marketplaces: &str) {
        fs::create_dir_all(main.join("plugins")).unwrap();
        fs::write(main.join("plugins/installed_plugins.json"), installed).unwrap();
        fs::write(main.join("plugins/known_marketplaces.json"), marketplaces).unwrap();
        fs::write(main.join("settings.json"), r#"{"enabledPlugins":{}}"#).unwrap();
    }

    const M1_GITHUB: &str = r#"{"m1":{"source":{"source":"github","repo":"owner/repo"}}}"#;

    fn status_of(result: &ClaudeEnvPluginSyncResult, id: &str) -> String {
        result
            .results
            .iter()
            .find(|item| item.plugin_id == id)
            .unwrap_or_else(|| panic!("结果里没有 {id}"))
            .status
            .clone()
    }

    #[test]
    fn only_the_last_json_line_is_structured_result() {
        let stdout = "noise\n{\"outcome\":\"success\",\"message\":\"旧\"}\n{\"outcome\":\"failed\",\"failureCode\":\"not_found\"}\n";
        let value = parse_last_json_line(stdout).unwrap();
        assert_eq!(
            value.get("failureCode").and_then(Value::as_str),
            Some("not_found")
        );
        // 最后一行不是 JSON 时不许往前找
        assert!(parse_last_json_line("{\"outcome\":\"success\"}\nnot json\n").is_none());
        assert!(parse_last_json_line("").is_none());
    }

    #[test]
    fn unsafe_arguments_are_rejected() {
        for bad in [
            "", "-x", "--json", "a b", "a\tb", "a\nb", "..", "../..", "a/../b", "a\\b", "a;b",
            "a|b", "a$(b)", "a`b`", "a\0b", "a:b", "a\"b", "a'b", "a>b", "a&b", "a*b",
        ] {
            assert!(!is_safe_arg(bad), "{bad:?} 应被拒绝");
        }
        for good in [
            "alpha@m1",
            "owner/repo",
            "/tmp/local-mkt",
            "a.b_c-d@e/f",
            "x",
        ] {
            assert!(is_safe_arg(good), "{good:?} 应放行");
        }
    }

    #[test]
    fn cli_missing_executable_returns_readable_error() {
        let base = temp_base("cli-missing");
        let error = run_claude_with(
            &base.join("nope/claude"),
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(5),
        )
        .unwrap_err();
        assert!(error.contains("启动 claude 失败"));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn cli_reads_last_json_line_after_noise() {
        let base = temp_base("cli-last-json");
        let script = fake_claude(
            &base,
            "echo 'noise before'\necho '{\"outcome\":\"success\",\"message\":\"装好了\"}'",
        );
        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();
        let outcome = interpret(&run);
        assert!(outcome.ok);
        assert_eq!(outcome.message, "装好了");
        assert!(outcome.failure_code.is_none());

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn cli_falls_back_to_exit_code_and_stderr_tail() {
        let base = temp_base("cli-fallback");
        let script = fake_claude(
            &base,
            "echo '{\"outcome\":\"success\",\"message\":\"不该被采信\"}'\necho 'tail is not json'\necho 'boom on stderr' >&2\nexit 0",
        );
        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();
        let outcome = interpret(&run);
        assert!(!outcome.ok);
        assert_eq!(outcome.failure_code.as_deref(), Some("no_json"));
        assert!(outcome.message.contains("退出码 0"));
        assert!(outcome.message.contains("boom on stderr"));
        assert!(!outcome.message.contains("不该被采信"));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn cli_reports_official_failure_code() {
        let base = temp_base("cli-failure-code");
        let script = fake_claude(
            &base,
            "echo '{\"outcome\":\"failed\",\"failureCode\":\"not_found\",\"message\":\"marketplace 里没有这个插件\"}'\nexit 1",
        );
        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();
        let outcome = interpret(&run);
        assert!(!outcome.ok);
        assert_eq!(outcome.failure_code.as_deref(), Some("not_found"));
        assert_eq!(outcome.message, "marketplace 里没有这个插件");

        // 退出码非零时不看 JSON 里自称的 outcome
        let script = fake_claude(
            &base,
            "echo '{\"outcome\":\"success\",\"message\":\"x\"}'\nexit 3",
        );
        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(!interpret(&run).ok);

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn cli_kills_process_on_timeout() {
        let base = temp_base("cli-timeout");
        let script = fake_claude(&base, "exec sleep 5");
        let started = Instant::now();
        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_millis(300),
        )
        .unwrap();
        assert!(run.timed_out);
        assert!(started.elapsed() < Duration::from_secs(4), "超时应杀掉进程");
        let outcome = interpret(&run);
        assert!(!outcome.ok);
        assert_eq!(outcome.failure_code.as_deref(), Some("timeout"));
        assert!(outcome.message.contains("超时"));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn cli_injects_config_dir_and_isolates_cwd_and_stdin() {
        let base = temp_base("cli-env");
        let target = base.join("target-env");
        let script = fake_claude(
            &base,
            "printf 'env=%s cwd=%s stdin=%s\\n' \"$CLAUDE_CONFIG_DIR\" \"$(pwd)\" \"$([ -t 0 ] && echo tty || echo null)\" >> \"$LOG\"\necho '{\"outcome\":\"success\",\"message\":\"ok\"}'",
        );
        run_claude_with(
            &script,
            &target,
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();

        let calls = read_calls(&base);
        let line = calls
            .iter()
            .find(|line| line.starts_with("env="))
            .expect("应记录到环境与 cwd");
        let (env, rest) = line.trim().split_once(" cwd=").unwrap();
        let (cwd, stdin) = rest.split_once(" stdin=").unwrap();
        assert_eq!(PathBuf::from(env.trim_start_matches("env=")), target);
        assert!(
            !cwd.contains(".claude"),
            "cwd 不得与任何 .claude 有关: {cwd}"
        );
        assert!(cwd.contains("octopus-claude-plugin-cwd"));
        assert!(!Path::new(cwd).exists(), "空的临时 cwd 用完应被清掉");
        assert_eq!(stdin, "null", "stdin 必须置空，不能等确认");

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn cli_drains_large_output_without_deadlock() {
        let base = temp_base("cli-big-output");
        let script = fake_claude(
            &base,
            "yes x | head -c 1048576\necho '{\"outcome\":\"success\",\"message\":\"大输出之后的结果\"}'",
        );
        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();
        let outcome = interpret(&run);
        assert!(outcome.ok);
        assert_eq!(outcome.message, "大输出之后的结果");

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn unsafe_plugin_id_is_skipped_without_running_cli() {
        let base = temp_base("unsafe-id");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@m1", "user"), ("bad id@m1", "user")]),
            M1_GITHUB,
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "bad id@m1"), STATUS_SKIPPED);
        assert_eq!(status_of(&result, "alpha@m1"), STATUS_INSTALLED);
        let calls = read_calls(&base);
        assert!(
            calls.iter().all(|line| !line.contains("bad id")),
            "白名单不通过的标识不得启动子进程: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn marketplace_sources_are_mapped_and_added() {
        let base = temp_base("source-map");
        let main = base.join("main");
        let target = base.join("target");
        let local_mkt = base.join("local-mkt");
        fs::create_dir_all(&local_mkt).unwrap();
        let local_source = local_mkt.display().to_string();
        write_main_env(
            &main,
            &installed_json(&[("alpha@gh", "user"), ("beta@local", "user")]),
            &serde_json::json!({
                "gh": {"source": {"source": "github", "repo": "owner/repo"}},
                "local": {"source": {"source": "directory", "path": local_source}},
            })
            .to_string(),
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert!(result.ok);
        assert_eq!(status_of(&result, "alpha@gh"), STATUS_INSTALLED);
        assert_eq!(status_of(&result, "beta@local"), STATUS_INSTALLED);
        let calls = read_calls(&base);
        assert!(calls
            .iter()
            .any(|line| line == "plugin marketplace add owner/repo --json"));
        assert!(calls
            .iter()
            .any(|line| line == &format!("plugin marketplace add {local_source} --json")));
        assert!(calls
            .iter()
            .any(|line| line == "plugin install alpha@gh --scope user --json -y"));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn target_declared_marketplace_is_not_added_again() {
        let base = temp_base("already-declared");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(target.join("plugins")).unwrap();
        fs::write(
            target.join("plugins/known_marketplaces.json"),
            r#"{"m1":{"source":{"source":"github","repo":"owner/repo"},"installLocation":"/tmp/m1"}}"#,
        )
        .unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@m1"), STATUS_INSTALLED);
        let calls = read_calls(&base);
        assert!(
            calls.iter().all(|line| !line.contains("marketplace add")),
            "目标环境已有同名声明时不得再 add: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn unrestorable_marketplace_source_is_skipped() {
        let base = temp_base("unrestorable");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@weird", "user"), ("beta@missing", "user")]),
            r#"{"weird":{"source":{"source":"url","url":"https://example.com/x"}}}"#,
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@weird"), STATUS_SKIPPED);
        assert_eq!(status_of(&result, "beta@missing"), STATUS_SKIPPED);
        let calls = read_calls(&base);
        assert!(
            calls
                .iter()
                .all(|line| !line.contains("plugin install") && !line.contains("marketplace add")),
            "source 还原不出来时不得启动安装子进程（启动探针的 --version 除外）: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn skip_rules_classify_non_syncable_plugins() {
        let base = temp_base("skip-rules");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[
                ("alpha@m1", "user"),
                ("proj@m1", "project"),
                ("x@synced", "user"),
                ("y@skills-dir", "user"),
                ("z@inline", "user"),
                ("helper@builtin", "user"),
            ]),
            M1_GITHUB,
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@m1"), STATUS_INSTALLED);
        for id in ["proj@m1", "x@synced", "y@skills-dir", "z@inline"] {
            assert_eq!(status_of(&result, id), STATUS_SKIPPED, "{id}");
        }
        assert!(result
            .results
            .iter()
            .all(|item| item.plugin_id != "helper@builtin"));
        let calls = read_calls(&base);
        for id in ["proj@m1", "x@synced", "y@skills-dir", "z@inline"] {
            assert!(calls.iter().all(|line| !line.contains(id)), "{id} 不得执行");
        }

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn repeat_sync_marks_already_installed() {
        let base = temp_base("idempotent");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(&target).unwrap();
        // 假 CLI 模拟官方命令：install 成功后由官方写目标环境的安装记录与 marketplace 声明。
        // 插件目录在 Rust 侧预先建好：子进程不能依赖 PATH 里的外部命令（并行跑全量单测时
        // 别的模块会临时改写进程 PATH）。
        let installed_dir = target.join("plugins/cache/alpha@m1");
        fs::create_dir_all(&installed_dir).unwrap();
        let script = fake_claude(
            &base,
            "if [ \"$1\" = plugin ] && [ \"$2\" = install ]; then\n  printf '{\"version\":2,\"plugins\":{\"%s\":[{\"scope\":\"user\",\"installPath\":\"%s/plugins/cache/%s\",\"version\":\"1.0.0\"}]}}' \"$3\" \"$CLAUDE_CONFIG_DIR\" \"$3\" > \"$CLAUDE_CONFIG_DIR/plugins/installed_plugins.json\"\n  printf '{\"m1\":{\"source\":{\"source\":\"github\",\"repo\":\"owner/repo\"}}}' > \"$CLAUDE_CONFIG_DIR/plugins/known_marketplaces.json\"\nfi\necho '{\"outcome\":\"success\",\"message\":\"ok\"}'",
        );

        let first = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(status_of(&first, "alpha@m1"), STATUS_INSTALLED);
        let before = read_calls(&base).len();

        let second = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(status_of(&second, "alpha@m1"), STATUS_ALREADY);
        assert!(second.ok);
        let calls = read_calls(&base);
        assert!(
            calls[before..]
                .iter()
                .all(|line| !line.contains("plugin install")),
            "已有安装记录时不再重复安装: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn official_already_installed_message_counts_as_already() {
        let base = temp_base("cli-already");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(&target).unwrap();
        // 目标环境有健康的 user 记录但没有 marketplace 声明：不短路，继续走官方安装，
        // 官方回 already installed 时记录健康，仍算「已存在」。
        let installed_dir = target.join("plugins/cache/alpha@m1");
        fs::create_dir_all(&installed_dir).unwrap();
        fs::write(
            target.join("plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"alpha@m1":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                installed_dir.display()
            ),
        )
        .unwrap();
        let script = fake_claude(
            &base,
            r#"echo '{"outcome":"success","message":"Plugin alpha@m1 is already installed (scope: user)"}'"#,
        );

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(status_of(&result, "alpha@m1"), STATUS_ALREADY);
        assert!(result.ok);

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn single_failure_does_not_stop_other_plugins() {
        let base = temp_base("one-failure");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[
                ("alpha@m1", "user"),
                ("beta@m1", "user"),
                ("gamma@m1", "user"),
            ]),
            M1_GITHUB,
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(
            &base,
            "case \"$*\" in\n  *beta@m1*) echo '{\"outcome\":\"failed\",\"failureCode\":\"not_found\",\"message\":\"marketplace 里没有这个插件\"}'; exit 1;;\nesac\necho '{\"outcome\":\"success\",\"message\":\"ok\"}'",
        );

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@m1"), STATUS_INSTALLED);
        assert_eq!(status_of(&result, "gamma@m1"), STATUS_INSTALLED);
        assert_eq!(status_of(&result, "beta@m1"), STATUS_FAILED);
        let beta = result
            .results
            .iter()
            .find(|item| item.plugin_id == "beta@m1")
            .unwrap();
        assert_eq!(beta.failure_code.as_deref(), Some("not_found"));
        assert!(!result.ok);
        assert!(result.message.contains("失败 1 个"));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn unlink_then_failure_then_retry() {
        let base = temp_base("unlink-retry");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@m1", "user"), ("beta@m1", "user")]),
            M1_GITHUB,
        );
        fs::write(main.join("plugins/SENTINEL"), b"sentinel").unwrap();
        fs::create_dir_all(&target).unwrap();
        platform::symlink_dir(&main.join("plugins"), &target.join("plugins")).unwrap();
        let script = fake_claude(
            &base,
            &format!(
                "case \"$*\" in\n  *beta@m1*) [ -f '{}/allow-beta' ] || {{ echo '{{\"outcome\":\"failed\",\"failureCode\":\"not_found\",\"message\":\"仍失败\"}}'; exit 1; }};;\nesac\necho '{{\"outcome\":\"success\",\"message\":\"ok\"}}'",
                base.display()
            ),
        );

        let first = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(first.unlinked_plugin_dir);
        assert_eq!(status_of(&first, "beta@m1"), STATUS_FAILED);
        assert!(first
            .notices
            .iter()
            .any(|notice| notice.contains("已解除与主环境的插件目录共享")));
        assert!(!fs::symlink_metadata(target.join("plugins"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            fs::read(main.join("plugins/SENTINEL")).unwrap(),
            b"sentinel"
        );

        fs::write(base.join("allow-beta"), b"ok").unwrap();
        let second = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(!second.unlinked_plugin_dir, "已经是独立目录时不再解除链接");
        assert_eq!(status_of(&second, "beta@m1"), STATUS_INSTALLED);
        assert!(second.ok);
        assert!(!fs::symlink_metadata(target.join("plugins"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            fs::read(main.join("plugins/SENTINEL")).unwrap(),
            b"sentinel"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn main_env_is_untouched_and_state_files_are_never_written_by_us() {
        let base = temp_base("main-untouched");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@m1", "user"), ("beta@m1", "user")]),
            M1_GITHUB,
        );
        fs::write(main.join("plugins/cache-sentinel"), b"sentinel").unwrap();
        fs::create_dir_all(&target).unwrap();
        platform::symlink_dir(&main.join("plugins"), &target.join("plugins")).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let installed = main.join("plugins/installed_plugins.json");
        let marketplaces = main.join("plugins/known_marketplaces.json");
        let before: Vec<Vec<u8>> = [&installed, &marketplaces]
            .iter()
            .map(|path| fs::read(path).unwrap())
            .collect();
        let mut before_names: Vec<String> = fs::read_dir(main.join("plugins"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        before_names.sort();

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(result.ok);
        assert!(result.unlinked_plugin_dir);

        let after: Vec<Vec<u8>> = [&installed, &marketplaces]
            .iter()
            .map(|path| fs::read(path).unwrap())
            .collect();
        assert_eq!(before, after, "主环境状态文件必须字节不变");
        let mut after_names: Vec<String> = fs::read_dir(main.join("plugins"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        after_names.sort();
        assert_eq!(before_names, after_names, "主环境插件目录内容不得被删");
        assert_eq!(
            fs::read(main.join("plugins/cache-sentinel")).unwrap(),
            b"sentinel"
        );

        // 目标环境的两个状态文件只能由官方命令写；假 CLI 没写，就不该存在
        assert!(!target.join("plugins/installed_plugins.json").exists());
        assert!(!target.join("plugins/known_marketplaces.json").exists());
        assert!(!fs::symlink_metadata(target.join("plugins"))
            .unwrap()
            .file_type()
            .is_symlink());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn default_env_is_rejected_before_anything_is_touched() {
        let base = temp_base("default-reject");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::write(main.join("plugins/SENTINEL"), b"sentinel").unwrap();
        fs::create_dir_all(&target).unwrap();
        platform::symlink_dir(&main.join("plugins"), &target.join("plugins")).unwrap();

        let error = sync_entry(
            true,
            &main,
            &target,
            || -> Result<PathBuf, String> {
                panic!("默认环境必须在动目标环境之前被拒绝")
            },
            Duration::from_secs(5),
        )
        .unwrap_err();

        assert!(error.contains("默认环境"));
        assert!(fs::symlink_metadata(target.join("plugins"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            fs::read(main.join("plugins/SENTINEL")).unwrap(),
            b"sentinel"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_claude_leaves_target_and_link_untouched() {
        let base = temp_base("no-claude");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::write(main.join("plugins/SENTINEL"), b"sentinel").unwrap();
        fs::create_dir_all(&target).unwrap();
        platform::symlink_dir(&main.join("plugins"), &target.join("plugins")).unwrap();

        let error = sync_entry(
            false,
            &main,
            &target,
            || Err("找不到 claude 可执行文件".to_string()),
            Duration::from_secs(5),
        )
        .unwrap_err();

        assert!(error.contains("找不到 claude"));
        assert!(
            fs::symlink_metadata(target.join("plugins"))
                .unwrap()
                .file_type()
                .is_symlink(),
            "找不到 claude 时不得解除链接"
        );
        assert_eq!(
            fs::read(main.join("plugins/SENTINEL")).unwrap(),
            b"sentinel"
        );
        let mut names: Vec<String> = fs::read_dir(&target)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["plugins".to_string()]);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn write_path_never_writes_official_state_files() {
        // 源码守门：写路径里不得出现任何写文件 API，也不得出现 marketplace remove。
        let source = include_str!("claude_plugins.rs");
        let region = source.split("#[cfg(test)]").next().unwrap();
        let region = region
            .split(WRITE_PATH_MARKER)
            .nth(1)
            .expect("写路径标记必须存在");
        assert!(region.contains("run_claude_with"), "应扫到写路径源码段");
        let code = region
            .lines()
            .map(str::trim)
            .filter(|line| {
                !line.starts_with("//") && !line.starts_with("/*") && !line.starts_with('*')
            })
            .collect::<Vec<_>>()
            .join("\n");
        for needle in [
            "fs::write",
            "fs::copy",
            "File::create",
            "OpenOptions",
            "write_all",
            "remove_dir_all",
            "\"remove\"",
        ] {
            assert!(!code.contains(needle), "写路径不得出现 {needle}");
        }
    }

    /* ===== 2.9：marketplace source 按类型分开校验 ===== */

    #[test]
    fn github_source_keeps_strict_charset() {
        assert!(
            validate_marketplace_source(&MarketplaceSource::Github("owner/repo".into())).is_ok()
        );
        for bad in [
            "owner/re po",
            "owner\\repo",
            "-owner/repo",
            "owner/../repo",
            "owner/repo;rm",
            "owner/repo\nx",
        ] {
            assert!(
                validate_marketplace_source(&MarketplaceSource::Github(bad.into())).is_err(),
                "{bad:?} 应被拒绝"
            );
        }
    }

    #[test]
    fn local_path_source_validation_rules() {
        let base = temp_base("path-rules");
        let dir = base.join("real-mkt");
        fs::create_dir_all(&dir).unwrap();
        let file = base.join("not-a-dir");
        fs::write(&file, b"x").unwrap();
        fs::create_dir_all(base.join("a/b")).unwrap();

        let ok = dir.display().to_string();
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath(ok.clone())).is_ok());

        // 不存在
        let missing = base.join("missing").display().to_string();
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath(missing)).is_err());

        // 存在但不是目录
        let not_dir = file.display().to_string();
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath(not_dir)).is_err());

        // 含 `..`：即使能解析到真实目录也必须拒
        let traversal = format!("{}/a/../a/b", base.display());
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath(traversal)).is_err());
        let win_traversal = format!("{}\\a\\..\\a\\b", base.display());
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath(win_traversal)).is_err());

        // 以开关前缀开头
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath("-mkt".into())).is_err());

        // 控制字符
        assert!(
            validate_marketplace_source(&MarketplaceSource::LocalPath(format!("{ok}\n"))).is_err()
        );

        let _ = fs::remove_dir_all(&base);
    }

    /// 目录名同时含 `%` 与 `"`：Unix 上完全合法，std 1.96 对批处理参数里的这两个字符
    /// 也有专门处理（`"` 双写转义、`%` 走 `%%cd:~,%`），所以校验层不得拒绝。
    #[test]
    fn local_path_source_allows_percent_and_quote_in_dir_name() {
        let base = temp_base("percent-quote");
        let dir = base.join("50% off \"promo\" mkt");
        fs::create_dir_all(&dir).unwrap();
        let source = dir.display().to_string();
        assert!(source.contains('%') && source.contains('"'));
        assert!(
            validate_marketplace_source(&MarketplaceSource::LocalPath(source)).is_ok(),
            "含 % 与 \" 的真实目录不得被拒绝"
        );

        let _ = fs::remove_dir_all(&base);
    }

    /// 只清我们自己的临时目录：嵌套文件要删干净，软链只删链接本身，
    /// 不是我们的目录（不在 temp_dir 或前缀不符）一根汗毛都不动。
    #[test]
    fn own_temp_dir_cleanup_is_bounded_and_never_follows_symlinks() {
        let base = temp_base("own-temp");
        let outside = base.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("KEEP"), b"keep").unwrap();

        let own =
            std::env::temp_dir().join(format!("{OWN_TEMP_PREFIX}{}-cleanup", std::process::id()));
        let _ = fs::remove_dir_all(&own);
        fs::create_dir_all(own.join("sub/deeper")).unwrap();
        fs::write(own.join("a.txt"), b"a").unwrap();
        fs::write(own.join("sub/b.txt"), b"b").unwrap();
        fs::write(own.join("sub/deeper/c.txt"), b"c").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, own.join("link")).unwrap();

        remove_own_temp_dir(&own);
        assert!(!own.exists(), "自己的临时目录必须被清干净");
        assert_eq!(
            fs::read(outside.join("KEEP")).unwrap(),
            b"keep",
            "软链只删链接本身，不得穿透到外部目录"
        );

        // 不是我们的目录：不得动。
        let foreign_name = base.join("not-ours");
        fs::create_dir_all(&foreign_name).unwrap();
        fs::write(foreign_name.join("KEEP"), b"keep").unwrap();
        remove_own_temp_dir(&foreign_name);
        assert!(foreign_name.join("KEEP").exists(), "非本前缀目录不得动");

        // 名字带前缀但不在临时根下：不得动（用假根验证，不往用户环境写目录）。
        let own_again = std::env::temp_dir().join(format!(
            "{OWN_TEMP_PREFIX}{}-outside-root",
            std::process::id()
        ));
        fs::create_dir_all(&own_again).unwrap();
        fs::write(own_again.join("KEEP"), b"keep").unwrap();
        remove_own_temp_dir_in(&own_again, Path::new("/nonexistent-temp-root"));
        assert!(own_again.join("KEEP").exists(), "不在临时根下的目录不得动");

        let _ = fs::remove_dir_all(&own_again);
        let _ = fs::remove_dir_all(&base);
    }

    /// 同步结束后探针目录不能留在系统临时目录里。
    ///
    /// 假 claude 在 `--version` 时把探针目录（`CLAUDE_CONFIG_DIR`）路径记下来并往里落文件：
    /// 非递归删除会静默失败并永久残留。断言只看这个具体目录，不扫整个 temp_dir
    /// （并行单测会各自建同名目录，扫全局必然误报）。
    #[cfg(unix)]
    #[test]
    fn probe_temp_dir_is_gone_after_sync() {
        let base = temp_base("probe-cleanup");
        let main = base.join("main");
        let target = base.join("target");
        let probe_note = base.join("probe-dir.txt");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(
            &base,
            &format!(
                "if [ \"$1\" = --version ]; then\n  printf '%s' \"$CLAUDE_CONFIG_DIR\" > '{note}'\n  printf 'x' > \"$CLAUDE_CONFIG_DIR/settings.json\"\n  mkdir -p \"$CLAUDE_CONFIG_DIR/plugins\"\nfi\necho '{{\"outcome\":\"success\",\"message\":\"ok\"}}'",
                note = probe_note.display()
            ),
        );

        let _ = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        let probe_dir = fs::read_to_string(&probe_note).expect("假 claude 应记下探针目录");
        let probe_dir = probe_dir.trim();
        assert!(!probe_dir.is_empty());
        assert!(
            !Path::new(probe_dir).exists(),
            "探针目录必须被清干净（即使 claude 往里落了文件）: {probe_dir}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn local_path_source_allows_windows_style_existing_dir() {
        let base = temp_base("win-style-path");
        let main = base.join("main");
        let target = base.join("target");
        // Unix 上 `\` 与 `:` 是合法文件名字符，造一个「Windows 风格」的目录名验证口径
        let mkt = base.join("C:\\mkt-win");
        fs::create_dir_all(&mkt).unwrap();
        let source = mkt.display().to_string();
        assert!(source.contains('\\') && source.contains(':'));
        write_main_env(
            &main,
            &installed_json(&[("alpha@local", "user")]),
            &serde_json::json!({
                "local": {"source": {"source": "directory", "path": source}},
            })
            .to_string(),
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert!(result.ok);
        assert_eq!(status_of(&result, "alpha@local"), STATUS_INSTALLED);
        let calls = read_calls(&base);
        assert!(calls
            .iter()
            .any(|line| line == &format!("plugin marketplace add {source} --json")));

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(windows)]
    #[test]
    fn local_path_source_allows_real_windows_drive_path() {
        let base = temp_base("win-drive-path");
        let source = base.display().to_string();
        assert!(source.contains(':') && source.contains('\\'));
        assert!(validate_marketplace_source(&MarketplaceSource::LocalPath(source)).is_ok());
        let _ = fs::remove_dir_all(&base);
    }

    /// 含空格与 `&` 的本地路径 source 必须作为**一个**独立参数到达 CLI。
    ///
    /// 历史上把 `.cmd` 包成 `cmd.exe /C` 时，4 个引号会触发 cmd 老行为把命令行拆碎，
    /// `&` 还会被当成命令分隔符；现在 `.cmd` 直接交给 std（按 cmd 规则转义）。
    #[cfg(windows)]
    #[test]
    fn local_path_source_with_space_and_ampersand_stays_one_argument() {
        let base = temp_base("win-space-amp");
        let main = base.join("main");
        let target = base.join("target");
        let mkt = base.join("my mkt & co");
        fs::create_dir_all(&mkt).unwrap();
        let source = mkt.display().to_string();
        assert!(source.contains(' ') && source.contains('&'));
        write_main_env(
            &main,
            &installed_json(&[("alpha@local", "user")]),
            &serde_json::json!({
                "local": {"source": {"source": "directory", "path": source}},
            })
            .to_string(),
        );
        fs::create_dir_all(&target).unwrap();

        // 假 claude 写成 .cmd：把第 4 个参数落盘（加引号免得 & 被 cmd 当分隔符），
        // 再往 stdout 打一行 JSON 结果。
        let script = base.join("claude.cmd");
        let log = base.join("args.log");
        fs::write(
            &script,
            format!(
                "@echo off\r\n>\"{}\" echo \"%4\"\r\necho {{\"outcome\":\"success\",\"message\":\"ok\"}}\r\n",
                log.display()
            ),
        )
        .unwrap();

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@local"), STATUS_INSTALLED);
        let logged = fs::read_to_string(&log).unwrap();
        assert!(
            logged
                .lines()
                .any(|line| line.trim() == format!("\"{source}\"")),
            "source 必须整条到达 CLI，不能被拆开: {logged:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn invalid_local_path_sources_skip_without_running_cli() {
        let base = temp_base("path-reject");
        let main = base.join("main");
        let target = base.join("target");
        fs::create_dir_all(base.join("a/b")).unwrap();
        let file = base.join("not-a-dir");
        fs::write(&file, b"x").unwrap();
        let missing = base.join("missing").display().to_string();
        let not_dir = file.display().to_string();
        let traversal = format!("{}/a/../a/b", base.display());

        write_main_env(
            &main,
            &installed_json(&[
                ("a@missing", "user"),
                ("b@file", "user"),
                ("c@trav", "user"),
                ("d@dash", "user"),
            ]),
            &serde_json::json!({
                "missing": {"source": {"source": "directory", "path": missing}},
                "file": {"source": {"source": "file", "path": not_dir}},
                "trav": {"source": {"source": "directory", "path": traversal}},
                "dash": {"source": {"source": "directory", "path": "-mkt"}},
            })
            .to_string(),
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        for id in ["a@missing", "b@file", "c@trav", "d@dash"] {
            assert_eq!(status_of(&result, id), STATUS_SKIPPED, "{id}");
        }
        let calls = read_calls(&base);
        assert!(
            calls
                .iter()
                .all(|line| !line.contains("plugin install") && !line.contains("marketplace add")),
            "source 校验不通过时不得启动安装子进程（启动探针的 --version 除外）: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn github_source_with_illegal_chars_skips_without_running_cli() {
        let base = temp_base("github-strict");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@gh", "user")]),
            &serde_json::json!({
                "gh": {"source": {"source": "github", "repo": "owner/re po"}},
            })
            .to_string(),
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@gh"), STATUS_SKIPPED);
        let calls = read_calls(&base);
        assert!(
            calls
                .iter()
                .all(|line| !line.contains("plugin install") && !line.contains("marketplace add")),
            "github 源含非法字符时不得启动安装子进程（启动探针的 --version 除外）: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn already_installed_wins_over_unusable_source() {
        let base = temp_base("already-vs-source");
        let main = base.join("main");
        let target = base.join("target");
        let missing = base.join("missing").display().to_string();
        write_main_env(
            &main,
            &installed_json(&[("alpha@local", "user")]),
            &serde_json::json!({
                "local": {"source": {"source": "directory", "path": missing}},
            })
            .to_string(),
        );
        fs::create_dir_all(target.join("plugins")).unwrap();
        // 记录必须真的健康（user 范围 + 目录在 + 落在本环境插件根内），且目标环境已声明
        // 该 marketplace，才算「已存在」；否则会继续走官方安装去修记录。
        let installed_dir = target.join("plugins/cache/alpha@local");
        fs::create_dir_all(&installed_dir).unwrap();
        fs::write(
            target.join("plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"alpha@local":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                installed_dir.display()
            ),
        )
        .unwrap();
        fs::write(
            target.join("plugins/known_marketplaces.json"),
            r#"{"local":{"source":{"source":"directory","path":"/tmp/whatever"}}}"#,
        )
        .unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@local"), STATUS_ALREADY);
        assert!(result.ok);
        let calls = read_calls(&base);
        assert!(
            calls
                .iter()
                .all(|line| !line.contains("plugin install") && !line.contains("marketplace add")),
            "记录健康时不得因为主环境 source 不可用而启动安装子进程: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn healthy_record_wins_over_unrestorable_source() {
        let base = temp_base("healthy-vs-unrestorable");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@weird", "user")]),
            r#"{"weird":{"source":{"source":"url","url":"https://example.com/x"}}}"#,
        );
        fs::create_dir_all(target.join("plugins")).unwrap();
        let installed_dir = target.join("plugins/cache/alpha@weird");
        fs::create_dir_all(&installed_dir).unwrap();
        fs::write(
            target.join("plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"alpha@weird":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                installed_dir.display()
            ),
        )
        .unwrap();
        fs::write(
            target.join("plugins/known_marketplaces.json"),
            r#"{"weird":{"source":{"source":"url","url":"https://example.com/x"}}}"#,
        )
        .unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@weird"), STATUS_ALREADY);
        assert!(result.ok);
        let calls = read_calls(&base);
        assert!(
            calls
                .iter()
                .all(|line| !line.contains("plugin install") && !line.contains("marketplace add")),
            "记录健康时主环境 source 还原不出来也不得降级成跳过: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn healthy_record_but_target_declaration_missing_reports_the_real_reason() {
        let base = temp_base("healthy-no-decl");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@weird", "user")]),
            r#"{"weird":{"source":{"source":"url","url":"https://example.com/x"}}}"#,
        );
        fs::create_dir_all(target.join("plugins")).unwrap();
        // 记录健康，但目标环境没有这个 marketplace 的声明；主环境 source 也还原不出来。
        let installed_dir = target.join("plugins/cache/alpha@weird");
        fs::create_dir_all(&installed_dir).unwrap();
        fs::write(
            target.join("plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"alpha@weird":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                installed_dir.display()
            ),
        )
        .unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@weird"), STATUS_SKIPPED);
        let item = result
            .results
            .iter()
            .find(|item| item.plugin_id == "alpha@weird")
            .unwrap();
        assert!(
            item.message
                .contains("目标环境缺少 marketplace「weird」的声明")
                && item.message.contains("插件可能无法加载")
                && item.message.contains("claude plugin marketplace add"),
            "降级必须写明真实原因与手工修复办法: {}",
            item.message
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn unhealthy_record_is_not_short_circuited_and_gets_repaired() {
        let base = temp_base("unhealthy-repair");
        let main = base.join("main");
        let target = base.join("target");
        let foreign = base.join("foreign/plugins/cache/alpha@m1");
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("SENTINEL"), b"sentinel").unwrap();
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(target.join("plugins")).unwrap();
        // 假安装：记录指向另一个环境（旧版 full 克隆留下的形态）
        fs::write(
            target.join("plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"alpha@m1":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                foreign.display()
            ),
        )
        .unwrap();
        // 假 CLI 模拟官方：把记录修成本环境路径（插件目录在 Rust 侧预先建好）
        fs::create_dir_all(target.join("plugins/cache/alpha@m1")).unwrap();
        let script = fake_claude(
            &base,
            "if [ \"$1\" = plugin ] && [ \"$2\" = install ]; then\n  printf '{\"version\":2,\"plugins\":{\"%s\":[{\"scope\":\"user\",\"installPath\":\"%s/plugins/cache/%s\",\"version\":\"1.0.0\"}]}}' \"$3\" \"$CLAUDE_CONFIG_DIR\" \"$3\" > \"$CLAUDE_CONFIG_DIR/plugins/installed_plugins.json\"\nfi\necho '{\"outcome\":\"success\",\"message\":\"ok\"}'",
        );

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@m1"), STATUS_INSTALLED);
        let calls = read_calls(&base);
        assert!(
            calls.iter().any(|line| line.contains("plugin install")),
            "记录不健康时不得短路成「已存在」，必须走官方安装: {calls:?}"
        );
        assert_eq!(
            fs::read(foreign.join("SENTINEL")).unwrap(),
            b"sentinel",
            "官方修复不得碰被指向的其它环境目录"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn unhealthy_record_with_official_already_installed_is_failed() {
        let base = temp_base("unhealthy-already");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(target.join("plugins")).unwrap();
        // 记录在、目录不存在（坏安装），官方却回 already installed：不能算成功。
        fs::write(
            target.join("plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"alpha@m1":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                target.join("plugins/cache/alpha@m1").display()
            ),
        )
        .unwrap();
        let script = fake_claude(
            &base,
            r#"echo '{"outcome":"success","message":"Plugin \"alpha@m1\" is already installed (scope: user)"}'"#,
        );

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert_eq!(status_of(&result, "alpha@m1"), STATUS_FAILED);
        let item = result
            .results
            .iter()
            .find(|item| item.plugin_id == "alpha@m1")
            .unwrap();
        assert_eq!(item.failure_code.as_deref(), Some("record_unhealthy"));
        assert!(item.message.contains("需要手工清理这条记录"));
        assert!(!result.ok);

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn claude_that_cannot_start_leaves_target_and_link_untouched() {
        let base = temp_base("claude-not-startable");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::write(main.join("plugins/SENTINEL"), b"sentinel").unwrap();
        fs::create_dir_all(&target).unwrap();
        platform::symlink_dir(&main.join("plugins"), &target.join("plugins")).unwrap();

        // 文件存在但没有执行位：locate 会放行，探针必须拦住。
        let script = base.join("claude-noexec");
        fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o644);
            fs::set_permissions(&script, perms).unwrap();
        }

        let error = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(5),
        )
        .unwrap_err();

        assert!(error.contains("未对目标环境做任何改动"), "{error}");
        assert!(
            fs::symlink_metadata(target.join("plugins"))
                .unwrap()
                .file_type()
                .is_symlink(),
            "claude 起不来时不得解除链接"
        );
        assert_eq!(
            fs::read(main.join("plugins/SENTINEL")).unwrap(),
            b"sentinel"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn claude_exiting_non_zero_leaves_target_and_link_untouched() {
        let base = temp_base("claude-nonzero");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::write(main.join("plugins/SENTINEL"), b"sentinel").unwrap();
        fs::create_dir_all(&target).unwrap();
        platform::symlink_dir(&main.join("plugins"), &target.join("plugins")).unwrap();
        let script = fake_claude(&base, "echo 'boom' >&2\nexit 3");

        let error = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(5),
        )
        .unwrap_err();

        assert!(error.contains("未对目标环境做任何改动"), "{error}");
        assert!(
            fs::symlink_metadata(target.join("plugins"))
                .unwrap()
                .file_type()
                .is_symlink(),
            "claude 退出码非零时不得解除链接"
        );
        assert_eq!(
            fs::read(main.join("plugins/SENTINEL")).unwrap(),
            b"sentinel"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn notices_declare_enabled_state_is_not_guaranteed() {
        let base = temp_base("notices");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(&main, &installed_json(&[("alpha@m1", "user")]), M1_GITHUB);
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_entry(
            false,
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
        )
        .unwrap();

        assert!(
            result
                .notices
                .iter()
                .any(|notice| notice.contains("启用状态") && notice.contains("不保证")),
            "结果必须声明不承诺启用状态与主环境一致: {:?}",
            result.notices
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn total_budget_exhaustion_skips_remaining_and_can_retry() {
        let base = temp_base("budget");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@m1", "user"), ("beta@m1", "user")]),
            M1_GITHUB,
        );
        fs::create_dir_all(&target).unwrap();
        // 第一条命令慢到被预算掐断（用绝对路径的 sleep：并行跑全量单测时别的模块会临时改写进程 PATH）
        let script = fake_claude(
            &base,
            "case \"$*\" in\n  *alpha@m1*) /bin/sleep 5;;\nesac\necho '{\"outcome\":\"success\",\"message\":\"ok\"}'",
        );

        let first = sync_plugins_with_budget(
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
            Duration::from_secs(3),
        )
        .unwrap();

        // 核心不变量：没起过命令的条目只能记 skipped，绝不能记 failed / timeout；
        // 起了命令但被预算掐断的才记 failed。「已处理 x/y」与 ok 跟着这个口径走。
        let calls = read_calls(&base);
        for item in &first.results {
            let started_command = calls.iter().any(|line| line.contains(&item.plugin_id));
            if item.status == STATUS_FAILED {
                assert!(
                    started_command,
                    "没起过命令的条目不得记 failed（会把 ok 打成 false）: {item:?}"
                );
            }
            if item.status == STATUS_SKIPPED && item.message.contains("总时长超限") {
                assert!(
                    !started_command,
                    "预算耗尽后不得再为剩余插件起命令: {item:?} / {calls:?}"
                );
            }
        }
        assert_eq!(
            first.ok,
            !first
                .results
                .iter()
                .any(|item| item.status == STATUS_FAILED)
        );
        let budget_skipped = first
            .results
            .iter()
            .filter(|item| item.status == STATUS_SKIPPED && item.message.contains("总时长超限"))
            .count();
        assert!(
            first
                .message
                .contains(&format!("已处理 {}/2", 2 - budget_skipped)),
            "{}",
            first.message
        );
        assert!(
            !calls.iter().any(|line| line.contains("beta@m1")),
            "预算耗尽后不得再为剩余插件起命令: {calls:?}"
        );

        // 预算充足时重试能补齐
        let second = sync_plugins_with_budget(
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(status_of(&second, "beta@m1"), STATUS_INSTALLED);

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn zero_budget_skips_everything_without_spawning_any_command() {
        let base = temp_base("zero-budget");
        let main = base.join("main");
        let target = base.join("target");
        write_main_env(
            &main,
            &installed_json(&[("alpha@m1", "user"), ("beta@m1", "user")]),
            M1_GITHUB,
        );
        fs::create_dir_all(&target).unwrap();
        let script = fake_claude(&base, "echo '{\"outcome\":\"success\",\"message\":\"ok\"}'");

        let result = sync_plugins_with_budget(
            &main,
            &target,
            || Ok(script.clone()),
            Duration::from_secs(30),
            Duration::ZERO,
        )
        .unwrap();

        for id in ["alpha@m1", "beta@m1"] {
            assert_eq!(status_of(&result, id), STATUS_SKIPPED, "{id}");
        }
        assert!(result.ok, "没来得及执行不得把 ok 打成 false");
        assert!(result.message.contains("已处理 0/2"), "{}", result.message);
        let calls = read_calls(&base);
        assert!(
            calls
                .iter()
                .all(|line| !line.contains("plugin install") && !line.contains("marketplace add")),
            "预算为 0 时不得起任何安装子进程（启动探针的 --version 除外）: {calls:?}"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn normal_exit_also_kills_the_process_group() {
        let base = temp_base("normal-exit-group");
        // claude 正常退出（打一行 JSON 后 exit 0），但留下一个继承 stdout 的后台进程。
        // 不杀组的话：读线程永远等不到 EOF，stdout 当空 → 误报 no_json + 线程泄漏。
        let script = fake_claude(
            &base,
            "(/bin/sleep 30) &\necho '{\"outcome\":\"success\",\"message\":\"ok\"}'\nexit 0",
        );

        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_secs(30),
        )
        .unwrap();

        assert!(!run.timed_out);
        assert_eq!(run.exit_code, Some(0));
        let outcome = interpret(&run);
        assert!(
            outcome.ok,
            "正常退出必须拿到 JSON，不能误报 no_json: {}",
            outcome.message
        );
        assert_eq!(outcome.failure_code, None);

        // 后代必须已经被整组 kill 掉。
        std::thread::sleep(Duration::from_millis(300));
        let leftovers = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("ps -Ao command= | grep -c '[s]leep 30' || true")
            .output()
            .unwrap();
        let count = String::from_utf8_lossy(&leftovers.stdout)
            .trim()
            .to_string();
        assert_eq!(count, "0", "正常退出后必须连 claude 派生的后台进程一起杀掉");

        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_the_whole_process_group() {
        let base = temp_base("kill-group");
        let marker = base.join("orphan-alive");
        // 后台进程握着 stdout 并在 3s 后落一个标记文件：只杀直接子进程时它会留下来。
        // 用绝对路径的 sleep 与 shell 重定向，不依赖 PATH 里的外部命令。
        let script = fake_claude(
            &base,
            &format!(
                "(/bin/sleep 3; : > '{marker}') &\n/bin/sleep 30",
                marker = marker.display()
            ),
        );

        let run = run_claude_with(
            &script,
            &base.join("env"),
            &["plugin", "install", "alpha@m1"],
            Duration::from_millis(500),
        )
        .unwrap();
        assert!(run.timed_out);

        std::thread::sleep(Duration::from_millis(3600));
        assert!(
            !marker.exists(),
            "超时后必须连 claude 派生的后台进程一起杀掉，否则它会继续写目标环境"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn nested_known_marketplaces_shape_is_supported() {
        let base = temp_base("nested-marketplaces");
        let env = base.join("env");
        fs::create_dir_all(env.join("plugins")).unwrap();
        fs::write(
            env.join("plugins/known_marketplaces.json"),
            r#"{"version":1,"marketplaces":{"m1":{"source":{"source":"github","repo":"owner/repo"}}}}"#,
        )
        .unwrap();

        let declarations = read_marketplace_declarations(&env);
        assert!(declarations.contains_key("m1"));
        assert!(!declarations.contains_key("marketplaces"));
        assert!(marketplace_source(declarations.get("m1").unwrap()).is_some());

        let _ = fs::remove_dir_all(&base);
    }
}
