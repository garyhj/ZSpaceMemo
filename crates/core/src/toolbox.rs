use crate::error::{AppError, AppResult};
use crate::provider::fnos_cli::FnosCliProvider;
use crate::provider::official_cli::OfficialCliNotebookProvider;
use crate::storage::LocalStorage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NasVendor {
    ZSpace,
    Fnos,
}

impl NasVendor {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "fnos" => Self::Fnos,
            _ => Self::ZSpace,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ZSpace => "zspace",
            Self::Fnos => "fnos",
        }
    }
}

const MAX_UPLOAD_FILES_PER_BATCH: usize = 500;
const MAX_UPLOAD_DIR_DEPTH: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NasEventNotice {
    pub id: String,
    pub title: String,
    pub body: String,
    pub level: String,
    pub time: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemOverview {
    pub system: Option<Value>,
    pub storage: Option<Value>,
    pub disk: Option<Value>,
    pub smart: Option<Value>,
    pub backup: Option<Value>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteMkdirOp {
    pub parent: String,
    pub name: String,
    pub full_remote_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedUploadFile {
    pub local_path: PathBuf,
    pub display_name: String,
    pub dest_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadPlan {
    pub directories: Vec<RemoteMkdirOp>,
    pub files: Vec<PlannedUploadFile>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadBatchProgress {
    pub batch_id: String,
    pub job_id: String,
    pub name: String,
    pub local_path: String,
    pub dest_dir: String,
    pub status: String,
    pub error: Option<String>,
    pub current: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadBatchSummary {
    pub batch_id: String,
    pub total_files: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub created_dirs: usize,
    pub skipped_count: usize,
}

fn should_ignore_junk_name(name: &str) -> bool {
    matches!(
        name,
        ".DS_Store" | "Thumbs.db" | "desktop.ini" | "._.DS_Store"
    )
}

fn is_nas_entry_dir(val: &Value) -> bool {
    for key in ["is_dir", "isDir", "dir", "is_folder", "isFolder"] {
        if let Some(v) = val.get(key) {
            if let Some(b) = v.as_bool() {
                return b;
            }
            if let Some(n) = v.as_i64() {
                return n == 1;
            }
            if let Some(s) = v.as_str() {
                let lower = s.trim().to_ascii_lowercase();
                return matches!(lower.as_str(), "1" | "true" | "yes" | "dir" | "folder");
            }
        }
    }
    let ftype = val
        .get("ftype")
        .or_else(|| val.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    matches!(ftype.as_str(), "dir" | "folder")
}

fn extract_dir_children(val: &Value, base_dir: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let arr = extract_array(val, &["list", "files", "items", "data", "rows"]);
    let base = base_dir.trim_end_matches('/');
    for item in arr {
        if !is_nas_entry_dir(item) {
            continue;
        }
        let Some(name) = pick_str(item, &["name", "file_name", "filename"]) else {
            continue;
        };
        let path = pick_str(item, &["path", "file_path", "full_path"])
            .unwrap_or_else(|| format!("{base}/{name}"));
        map.insert(name, path);
    }
    map
}

fn walk_dir_for_upload(
    local_dir: &Path,
    remote_dir: &str,
    rel_prefix: &str,
    depth: usize,
    seen_dirs: &mut BTreeSet<String>,
    plan: &mut UploadPlan,
) -> AppResult<()> {
    if depth > MAX_UPLOAD_DIR_DEPTH {
        plan.skipped.push(format!(
            "超过最大目录层级({MAX_UPLOAD_DIR_DEPTH}): {}",
            local_dir.display()
        ));
        return Ok(());
    }
    let rd = std::fs::read_dir(local_dir)
        .map_err(|e| AppError::Validation(format!("读取目录失败 {}: {e}", local_dir.display())))?;
    let mut entries: Vec<std::fs::DirEntry> = Vec::new();
    for res in rd {
        let entry = res.map_err(|e| {
            AppError::Validation(format!("遍历目录失败 {}: {e}", local_dir.display()))
        })?;
        entries.push(entry);
    }
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if should_ignore_junk_name(&name) {
            continue;
        }
        let meta = std::fs::symlink_metadata(&path).map_err(|e| {
            AppError::Validation(format!("读取文件属性失败 {}: {e}", path.display()))
        })?;
        if meta.file_type().is_symlink() {
            plan.skipped
                .push(format!("跳过符号链接: {}", path.display()));
            continue;
        }
        if meta.is_dir() {
            let child_remote = format!("{}/{name}", remote_dir.trim_end_matches('/'));
            if seen_dirs.insert(child_remote.clone()) {
                plan.directories.push(RemoteMkdirOp {
                    parent: remote_dir.to_string(),
                    name: name.clone(),
                    full_remote_dir: child_remote.clone(),
                });
            }
            let child_rel = format!("{rel_prefix}/{name}");
            walk_dir_for_upload(&path, &child_remote, &child_rel, depth + 1, seen_dirs, plan)?;
        } else if meta.is_file() {
            if plan.files.len() >= MAX_UPLOAD_FILES_PER_BATCH {
                return Err(AppError::Validation(format!(
                    "单次最多批量上传 {MAX_UPLOAD_FILES_PER_BATCH} 个文件，请分批拖入"
                )));
            }
            plan.files.push(PlannedUploadFile {
                local_path: path,
                display_name: format!("{rel_prefix}/{name}"),
                dest_dir: remote_dir.to_string(),
            });
        }
    }
    Ok(())
}

/// Build a deterministic top-down directory creation and file upload plan from local files/folders.
pub fn build_upload_plan<P: AsRef<Path>>(
    input_paths: &[P],
    remote_base_dir: &str,
) -> AppResult<UploadPlan> {
    let base = remote_base_dir.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(AppError::Validation("目标上传目录不能为空".into()));
    }
    let mut plan = UploadPlan {
        directories: Vec::new(),
        files: Vec::new(),
        skipped: Vec::new(),
    };
    let mut seen_dirs = BTreeSet::new();

    for raw in input_paths {
        let path = raw.as_ref();
        let meta = std::fs::symlink_metadata(path).map_err(|e| {
            AppError::Validation(format!("本地路径不可访问 {}: {e}", path.display()))
        })?;
        if meta.file_type().is_symlink() {
            plan.skipped
                .push(format!("跳过符号链接: {}", path.display()));
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| AppError::Validation(format!("无效文件名: {}", path.display())))?
            .to_string();
        if meta.is_dir() {
            let child_remote = format!("{base}/{name}");
            if seen_dirs.insert(child_remote.clone()) {
                plan.directories.push(RemoteMkdirOp {
                    parent: base.to_string(),
                    name: name.clone(),
                    full_remote_dir: child_remote.clone(),
                });
            }
            walk_dir_for_upload(path, &child_remote, &name, 1, &mut seen_dirs, &mut plan)?;
        } else if meta.is_file() {
            if plan.files.len() >= MAX_UPLOAD_FILES_PER_BATCH {
                return Err(AppError::Validation(format!(
                    "单次最多批量上传 {MAX_UPLOAD_FILES_PER_BATCH} 个文件，请分批拖入"
                )));
            }
            plan.files.push(PlannedUploadFile {
                local_path: path.to_path_buf(),
                display_name: name,
                dest_dir: base.to_string(),
            });
        } else {
            plan.skipped
                .push(format!("跳过非常规文件: {}", path.display()));
        }
    }

    Ok(plan)
}

/// Multi-NAS toolbox adapter supporting both official `zspace-cli` and `fnos-cli`
/// (File Drop/Search, NAS Status & Events, Docker Dashboard, Downloader).
pub struct ToolboxService {
    provider: Arc<OfficialCliNotebookProvider>,
    fnos: Arc<FnosCliProvider>,
    storage: Arc<LocalStorage>,
    active_nas: RwLock<NasVendor>,
}

impl ToolboxService {
    pub fn new(
        provider: Arc<OfficialCliNotebookProvider>,
        fnos: Arc<FnosCliProvider>,
        storage: Arc<LocalStorage>,
        initial_nas: NasVendor,
    ) -> Self {
        Self {
            provider,
            fnos,
            storage,
            active_nas: RwLock::new(initial_nas),
        }
    }

    pub fn active_nas(&self) -> NasVendor {
        *self.active_nas.read().unwrap()
    }

    pub fn set_active_nas(&self, vendor: NasVendor) {
        *self.active_nas.write().unwrap() = vendor;
    }

    fn is_read_only(&self, vendor: NasVendor) -> bool {
        let cfg = self.storage.load_settings().unwrap_or_default();
        match vendor {
            NasVendor::ZSpace => cfg.zspace_read_only,
            NasVendor::Fnos => cfg.fnos_read_only,
        }
    }

    fn guard_write(&self, module: &str, action: &str, target: &str) -> AppResult<NasVendor> {
        let vendor = self.active_nas();
        if self.is_read_only(vendor) {
            let label = if vendor == NasVendor::Fnos {
                "飞牛 fnOS"
            } else {
                "极空间 NAS"
            };
            let msg = format!(
                "{label} 已开启「只读巡检模式」，已拦截写操作（{module}.{action}）。如需放开写权限，请在设置中关闭只读模式。"
            );
            let _ = self.storage.insert_audit_log(
                vendor.as_str(),
                module,
                action,
                target,
                "blocked",
                0,
                Some(&msg),
            );
            return Err(AppError::Validation(msg));
        }
        Ok(vendor)
    }

    fn record_audit<T>(
        &self,
        vendor: NasVendor,
        module: &str,
        action: &str,
        target: &str,
        started: std::time::Instant,
        res: AppResult<T>,
    ) -> AppResult<T> {
        let ms = started.elapsed().as_millis() as u64;
        match &res {
            Ok(_) => {
                let _ = self.storage.insert_audit_log(
                    vendor.as_str(),
                    module,
                    action,
                    target,
                    "ok",
                    ms,
                    None,
                );
            }
            Err(e) => {
                let err_s = e.to_string();
                let _ = self.storage.insert_audit_log(
                    vendor.as_str(),
                    module,
                    action,
                    target,
                    "error",
                    ms,
                    Some(&err_s),
                );
            }
        }
        res
    }

    /// Concurrently patrol both ZSpace (`bj-nas`) and fnOS (`zz-nas`) without mutating `active_nas`.
    pub async fn run_dual_nas_patrol(&self) -> AppResult<crate::patrol::DualNasPatrolReport> {
        let cfg = self.storage.load_settings().unwrap_or_default();
        let warn_pct = cfg.patrol_storage_warn_pct;
        let min_free_gb = cfg.patrol_min_free_gb;
        let fnos_configured = cfg
            .fnos_host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();

        let zs_fut = async {
            let started = std::time::Instant::now();
            let p_sys = serde_json::to_string(&json!({
                "fields": ["basic", "cpu", "memory", "fan", "network", "disk"],
                "include_polling": true
            }))
            .unwrap_or_else(|_| "{}".into());
            let p_disk = serde_json::to_string(&json!({
                "include": ["mounts", "statics"]
            }))
            .unwrap_or_else(|_| "{}".into());
            let p_docker = r#"{"action":"list"}"#;

            let a_sys = ["system", "info", "--params", p_sys.as_str()];
            let a_stg = ["storage", "info", "--params", "{}"];
            let a_disk = ["system", "disk", "--params", p_disk.as_str()];
            let a_docker = ["docker", "containers", "--params", p_docker];

            let (sys_r, stg_r, disk_r, docker_r) = tokio::join!(
                self.provider.run_cli(&a_sys, None),
                self.provider.run_cli(&a_stg, None),
                self.provider.run_cli(&a_disk, None),
                self.provider.run_cli(&a_docker, None),
            );
            let latency = started.elapsed().as_millis() as u64;
            let err = if sys_r.is_err() && stg_r.is_err() && disk_r.is_err() {
                sys_r.as_ref().err().map(|e| e.to_string())
            } else {
                None
            };
            crate::patrol::build_node_report(
                "zspace",
                "极空间",
                true,
                cfg.zspace_read_only,
                latency,
                sys_r.ok().as_ref(),
                stg_r.ok().as_ref(),
                disk_r.ok().as_ref(),
                docker_r.ok().as_ref(),
                err,
                warn_pct,
                min_free_gb,
            )
        };

        let fnos_fut = async {
            if !fnos_configured {
                return crate::patrol::build_node_report(
                    "fnos",
                    "飞牛 fnOS",
                    false,
                    cfg.fnos_read_only,
                    0,
                    None,
                    None,
                    None,
                    None,
                    None,
                    warn_pct,
                    min_free_gb,
                );
            }
            let started = std::time::Instant::now();
            let (sys_r, cpu_r, mem_r, pools_r, disks_r, docker_r) = tokio::join!(
                self.fnos.run_cli(&["system", "info"], Some(20)),
                self.fnos.run_cli(&["monitor", "cpu"], Some(20)),
                self.fnos.run_cli(&["monitor", "memory"], Some(20)),
                self.fnos.run_cli(&["storage", "pools"], Some(20)),
                self.fnos.run_cli(&["storage", "disks"], Some(20)),
                self.fnos
                    .run_cli(&["docker", "container", "ls", "--all"], Some(20)),
            );
            let latency = started.elapsed().as_millis() as u64;
            let sys_combined = if sys_r.is_ok() || cpu_r.is_ok() || mem_r.is_ok() {
                Some(json!({
                    "basic": sys_r.as_ref().ok(),
                    "cpu": cpu_r.as_ref().ok(),
                    "memory": mem_r.as_ref().ok(),
                }))
            } else {
                None
            };
            let err = if sys_combined.is_none() && pools_r.is_err() && disks_r.is_err() {
                sys_r.as_ref().err().map(|e| e.to_string())
            } else {
                None
            };
            crate::patrol::build_node_report(
                "fnos",
                "飞牛 fnOS",
                true,
                cfg.fnos_read_only,
                latency,
                sys_combined.as_ref(),
                pools_r.ok().as_ref(),
                disks_r.ok().as_ref(),
                docker_r.ok().as_ref(),
                err,
                warn_pct,
                min_free_gb,
            )
        };

        let (zs_node, fnos_node) = tokio::join!(zs_fut, fnos_fut);
        Ok(crate::patrol::finalize_patrol_report(
            vec![zs_node, fnos_node],
            warn_pct,
            min_free_gb,
        ))
    }

    async fn scan_remote_tree(
        &self,
        vendor: NasVendor,
        root_dir: &str,
        max_depth: u8,
    ) -> AppResult<(Vec<crate::backup_audit::ScannedFileEntry>, bool)> {
        const MAX_ENTRIES: usize = 2000;
        let clean_root = root_dir.trim().trim_end_matches('/');
        if clean_root.is_empty() {
            return Err(AppError::Validation("扫描目录不能为空".into()));
        }
        let max_d = max_depth.clamp(1, 6);
        let mut out = Vec::new();
        let mut truncated = false;
        let mut queue = std::collections::VecDeque::new();
        queue.push_back((clean_root.to_string(), String::new(), 0u8));

        while let Some((cur_abs, cur_rel, depth)) = queue.pop_front() {
            let val = if vendor == NasVendor::Fnos {
                self.fnos
                    .run_cli(&["file", "ls", &cur_abs], Some(30))
                    .await?
            } else {
                let params = serde_json::to_string(&json!({
                    "path": cur_abs,
                    "start": 0,
                    "num": 500,
                    "sortby": "name",
                    "order": "asc"
                }))?;
                self.provider
                    .run_cli(&["file", "list", "--params", &params], None)
                    .await?
            };

            let arr = extract_array(&val, &["list", "files", "items", "data", "rows"]);
            for item in arr {
                let Some(name) = pick_str(item, &["name", "file_name", "filename"]) else {
                    continue;
                };
                if should_ignore_junk_name(&name) {
                    continue;
                }
                let is_dir = is_nas_entry_dir(item);
                let size = item
                    .get("size")
                    .or_else(|| item.get("file_size"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let rel_path = if cur_rel.is_empty() {
                    name.clone()
                } else {
                    format!("{cur_rel}/{name}")
                };
                let child_abs = pick_str(item, &["path", "file_path", "full_path"])
                    .unwrap_or_else(|| format!("{cur_abs}/{name}"));

                if out.len() >= MAX_ENTRIES {
                    truncated = true;
                    break;
                }
                out.push(crate::backup_audit::ScannedFileEntry {
                    rel_path: rel_path.clone(),
                    is_dir,
                    size,
                });
                if is_dir && depth + 1 < max_d {
                    queue.push_back((child_abs, rel_path, depth + 1));
                }
            }
            if truncated {
                break;
            }
        }
        Ok((out, truncated))
    }

    /// Read-only comparison of configured ZSpace <-> fnOS directory pairs.
    pub async fn run_backup_audit(
        &self,
        pairs_override: Option<Vec<crate::storage::BackupAuditPair>>,
    ) -> AppResult<crate::backup_audit::BackupAuditReport> {
        let pairs = match pairs_override {
            Some(p) if !p.is_empty() => p,
            _ => self.storage.load_settings()?.backup_audit_pairs,
        };
        let mut results = Vec::with_capacity(pairs.len());
        for pair in &pairs {
            let (zs_res, fn_res) = tokio::join!(
                self.scan_remote_tree(NasVendor::ZSpace, &pair.zspace_dir, pair.max_depth),
                self.scan_remote_tree(NasVendor::Fnos, &pair.fnos_dir, pair.max_depth),
            );
            match (zs_res, fn_res) {
                (Ok((zs, t1)), Ok((fnos, t2))) => {
                    results.push(crate::backup_audit::diff_scanned_trees(
                        pair,
                        &zs,
                        &fnos,
                        t1 || t2,
                        None,
                    ));
                }
                (Err(e1), Err(e2)) => {
                    results.push(crate::backup_audit::diff_scanned_trees(
                        pair,
                        &[],
                        &[],
                        false,
                        Some(format!("极空间失败: {e1}；飞牛失败: {e2}")),
                    ));
                }
                (Err(e), Ok(_)) => {
                    results.push(crate::backup_audit::diff_scanned_trees(
                        pair,
                        &[],
                        &[],
                        false,
                        Some(format!("极空间目录扫描失败: {e}")),
                    ));
                }
                (Ok(_), Err(e)) => {
                    results.push(crate::backup_audit::diff_scanned_trees(
                        pair,
                        &[],
                        &[],
                        false,
                        Some(format!("飞牛目录扫描失败: {e}")),
                    ));
                }
            }
        }
        Ok(crate::backup_audit::finalize_backup_audit(results))
    }

    /// Concurrently search files on both ZSpace and fnOS without changing `active_nas`.
    pub async fn unified_search_files(&self, name: &str) -> AppResult<Value> {
        let kw = name.trim();
        if kw.is_empty() {
            return Ok(json!({ "zspace": null, "fnos": null }));
        }
        let cfg = self.storage.load_settings().unwrap_or_default();
        let fnos_configured = cfg
            .fnos_host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();

        let p_zs = serde_json::to_string(&json!({
            "name": kw,
            "start": 0,
            "num": 50
        }))?;
        let a_zs = ["search", "files", "--params", p_zs.as_str()];
        let zs_fut = self.provider.run_cli(&a_zs, None);
        let fn_fut = async {
            if !fnos_configured {
                return Err(AppError::Validation("飞牛 fnOS 尚未配置".into()));
            }
            self.fnos.run_cli(&["file", "search", kw], Some(25)).await
        };

        let (zs_res, fn_res) = tokio::join!(zs_fut, fn_fut);
        Ok(json!({
            "zspace": zs_res.as_ref().ok(),
            "zspace_error": zs_res.err().map(|e| e.to_string()),
            "fnos": fn_res.as_ref().ok(),
            "fnos_error": if fnos_configured { fn_res.err().map(|e| e.to_string()) } else { None },
        }))
    }

    pub async fn run_media_audit(
        &self,
        vendor: &str,
        root_dir: &str,
        max_depth: u8,
    ) -> AppResult<crate::file_audit::MediaAuditReport> {
        let v = NasVendor::parse(vendor);
        let (entries, truncated) = self.scan_remote_tree(v, root_dir, max_depth).await?;
        Ok(crate::file_audit::analyze_media_library(
            v.as_str(),
            root_dir.trim(),
            &entries,
            truncated,
        ))
    }

    pub async fn run_duplicate_scan(
        &self,
        vendor: &str,
        root_dir: &str,
        max_depth: u8,
        min_size_mb: u32,
    ) -> AppResult<crate::file_audit::DuplicateScanReport> {
        let v = NasVendor::parse(vendor);
        let (entries, truncated) = self.scan_remote_tree(v, root_dir, max_depth).await?;
        Ok(crate::file_audit::analyze_duplicates(
            v.as_str(),
            root_dir.trim(),
            &entries,
            min_size_mb,
            truncated,
        ))
    }

    // --- fnOS Extended Modules (Photos / App Center / System Logger) ---

    pub async fn fnos_photos_search(&self, keyword: &str, limit: u32) -> AppResult<Value> {
        let kw = keyword.trim();
        if kw.is_empty() {
            return self.fnos.run_cli(&["photos", "folders"], Some(20)).await;
        }
        let lim = limit.clamp(1, 100).to_string();
        self.fnos
            .run_cli(&["photos", "search", kw, "--limit", &lim], Some(25))
            .await
    }

    pub async fn fnos_app_list(&self) -> AppResult<Value> {
        self.fnos.run_cli(&["app", "list"], Some(25)).await
    }

    pub async fn fnos_app_action(&self, action: &str, app_name: &str) -> AppResult<Value> {
        if !matches!(action, "start" | "stop") {
            return Err(AppError::Validation(format!(
                "不支持的飞牛应用操作: {action}（仅支持 start / stop）"
            )));
        }
        let clean = app_name.trim();
        if clean.is_empty() {
            return Err(AppError::Validation("应用名称不能为空".into()));
        }
        if self.is_read_only(NasVendor::Fnos) {
            let msg = format!(
                "飞牛 fnOS 已开启「只读巡检模式」，已拦截应用操作（app.{action} {clean}）。"
            );
            let _ = self.storage.insert_audit_log(
                "fnos",
                "app",
                action,
                clean,
                "blocked",
                0,
                Some(&msg),
            );
            return Err(AppError::Validation(msg));
        }
        let started = std::time::Instant::now();
        let res = self
            .fnos
            .run_cli(&["app", action, clean, "--yes"], Some(60))
            .await;
        self.record_audit(NasVendor::Fnos, "app", action, clean, started, res)
    }

    pub async fn fnos_logger_list(&self, page: u32, page_size: u32) -> AppResult<Value> {
        let p = page.max(1).to_string();
        let ps = page_size.clamp(10, 100).to_string();
        self.fnos
            .run_cli(
                &[
                    "logger",
                    "list",
                    "--page",
                    &p,
                    "--page-size",
                    &ps,
                    "--locale",
                    "zh-CN",
                ],
                Some(25),
            )
            .await
    }

    // --- P3: Asset Inventory & Local AI Inbox ---

    pub async fn generate_asset_inventory(
        &self,
    ) -> AppResult<crate::asset_inventory::AssetInventoryReport> {
        let cfg = self.storage.load_settings().unwrap_or_default();
        let fnos_configured = cfg
            .fnos_host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();

        let p_list = serde_json::to_string(&json!({ "action": "list" }))?;
        let a_zs_c = ["docker", "containers", "--params", p_list.as_str()];
        let a_zs_p = ["docker", "compose", "--params", p_list.as_str()];

        let fn_c_fut = async {
            if !fnos_configured {
                return Err(AppError::Validation("飞牛 fnOS 尚未配置".into()));
            }
            self.fnos
                .run_cli(&["docker", "container", "ls", "--all"], Some(20))
                .await
        };
        let fn_p_fut = async {
            if !fnos_configured {
                return Err(AppError::Validation("飞牛 fnOS 尚未配置".into()));
            }
            self.fnos
                .run_cli(&["docker", "compose", "ls"], Some(20))
                .await
        };

        let (patrol_res, zs_c_res, zs_p_res, fn_c_res, fn_p_res) = tokio::join!(
            self.run_dual_nas_patrol(),
            self.provider.run_cli(&a_zs_c, None),
            self.provider.run_cli(&a_zs_p, None),
            fn_c_fut,
            fn_p_fut,
        );

        let patrol = patrol_res?;
        Ok(crate::asset_inventory::build_asset_inventory(
            &patrol,
            zs_c_res.ok().as_ref(),
            fn_c_res.ok().as_ref(),
            zs_p_res.ok().as_ref(),
            fn_p_res.ok().as_ref(),
            &cfg.backup_audit_pairs,
        ))
    }

    pub async fn list_inbox_files(
        &self,
        vendor: &str,
        inbox_dir: &str,
    ) -> AppResult<Vec<crate::asset_inventory::InboxFileMeta>> {
        let v = NasVendor::parse(vendor);
        let clean_dir = inbox_dir.trim().trim_end_matches('/');
        if clean_dir.is_empty() {
            return Err(AppError::Validation("收件箱目录不能为空".into()));
        }
        let (entries, _) = self.scan_remote_tree(v, clean_dir, 1).await?;
        Ok(entries
            .into_iter()
            .filter(|e| !e.is_dir)
            .take(60)
            .map(|e| crate::asset_inventory::InboxFileMeta {
                path: format!("{clean_dir}/{}", e.rel_path),
                name: e.rel_path,
                size: e.size,
            })
            .collect())
    }

    // --- File Drop & Search ---

    pub async fn file_space(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["storage", "overview"], None).await;
        }
        self.provider
            .run_cli(&["file", "space", "--params", "{}"], None)
            .await
    }

    pub async fn file_list(&self, path: &str, start: u32, num: u32) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            let trimmed = path.trim();
            if trimmed.is_empty() || trimmed == "/" {
                return self.fnos.run_cli(&["file", "ls"], None).await;
            }
            return self.fnos.run_cli(&["file", "ls", trimmed], None).await;
        }
        let params = serde_json::to_string(&json!({
            "path": path,
            "start": start,
            "num": num,
            "sortby": "time",
            "order": "desc"
        }))?;
        self.provider
            .run_cli(&["file", "list", "--params", &params], None)
            .await
    }

    pub async fn search_files(&self, name: &str, file_path: Option<&str>) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            let kw = name.trim();
            if let Some(fp) = file_path
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.starts_with("/vol"))
            {
                return self.fnos.run_cli(&["file", "search", kw, fp], None).await;
            }
            return self.fnos.run_cli(&["file", "search", kw], None).await;
        }
        let mut obj = json!({
            "name": name,
            "start": 0,
            "num": 50
        });
        if let Some(fp) = file_path.filter(|s| !s.trim().is_empty()) {
            obj["file_path"] = json!(fp);
        }
        let params = serde_json::to_string(&obj)?;
        self.provider
            .run_cli(&["search", "files", "--params", &params], None)
            .await
    }

    pub async fn mkdir(&self, parent: &str, name: &str) -> AppResult<Value> {
        let target = format!("{}/{}", parent.trim().trim_end_matches('/'), name.trim());
        let vendor = self.guard_write("files", "mkdir", &target)?;
        let started = std::time::Instant::now();
        let res = if vendor == NasVendor::Fnos {
            self.fnos
                .run_cli(&["file", "mkdir", &target, "--yes"], None)
                .await
        } else {
            let params = serde_json::to_string(&json!({
                "parent": parent,
                "name": name.trim(),
                "rename": 1
            }))?;
            self.provider
                .run_cli(&["file", "mkdir", "--params", &params, "--yes"], None)
                .await
        };
        self.record_audit(vendor, "files", "mkdir", &target, started, res)
    }

    pub async fn upload_file(
        &self,
        local_path: &str,
        dest_dir: &str,
        rename_on_conflict: bool,
    ) -> AppResult<Value> {
        let base_dir = dest_dir.trim().trim_end_matches('/');
        if base_dir.is_empty()
            || base_dir.chars().any(|c| c.is_control())
            || base_dir.split('/').any(|seg| seg == "..")
        {
            return Err(AppError::Validation("无效的目标上传目录".into()));
        }
        let path = Path::new(local_path);
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| AppError::Validation(format!("本地文件不可访问 {local_path}: {e}")))?;
        if meta.file_type().is_symlink() {
            return Err(AppError::Validation(format!(
                "出于安全限制，暂不支持直接上传符号链接：{local_path}"
            )));
        }
        if !meta.is_file() {
            return Err(AppError::Validation(format!(
                "仅支持上传单个文件（不支持文件夹）：{local_path}"
            )));
        }
        let target_label = format!(
            "{base_dir}/{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(local_path)
        );
        let vendor = self.guard_write("files", "upload", &target_label)?;
        let started = std::time::Instant::now();
        let res = if vendor == NasVendor::Fnos {
            let overwrite = if rename_on_conflict { "rename" } else { "skip" };
            self.fnos
                .run_cli(
                    &[
                        "file",
                        "upload",
                        base_dir,
                        local_path,
                        "--overwrite",
                        overwrite,
                        "--yes",
                    ],
                    Some(300),
                )
                .await
        } else {
            let (parent, file_name) = crate::provider::official_cli::split_local_root_and_name(
                path,
                "无法解析本地文件所在目录",
                "无效的文件名",
            )?;
            let dest_path = format!("{base_dir}/{file_name}");

            let mut obj = json!({
                "local_path": file_name,
                "dest_path": dest_path,
            });
            if rename_on_conflict {
                obj["rename"] = json!(1);
            }
            let params = serde_json::to_string(&obj)?;
            self.provider
                .run_cli_with_timeout(
                    &["file", "upload", "--params", &params, "--yes"],
                    Some(&parent),
                    Some(300),
                )
                .await
        };
        self.record_audit(vendor, "files", "upload", &target_label, started, res)
    }

    async fn list_all_dir_children(&self, dir: &str) -> AppResult<HashMap<String, String>> {
        let mut all: HashMap<String, String> = HashMap::new();
        let mut start = 0u32;
        const PAGE: u32 = 200;
        loop {
            let v = self.file_list(dir, start, PAGE).await?;
            let batch_len = extract_array(&v, &["list", "items", "files"]).len();
            all.extend(extract_dir_children(&v, dir));
            if batch_len < PAGE as usize || start >= 10_000 {
                break;
            }
            start += PAGE;
        }
        Ok(all)
    }

    /// Upload any mix of local files and folders into `dest_dir`, creating remote subdirectories
    /// as needed (reusing matching existing subdirectories to prevent unwanted duplicates).
    pub async fn upload_paths<F>(
        &self,
        local_paths: &[String],
        dest_dir: &str,
        rename_on_conflict: bool,
        batch_id: &str,
        mut on_progress: F,
    ) -> AppResult<UploadBatchSummary>
    where
        F: FnMut(UploadBatchProgress),
    {
        let plan = build_upload_plan(local_paths, dest_dir)?;
        let mut resolved_dirs: HashMap<String, String> = HashMap::new();
        let mut existing_children: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut created_dirs = 0usize;

        for op in &plan.directories {
            let actual_parent = resolved_dirs
                .get(&op.parent)
                .cloned()
                .unwrap_or_else(|| op.parent.clone());
            if !existing_children.contains_key(&actual_parent) {
                let children = self.list_all_dir_children(&actual_parent).await?;
                existing_children.insert(actual_parent.clone(), children);
            }
            if let Some(existing_path) = existing_children
                .get(&actual_parent)
                .and_then(|m| m.get(&op.name))
                .cloned()
            {
                resolved_dirs.insert(op.full_remote_dir.clone(), existing_path);
                continue;
            }

            let created = self.mkdir(&actual_parent, &op.name).await?;
            let actual_child = pick_str(&created, &["path", "file_path", "full_path"])
                .unwrap_or_else(|| format!("{}/{}", actual_parent.trim_end_matches('/'), op.name));
            existing_children
                .entry(actual_parent)
                .or_default()
                .insert(op.name.clone(), actual_child.clone());
            resolved_dirs.insert(op.full_remote_dir.clone(), actual_child);
            created_dirs += 1;
        }

        let total = plan.files.len();
        let mut succeeded = 0usize;
        let mut failed = 0usize;

        for (idx, file) in plan.files.iter().enumerate() {
            let target_dir = resolved_dirs
                .get(&file.dest_dir)
                .cloned()
                .unwrap_or_else(|| file.dest_dir.clone());
            let job_id = format!("{batch_id}_{idx}");
            let local_str = file.local_path.to_string_lossy().into_owned();

            on_progress(UploadBatchProgress {
                batch_id: batch_id.to_string(),
                job_id: job_id.clone(),
                name: file.display_name.clone(),
                local_path: local_str.clone(),
                dest_dir: target_dir.clone(),
                status: "uploading".into(),
                error: None,
                current: idx + 1,
                total,
            });

            match self
                .upload_file(&local_str, &target_dir, rename_on_conflict)
                .await
            {
                Ok(_) => {
                    succeeded += 1;
                    on_progress(UploadBatchProgress {
                        batch_id: batch_id.to_string(),
                        job_id,
                        name: file.display_name.clone(),
                        local_path: local_str,
                        dest_dir: target_dir,
                        status: "done".into(),
                        error: None,
                        current: idx + 1,
                        total,
                    });
                }
                Err(e) => {
                    failed += 1;
                    on_progress(UploadBatchProgress {
                        batch_id: batch_id.to_string(),
                        job_id,
                        name: file.display_name.clone(),
                        local_path: local_str,
                        dest_dir: target_dir,
                        status: "error".into(),
                        error: Some(e.to_string()),
                        current: idx + 1,
                        total,
                    });
                }
            }
        }

        Ok(UploadBatchSummary {
            batch_id: batch_id.to_string(),
            total_files: total,
            succeeded,
            failed,
            created_dirs,
            skipped_count: plan.skipped.len(),
        })
    }

    pub async fn download_file(&self, nas_path: &str, local_dest: &str) -> AppResult<Value> {
        let clean_nas = nas_path.trim();
        if clean_nas.is_empty()
            || clean_nas.chars().any(|c| c.is_control())
            || clean_nas.split('/').any(|seg| seg == "..")
        {
            return Err(AppError::Validation("无效的 NAS 源文件路径".into()));
        }
        if self.active_nas() == NasVendor::Fnos {
            return Err(AppError::Validation(
                "飞牛 fnos-cli 暂不支持直接拉取文件落盘，请在飞牛 Web 端下载该文件".into(),
            ));
        }
        let dest = Path::new(local_dest);
        let (parent, file_name) = crate::provider::official_cli::split_local_root_and_name(
            dest,
            "无法解析目标保存目录",
            "无效的保存文件名",
        )?;
        if !parent.exists() {
            std::fs::create_dir_all(&parent)
                .map_err(|e| AppError::Storage(format!("创建保存目录失败: {e}")))?;
        }
        let params = serde_json::to_string(&json!({
            "path": clean_nas,
            "local_path": file_name,
            "overwrite": true
        }))?;
        self.provider
            .run_cli_with_timeout(
                &["file", "download", "--params", &params, "--yes"],
                Some(&parent),
                Some(300),
            )
            .await
    }

    // --- NAS System Status & Events ---

    pub async fn system_overview(&self) -> AppResult<SystemOverview> {
        if self.active_nas() == NasVendor::Fnos {
            let (
                sys_res,
                cpu_res,
                mem_res,
                net_res,
                fan_res,
                ov_res,
                pools_res,
                disks_res,
                warn_res,
            ) = tokio::join!(
                self.fnos.run_cli(&["system", "info"], None),
                self.fnos.run_cli(&["monitor", "cpu"], None),
                self.fnos.run_cli(&["monitor", "memory"], None),
                self.fnos.run_cli(&["monitor", "net"], None),
                self.fnos.run_cli(&["monitor", "sys-fan"], None),
                self.fnos.run_cli(&["storage", "overview"], None),
                self.fnos.run_cli(&["storage", "pools"], None),
                self.fnos.run_cli(&["storage", "disks"], None),
                self.fnos.run_cli(&["monitor", "sys-warn"], None),
            );
            let mut errors = Vec::new();
            let mut collect = |label: &str, r: AppResult<Value>| -> Option<Value> {
                match r {
                    Ok(v) => Some(v),
                    Err(e) => {
                        errors.push(format!("{label}: {e}"));
                        None
                    }
                }
            };
            let basic = collect("系统信息", sys_res);
            let cpu = collect("CPU", cpu_res);
            let memory = collect("内存", mem_res);
            let network = collect("网络", net_res);
            let fan = collect("风扇", fan_res);
            let stg_ov = collect("存储总览", ov_res);
            let pools = collect("存储池", pools_res);
            let disks = collect("磁盘", disks_res);
            let warnings = collect("告警", warn_res);

            let system = if basic.is_some() || cpu.is_some() || memory.is_some() {
                Some(json!({
                    "vendor": "fnos",
                    "basic": basic,
                    "cpu": cpu,
                    "memory": memory,
                    "network": network,
                    "fan": fan,
                }))
            } else {
                None
            };
            let storage = if stg_ov.is_some() || pools.is_some() {
                Some(json!({
                    "overview": stg_ov,
                    "pools": pools,
                }))
            } else {
                None
            };
            if system.is_none() && storage.is_none() && disks.is_none() {
                return Err(AppError::NasUnavailable(errors.join("; ")));
            }
            return Ok(SystemOverview {
                system,
                storage,
                disk: disks,
                smart: None,
                backup: warnings,
                errors,
            });
        }

        let p_sys = serde_json::to_string(&json!({
            "fields": ["basic", "cpu", "memory", "fan", "network", "disk"],
            "include_polling": true
        }))?;
        let p_disk = serde_json::to_string(&json!({
            "include": ["mounts", "statics"]
        }))?;

        let a_sys = ["system", "info", "--params", p_sys.as_str()];
        let a_stg = ["storage", "info", "--params", "{}"];
        let a_disk = ["system", "disk", "--params", p_disk.as_str()];
        let a_smart = ["storage", "smart", "--params", "{}"];
        let a_backup = ["backup", "status", "--params", "{}"];
        let (sys_res, stg_res, disk_res, smart_res, backup_res) = tokio::join!(
            self.provider.run_cli(&a_sys, None),
            self.provider.run_cli(&a_stg, None),
            self.provider.run_cli(&a_disk, None),
            self.provider.run_cli(&a_smart, None),
            self.provider.run_cli(&a_backup, None),
        );

        let mut errors = Vec::new();
        let system = match sys_res {
            Ok(v) => Some(v),
            Err(e) => {
                errors.push(e.to_string());
                None
            }
        };
        let storage = match stg_res {
            Ok(v) => Some(v),
            Err(e) => {
                errors.push(e.to_string());
                None
            }
        };
        let disk = match disk_res {
            Ok(v) => Some(v),
            Err(e) => {
                errors.push(e.to_string());
                None
            }
        };
        let smart = match smart_res {
            Ok(v) => Some(v),
            Err(e) => {
                errors.push(format!("SMART: {e}"));
                None
            }
        };
        let backup = match backup_res {
            Ok(v) => Some(v),
            Err(e) => {
                errors.push(format!("Backup: {e}"));
                None
            }
        };

        if system.is_none() && storage.is_none() && disk.is_none() {
            return Err(AppError::NasUnavailable(errors.join("; ")));
        }

        Ok(SystemOverview {
            system,
            storage,
            disk,
            smart,
            backup,
            errors,
        })
    }

    pub async fn list_events(&self, event_type: &str, num: u32) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["monitor", "sys-warn"], None).await;
        }
        let params = serde_json::to_string(&json!({
            "action": "list",
            "event_type": event_type,
            "start_id": 0,
            "is_new": -1,
            "num": num
        }))?;
        self.provider
            .run_cli(&["system", "events", "--params", &params], None)
            .await
    }

    pub async fn mark_events_read(&self, ids: &str) -> AppResult<Value> {
        let params = serde_json::to_string(&json!({
            "action": "mark_read",
            "ids": ids
        }))?;
        self.provider
            .run_cli(&["system", "events", "--params", &params, "--yes"], None)
            .await
    }

    pub async fn mark_all_events_read(&self) -> AppResult<Value> {
        let params = serde_json::to_string(&json!({
            "action": "mark_all_read",
            "all": true
        }))?;
        self.provider
            .run_cli(&["system", "events", "--params", &params, "--yes"], None)
            .await
    }

    /// Poll newly arrived NAS notification events and deduplicate via SQLite.
    /// On the very first run, seeds existing unread events without spamming notifications.
    pub async fn poll_new_nas_notifications(&self) -> AppResult<Vec<NasEventNotice>> {
        let params = serde_json::to_string(&json!({
            "action": "list",
            "event_type": "notify",
            "start_id": 0,
            "is_new": 1,
            "num": 15
        }))?;
        let data = self
            .provider
            .run_cli(&["system", "events", "--params", &params], None)
            .await?;

        let items = extract_array(&data, &["list", "events", "items", "data"]);
        let seeded = self.storage.has_any_seen_nas_events()?;
        let mut out = Vec::new();

        for item in items {
            let id = item
                .get("id")
                .or_else(|| item.get("event_id"))
                .and_then(|v| {
                    v.as_i64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(|s| s.to_string()))
                })
                .unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            if self.storage.is_nas_event_seen(&id)? {
                continue;
            }
            self.storage.mark_nas_event_seen(&id)?;
            if !seeded {
                // Seed initial unread backlog silently so first startup does not flood.
                continue;
            }
            let title = pick_str(item, &["title", "event_name", "group", "action"])
                .unwrap_or_else(|| "极空间 NAS 消息".into());
            let body = pick_str(item, &["content", "message", "msg", "desc", "detail"])
                .unwrap_or_else(|| title.clone());
            let level = pick_str(item, &["level", "severity"]).unwrap_or_else(|| "info".into());
            let time =
                pick_str(item, &["created_at", "time", "ctime", "create_time"]).unwrap_or_default();
            out.push(NasEventNotice {
                id,
                title,
                body,
                level,
                time,
            });
        }

        Ok(out)
    }

    // --- Docker Dashboard ---

    pub async fn docker_list(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self
                .fnos
                .run_cli(&["docker", "container", "ls", "--all"], None)
                .await;
        }
        let params = serde_json::to_string(&json!({ "action": "list" }))?;
        self.provider
            .run_cli(&["docker", "containers", "--params", &params], None)
            .await
    }

    pub async fn docker_stats(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["docker", "stats"], None).await;
        }
        let params = serde_json::to_string(&json!({ "action": "stats" }))?;
        self.provider
            .run_cli(&["docker", "containers", "--params", &params], None)
            .await
    }

    pub async fn docker_action(&self, action: &str, container_id: &str) -> AppResult<Value> {
        if !matches!(action, "start" | "stop" | "restart") {
            return Err(AppError::Validation(format!("不支持的容器操作: {action}")));
        }
        let vendor = self.guard_write("docker", action, container_id)?;
        let started = std::time::Instant::now();
        let res = if vendor == NasVendor::Fnos {
            self.fnos
                .run_cli(
                    &["docker", "container", action, container_id, "--yes"],
                    None,
                )
                .await
        } else {
            let params = serde_json::to_string(&json!({
                "action": action,
                "container_id": container_id
            }))?;
            self.provider
                .run_cli(
                    &["docker", "containers", "--params", &params, "--yes"],
                    None,
                )
                .await
        };
        self.record_audit(vendor, "docker", action, container_id, started, res)
    }

    pub async fn docker_logs(&self, container_id: &str) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            let inspect = self
                .fnos
                .run_cli(&["docker", "container", "inspect", container_id], None)
                .await?;
            return Ok(json!({
                "logs": format!(
                    "（飞牛 fnos-cli 暂未开放容器日志流，以下为容器 inspect 详情）\n\n{}",
                    serde_json::to_string_pretty(&inspect).unwrap_or_default()
                )
            }));
        }
        let params = serde_json::to_string(&json!({
            "action": "logs",
            "container_id": container_id
        }))?;
        self.provider
            .run_cli(&["docker", "containers", "--params", &params], None)
            .await
    }

    pub async fn docker_images_list(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["docker", "image", "ls"], None).await;
        }
        let params = serde_json::to_string(&json!({ "action": "list" }))?;
        self.provider
            .run_cli(&["docker", "images", "--params", &params], None)
            .await
    }

    pub async fn docker_compose_list(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["docker", "compose", "ls"], None).await;
        }
        let params = serde_json::to_string(&json!({ "action": "list" }))?;
        self.provider
            .run_cli(&["docker", "compose", "--params", &params], None)
            .await
    }

    pub async fn docker_compose_action(
        &self,
        action: &str,
        project_name: &str,
    ) -> AppResult<Value> {
        if !matches!(action, "start" | "stop" | "restart") {
            return Err(AppError::Validation(format!(
                "不支持的 Compose 操作: {action}"
            )));
        }
        let name = project_name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("Compose 项目名不能为空".into()));
        }
        let vendor = self.guard_write("compose", action, name)?;
        let started = std::time::Instant::now();
        let res = if vendor == NasVendor::Fnos {
            let payload = serde_json::to_string(&json!({ "name": name }))?;
            if action == "restart" {
                match self
                    .fnos
                    .run_cli(
                        &[
                            "docker",
                            "request",
                            "appcgi.dockermgr.composeStop",
                            "--json",
                            &payload,
                            "--yes",
                        ],
                        Some(60),
                    )
                    .await
                {
                    Ok(_) => {
                        self.fnos
                            .run_cli(
                                &[
                                    "docker",
                                    "request",
                                    "appcgi.dockermgr.composeStart",
                                    "--json",
                                    &payload,
                                    "--yes",
                                ],
                                Some(60),
                            )
                            .await
                    }
                    Err(e) => Err(e),
                }
            } else {
                let endpoint = if action == "start" {
                    "appcgi.dockermgr.composeStart"
                } else {
                    "appcgi.dockermgr.composeStop"
                };
                self.fnos
                    .run_cli(
                        &["docker", "request", endpoint, "--json", &payload, "--yes"],
                        Some(60),
                    )
                    .await
            }
        } else {
            let candidates = [
                json!({ "action": action, "name": name }),
                json!({ "action": action, "project_name": name }),
                json!({ "action": action, "projectName": name }),
            ];
            let mut first_err: Option<AppError> = None;
            let mut ok_val: Option<Value> = None;
            for payload in candidates {
                let params = serde_json::to_string(&payload)?;
                match self
                    .provider
                    .run_cli(&["docker", "compose", "--params", &params, "--yes"], None)
                    .await
                {
                    Ok(v) => {
                        ok_val = Some(v);
                        break;
                    }
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                    }
                }
            }
            match ok_val {
                Some(v) => Ok(v),
                None => Err(first_err
                    .unwrap_or_else(|| AppError::NasUnavailable("Compose 操作失败".into()))),
            }
        };
        self.record_audit(vendor, "compose", action, name, started, res)
    }

    pub async fn disk_smart_report(&self, sn: &str) -> AppResult<Value> {
        let clean = sn.trim();
        if clean.is_empty() {
            return Err(AppError::Validation(
                "硬盘标识 (SN / 设备名) 不能为空".into(),
            ));
        }
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["storage", "smart", clean], None).await;
        }
        let params = serde_json::to_string(&json!({ "sn": clean }))?;
        self.provider
            .run_cli(&["storage", "smart", "--params", &params], None)
            .await
    }

    /// Diagnose active services preventing mechanical disk sleep.
    /// Attempts official `raw POST /disk/sleep_check` first and gracefully falls back to `system services`.
    pub async fn disk_sleep_check(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            let services = self.fnos.run_cli(&["monitor", "proc-srv"], None).await?;
            return Ok(json!({
                "source": "services",
                "payload": services,
            }));
        }
        if let Ok(val) = self
            .provider
            .run_cli(
                &["raw", "POST", "/disk/sleep_check", "--params", "{}"],
                None,
            )
            .await
        {
            return Ok(json!({
                "source": "sleep_check",
                "payload": val,
            }));
        }
        let services = self
            .provider
            .run_cli(&["system", "services", "--params", "{}"], None)
            .await?;
        Ok(json!({
            "source": "services",
            "payload": services,
        }))
    }

    // --- NAS Downloader Dashboard (`download tasks` / `download manage` / `download control`) ---

    pub async fn download_tasks(&self, task_type: &str, start: u32, size: u32) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            let (list_res, stat_res) = tokio::join!(
                self.fnos.run_cli(&["download", "ls"], None),
                self.fnos.run_cli(&["download", "stat"], None),
            );
            return match (stat_res, list_res) {
                (Ok(stat), Ok(list)) => Ok(json!({ "control": stat, "tasks": list })),
                (Err(e), Ok(list)) => Ok(json!({ "tasks": list, "control_error": e.to_string() })),
                (Ok(stat), Err(e)) => Ok(json!({ "control": stat, "list_error": e.to_string() })),
                (Err(_), Err(e2)) => Err(e2),
            };
        }
        let clamped_size = size.clamp(1, 1000);
        let norm_type = normalize_download_task_type(task_type);

        let p_ctrl = serde_json::to_string(&json!({
            "action": "details",
            "task_type": norm_type,
            "start": start,
            "size": clamped_size
        }))?;
        let p_list = serde_json::to_string(&json!({
            "start": start,
            "num": clamped_size
        }))?;

        let a_ctrl = ["download", "control", "--params", p_ctrl.as_str()];
        let a_list = ["download", "tasks", "--params", p_list.as_str()];
        let (ctrl_res, list_res) = tokio::join!(
            self.provider.run_cli(&a_ctrl, None),
            self.provider.run_cli(&a_list, None),
        );

        match (ctrl_res, list_res) {
            (Ok(ctrl), Ok(list)) => Ok(json!({
                "control": ctrl,
                "tasks": list,
            })),
            (Ok(ctrl), Err(e)) => Ok(json!({
                "control": ctrl,
                "list_error": e.to_string(),
            })),
            (Err(e), Ok(list)) => Ok(json!({
                "tasks": list,
                "control_error": e.to_string(),
            })),
            (Err(_), Err(e2)) => Err(e2),
        }
    }

    pub async fn download_dirs(&self) -> AppResult<Value> {
        if self.active_nas() == NasVendor::Fnos {
            return self.fnos.run_cli(&["system", "vols"], None).await;
        }
        let params = serde_json::to_string(&json!({ "action": "directories" }))?;
        self.provider
            .run_cli(&["download", "control", "--params", &params], None)
            .await
    }

    pub async fn download_add(&self, uri: &str, dir: Option<&str>) -> AppResult<Value> {
        let clean_uri = validate_download_uri(uri)?;
        let target_label: String = clean_uri.chars().take(120).collect();
        let vendor = self.guard_write("downloader", "add", &target_label)?;
        let started = std::time::Instant::now();
        let res = if vendor == NasVendor::Fnos {
            let save_dir = dir
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::Validation(
                        "飞牛下载器需要指定保存目录（例如 /vol1/downloads）".into(),
                    )
                })?;
            if save_dir.chars().any(|c| c.is_control())
                || save_dir.split('/').any(|seg| seg == "..")
                || !save_dir.starts_with("/vol")
            {
                return Err(AppError::Validation(
                    "飞牛保存目录须为有效的 /vol{n}/... 路径".into(),
                ));
            }
            self.fnos
                .run_cli(
                    &["download", "add-uri", &clean_uri, save_dir, "--yes"],
                    Some(60),
                )
                .await
        } else {
            let mut obj = json!({
                "action": "add",
                "uri": clean_uri
            });
            if let Some(d) = dir.map(str::trim).filter(|s| !s.is_empty()) {
                if d.chars().any(|c| c.is_control()) || d.split('/').any(|seg| seg == "..") {
                    return Err(AppError::Validation("无效的目标保存目录路径".into()));
                }
                obj["dir"] = json!(d);
            }
            let params = serde_json::to_string(&obj)?;
            self.provider
                .run_cli_with_timeout(
                    &[
                        "download",
                        "manage",
                        "--params",
                        &params,
                        "--yes",
                        "--allow-nas-fetch",
                    ],
                    None,
                    Some(60),
                )
                .await
        };
        self.record_audit(vendor, "downloader", "add", &target_label, started, res)
    }

    pub async fn download_manage_action(&self, action: &str, ids: Vec<Value>) -> AppResult<Value> {
        let params = build_download_manage_action_params(action, &ids)?;
        let id_labels: Vec<String> = ids
            .iter()
            .map(|id| {
                id.as_str()
                    .map(|v| v.to_string())
                    .or_else(|| id.as_i64().map(|n| n.to_string()))
                    .or_else(|| id.as_u64().map(|n| n.to_string()))
                    .unwrap_or_else(|| id.to_string())
            })
            .collect();
        let target_label = id_labels.join(",");
        let vendor = self.guard_write("downloader", action, &target_label)?;
        let started = std::time::Instant::now();
        let res = if vendor == NasVendor::Fnos {
            let mapped = match action {
                "start" => "resume",
                "stop" => "pause",
                "delete" => "rm",
                _ => {
                    return Err(AppError::Validation(format!(
                        "不支持的下载任务控制动作: {action}"
                    )));
                }
            };
            let mut os_args = vec![
                std::ffi::OsString::from("download"),
                std::ffi::OsString::from(mapped),
            ];
            for s in &id_labels {
                os_args.push(std::ffi::OsString::from(s));
            }
            os_args.push(std::ffi::OsString::from("--yes"));
            self.fnos.run_cli_os(&os_args, Some(30)).await
        } else {
            let params_str = serde_json::to_string(&params)?;
            match self
                .provider
                .run_cli(
                    &["download", "manage", "--params", &params_str, "--yes"],
                    None,
                )
                .await
            {
                Ok(v) => Ok(v),
                Err(first_err) => self
                    .provider
                    .run_cli(
                        &["download", "control", "--params", &params_str, "--yes"],
                        None,
                    )
                    .await
                    .map_err(|_| first_err),
            }
        };
        self.record_audit(vendor, "downloader", action, &target_label, started, res)
    }
}

pub fn normalize_download_task_type(task_type: &str) -> &'static str {
    match task_type.trim().to_ascii_lowercase().as_str() {
        "loading" | "downloading" | "active" => "loading",
        "complete" | "completed" | "done" => "complete",
        _ => "all",
    }
}

pub fn validate_download_uri(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "请输入下载链接（HTTP/HTTPS/Magnet/ed2k）".into(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::Validation(
            "下载链接不能包含空格或控制字符".into(),
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("magnet:") || lower.starts_with("ed2k://") {
        if (lower.starts_with("magnet:") && trimmed.len() <= "magnet:".len())
            || (lower.starts_with("ed2k://") && trimmed.len() <= "ed2k://".len())
        {
            return Err(AppError::Validation("下载链接内容不完整".into()));
        }
        return Ok(trimmed.to_string());
    }
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("ftp://") {
        r
    } else {
        return Err(AppError::Validation(
            "仅支持 HTTP(S)、Magnet 磁力链、ed2k 或 FTP 下载链接".into(),
        ));
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err(AppError::Validation("下载链接缺少有效主机名".into()));
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return Err(AppError::Validation(
            "安全限制：不允许向 NAS 本机环回地址发起远程下载".into(),
        ));
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback() || v4.is_unspecified() || v4.is_link_local()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback() || v6.is_unspecified() || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if blocked {
            return Err(AppError::Validation(
                "安全限制：不允许向环回或链路本地 IP 发起远程下载".into(),
            ));
        }
    }
    Ok(trimmed.to_string())
}

pub fn build_download_manage_action_params(action: &str, ids: &[Value]) -> AppResult<Value> {
    if !matches!(action, "start" | "stop" | "delete") {
        return Err(AppError::Validation(format!(
            "不支持的下载任务控制动作: {action}"
        )));
    }
    if ids.is_empty() {
        return Err(AppError::Validation("请至少选择一个下载任务 ID".into()));
    }
    Ok(json!({
        "action": action,
        "ids": ids
    }))
}

fn extract_array<'a>(val: &'a Value, keys: &[&str]) -> Vec<&'a Value> {
    if let Some(arr) = val.as_array() {
        return arr.iter().collect();
    }
    for k in keys {
        if let Some(arr) = val.get(*k).and_then(|v| v.as_array()) {
            return arr.iter().collect();
        }
    }
    Vec::new()
}

fn pick_str(val: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = val.get(*k).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn build_upload_plan_handles_files_folders_and_ignores_os_junk() {
        let dir = tempdir().unwrap();
        let top_file = dir.path().join("notes.txt");
        fs::write(&top_file, "hello").unwrap();

        let sub_dir = dir.path().join("Photos");
        let nested = sub_dir.join("2026");
        let empty = sub_dir.join("Empty");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(&empty).unwrap();
        fs::write(sub_dir.join(".DS_Store"), "junk").unwrap();
        fs::write(sub_dir.join("cover.jpg"), "img").unwrap();
        fs::write(nested.join("trip.png"), "png").unwrap();

        let plan = build_upload_plan(
            &[top_file.clone(), sub_dir.clone()],
            "/pool/my/data/downloads/",
        )
        .unwrap();
        assert_eq!(
            plan.directories,
            vec![
                RemoteMkdirOp {
                    parent: "/pool/my/data/downloads".into(),
                    name: "Photos".into(),
                    full_remote_dir: "/pool/my/data/downloads/Photos".into(),
                },
                RemoteMkdirOp {
                    parent: "/pool/my/data/downloads/Photos".into(),
                    name: "2026".into(),
                    full_remote_dir: "/pool/my/data/downloads/Photos/2026".into(),
                },
                RemoteMkdirOp {
                    parent: "/pool/my/data/downloads/Photos".into(),
                    name: "Empty".into(),
                    full_remote_dir: "/pool/my/data/downloads/Photos/Empty".into(),
                },
            ]
        );
        let rels: Vec<&str> = plan.files.iter().map(|f| f.display_name.as_str()).collect();
        assert_eq!(
            rels,
            vec!["notes.txt", "Photos/2026/trip.png", "Photos/cover.jpg"]
        );
        assert_eq!(
            plan.files[1].dest_dir,
            "/pool/my/data/downloads/Photos/2026"
        );
        assert_eq!(plan.files[2].dest_dir, "/pool/my/data/downloads/Photos");
    }

    #[test]
    fn extract_dir_children_strictly_filters_string_zero_and_one() {
        let payload = json!({
            "list": [
                { "name": "Photos", "path": "/p/downloads/Photos", "is_dir": "1" },
                { "name": "movie.mp4", "path": "/p/downloads/movie.mp4", "is_dir": "0" },
                { "name": "Logs", "is_dir": true },
                { "name": "readme.txt", "is_dir": false }
            ]
        });
        let map = extract_dir_children(&payload, "/p/downloads");
        assert_eq!(
            map.get("Photos").map(String::as_str),
            Some("/p/downloads/Photos")
        );
        assert_eq!(
            map.get("Logs").map(String::as_str),
            Some("/p/downloads/Logs")
        );
        assert!(!map.contains_key("movie.mp4"));
        assert!(!map.contains_key("readme.txt"));
    }

    #[test]
    fn download_validators_enforce_uri_and_manage_schema() {
        assert_eq!(
            validate_download_uri("  magnet:?xt=urn:btih:12345  ").unwrap(),
            "magnet:?xt=urn:btih:12345"
        );
        assert_eq!(
            validate_download_uri("https://example.com/file.iso").unwrap(),
            "https://example.com/file.iso"
        );
        assert!(validate_download_uri("/local/file.iso").is_err());
        assert!(validate_download_uri("https://").is_err());
        assert!(validate_download_uri("http://127.0.0.1:8080/secret").is_err());
        assert!(validate_download_uri("http://localhost/admin").is_err());
        assert!(validate_download_uri("http://169.254.169.254/latest").is_err());
        assert!(validate_download_uri("https://example.com/a\nb").is_err());

        let (root, name) = crate::provider::official_cli::split_local_root_and_name(
            Path::new("foo.txt"),
            "err dir",
            "err name",
        )
        .unwrap();
        assert_eq!(root, Path::new("."));
        assert_eq!(name, "foo.txt");

        assert_eq!(normalize_download_task_type("downloading"), "loading");
        assert_eq!(normalize_download_task_type("DONE"), "complete");
        assert_eq!(normalize_download_task_type("unknown"), "all");

        let p = build_download_manage_action_params("stop", &[json!(101)]).unwrap();
        assert_eq!(p["action"], "stop");
        assert_eq!(p["ids"], json!([101]));
        assert!(build_download_manage_action_params("wipe", &[json!(1)]).is_err());
        assert!(build_download_manage_action_params("start", &[]).is_err());
    }
}
