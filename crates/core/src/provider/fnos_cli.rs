use crate::error::{AppError, AppResult};
use crate::provider::official_cli::NasDoctorReport;
use crate::storage::AppSettings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::RwLock;
use std::time::Instant;
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnosConnectionConfig {
    pub profile: String,
    pub host: Option<String>,
    pub port: u16,
    pub scheme: String, // "auto" | "http" | "https"
    pub allow_insecure_http: bool,
    pub tls_insecure: bool,
    pub timeout_secs: u64,
}

impl Default for FnosConnectionConfig {
    fn default() -> Self {
        Self {
            profile: "home".into(),
            host: None,
            port: 5666,
            scheme: "auto".into(),
            allow_insecure_http: false,
            tls_insecure: false,
            timeout_secs: 30,
        }
    }
}

impl From<&AppSettings> for FnosConnectionConfig {
    fn from(s: &AppSettings) -> Self {
        Self {
            profile: s.fnos_profile.clone(),
            host: s.fnos_host.clone(),
            port: s.fnos_port,
            scheme: s.fnos_scheme.clone(),
            allow_insecure_http: s.fnos_allow_insecure_http,
            tls_insecure: s.fnos_tls_insecure,
            timeout_secs: s.cli_timeout_secs,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FnosOAuthStart {
    pub authorization_url: String,
    pub authorization_pending: bool,
    pub expires_in: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FnosAuthStatus {
    pub logged_in: bool,
    pub profile: String,
    pub host: Option<String>,
    pub port: u16,
    pub scheme: String,
    pub device_name: Option<String>,
    pub trim_version: Option<String>,
    pub error: Option<String>,
}

/// Build global options placed strictly BEFORE the `fnos-cli` subcommand (`login`, `system`, `docker`, etc.).
pub fn build_fnos_global_args(cfg: &FnosConnectionConfig) -> Vec<OsString> {
    let profile = if cfg.profile.trim().is_empty() {
        "home"
    } else {
        cfg.profile.trim()
    };
    let mut args = vec![OsString::from("--profile"), OsString::from(profile)];

    if let Some(host) = cfg.host.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        args.push(OsString::from("--host"));
        args.push(OsString::from(host));
        if cfg.port > 0 {
            args.push(OsString::from("--port"));
            args.push(OsString::from(cfg.port.to_string()));
        }
        let scheme = match cfg.scheme.trim().to_ascii_lowercase().as_str() {
            "http" => "http",
            "https" => "https",
            _ => "auto",
        };
        args.push(OsString::from("--scheme"));
        args.push(OsString::from(scheme));
    }

    if cfg.allow_insecure_http || cfg.scheme.eq_ignore_ascii_case("http") {
        args.push(OsString::from("--allow-insecure-http"));
    }
    if cfg.tls_insecure {
        args.push(OsString::from("--tls-insecure"));
    }

    args
}

/// Resolve the bundled `fnos-cli` sidecar binary, or fall back to `FNOS_CLI_PATH` / PATH.
pub fn resolve_fnos_cli_bin() -> PathBuf {
    if let Ok(explicit) = std::env::var("FNOS_CLI_PATH") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidates: &[&str] = if cfg!(windows) {
                &[
                    "fnos-cli.exe",
                    "fnos-cli-x86_64-pc-windows-msvc.exe",
                    "fnos-cli-aarch64-pc-windows-msvc.exe",
                ]
            } else if cfg!(target_os = "macos") {
                &[
                    "fnos-cli",
                    "fnos-cli-aarch64-apple-darwin",
                    "fnos-cli-x86_64-apple-darwin",
                ]
            } else {
                &[
                    "fnos-cli",
                    "fnos-cli-x86_64-unknown-linux-gnu",
                    "fnos-cli-aarch64-unknown-linux-gnu",
                ]
            };
            for name in candidates {
                let p = dir.join(name);
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    PathBuf::from(if cfg!(windows) {
        "fnos-cli.exe"
    } else {
        "fnos-cli"
    })
}

pub struct FnosCliProvider {
    bin_path: PathBuf,
    config_dir: Option<PathBuf>,
    connection: RwLock<FnosConnectionConfig>,
}

impl FnosCliProvider {
    pub fn new(
        bin_path: PathBuf,
        config_dir: Option<PathBuf>,
        connection: FnosConnectionConfig,
    ) -> Self {
        Self {
            bin_path,
            config_dir,
            connection: RwLock::new(connection),
        }
    }

    pub fn from_settings(settings: &AppSettings, config_dir: Option<PathBuf>) -> Self {
        Self::new(
            resolve_fnos_cli_bin(),
            config_dir,
            FnosConnectionConfig::from(settings),
        )
    }

    pub fn connection_config(&self) -> FnosConnectionConfig {
        self.connection.read().unwrap().clone()
    }

    pub fn update_connection(&self, cfg: FnosConnectionConfig) {
        *self.connection.write().unwrap() = cfg;
    }

    fn prepare_command(&self, global_args: &[OsString], sub_args: &[OsString]) -> Command {
        let mut cmd = Command::new(&self.bin_path);
        cmd.args(global_args);
        cmd.args(sub_args);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.env("FNOS_CLI_SESSION_STORAGE", "file");
        if let Some(dir) = &self.config_dir {
            let _ = std::fs::create_dir_all(dir);
            cmd.env("FNOS_CLI_CONFIG_DIR", dir);
        }
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    pub async fn run_cli(
        &self,
        sub_args: &[&str],
        timeout_override: Option<u64>,
    ) -> AppResult<Value> {
        let os_args: Vec<OsString> = sub_args.iter().map(OsString::from).collect();
        self.run_cli_os(&os_args, timeout_override).await
    }

    pub async fn run_cli_os(
        &self,
        sub_args: &[OsString],
        timeout_override: Option<u64>,
    ) -> AppResult<Value> {
        let cfg = self.connection_config();
        let global_args = build_fnos_global_args(&cfg);
        let timeout_secs = timeout_override
            .map(|t| t.max(cfg.timeout_secs))
            .unwrap_or(cfg.timeout_secs)
            .clamp(10, 1800);

        let mut cmd = self.prepare_command(&global_args, sub_args);
        let output =
            tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output())
                .await
                .map_err(|_| {
                    AppError::NasUnavailable(format!(
                        "飞牛 fnos-cli 执行超时（超过 {timeout_secs} 秒）"
                    ))
                })?
                .map_err(|e| {
                    AppError::NasUnavailable(format!(
                        "无法启动飞牛 fnos-cli（{}）：{e}",
                        self.bin_path.display()
                    ))
                })?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if let Some(val) = parse_json_output(&stdout) {
            if is_fnos_error_value(&val) {
                let msg = extract_fnos_error_message(&val, &stderr);
                return Err(classify_fnos_error(&msg));
            }
            if output.status.success() {
                return Ok(val);
            }
            let msg = extract_fnos_error_message(&val, &stderr);
            return Err(classify_fnos_error(&msg));
        }

        if !output.status.success() {
            let detail = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                format!("fnos-cli exited with status {}", output.status)
            };
            return Err(classify_fnos_error(&detail));
        }

        Ok(json!({ "raw": stdout }))
    }

    /// Step 1 of fnOS two-step OAuth2 PKCE flow: generate browser authorization URL.
    pub async fn auth_start(&self) -> AppResult<FnosOAuthStart> {
        let cfg = self.connection_config();
        if cfg
            .host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            return Err(AppError::Validation(
                "请先填写飞牛 NAS 主机地址（IP 或飞牛 Connect 域名）并保存".into(),
            ));
        }
        let val = self
            .run_cli(&["login", "--authorize-only"], Some(30))
            .await?;
        let url = pick_nested_str(&val, &["authorization_url", "authorize_url", "url"])
            .ok_or_else(|| {
                AppError::NasUnavailable(format!("未能从 fnos-cli 获取授权链接：{val}"))
            })?;
        let pending = val
            .get("authorization_pending")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let expires_in = val
            .get("expires_in")
            .and_then(|v| v.as_u64())
            .unwrap_or(300);
        Ok(FnosOAuthStart {
            authorization_url: url,
            authorization_pending: pending,
            expires_in,
        })
    }

    /// Step 2 of fnOS two-step OAuth2 PKCE flow: exchange user-pasted one-time authorization code.
    pub async fn auth_exchange_code(&self, code: &str) -> AppResult<FnosAuthStatus> {
        let clean = code.trim();
        if clean.is_empty() || clean.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(AppError::Validation(
                "请输入有效的飞牛一次性授权码（不能包含空格或换行）".into(),
            ));
        }
        let args = vec![
            OsString::from("login"),
            OsString::from("--code"),
            OsString::from(clean),
        ];
        self.run_cli_os(&args, Some(45)).await?;
        self.auth_status().await
    }

    /// Probe current fnOS connection & login state via read-only `system info`.
    pub async fn auth_status(&self) -> AppResult<FnosAuthStatus> {
        let cfg = self.connection_config();
        if cfg
            .host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            return Ok(FnosAuthStatus {
                logged_in: false,
                profile: cfg.profile,
                host: cfg.host,
                port: cfg.port,
                scheme: cfg.scheme,
                device_name: None,
                trim_version: None,
                error: Some("尚未配置飞牛 NAS 主机地址".into()),
            });
        }
        match self.run_cli(&["system", "info"], Some(20)).await {
            Ok(val) => {
                let device_name = pick_nested_str(
                    &val,
                    &[
                        "hostName",
                        "hostname",
                        "host_name",
                        "deviceName",
                        "machineName",
                        "model",
                    ],
                );
                let trim_version = pick_nested_str(
                    &val,
                    &["trimVersion", "trim_version", "version", "osVersion"],
                );
                Ok(FnosAuthStatus {
                    logged_in: true,
                    profile: cfg.profile,
                    host: cfg.host,
                    port: cfg.port,
                    scheme: cfg.scheme,
                    device_name,
                    trim_version,
                    error: None,
                })
            }
            Err(e) => Ok(FnosAuthStatus {
                logged_in: false,
                profile: cfg.profile,
                host: cfg.host,
                port: cfg.port,
                scheme: cfg.scheme,
                device_name: None,
                trim_version: None,
                error: Some(e.to_string()),
            }),
        }
    }

    pub async fn logout(&self) -> AppResult<()> {
        let _ = self.run_cli(&["logout"], Some(15)).await?;
        Ok(())
    }

    pub async fn doctor(&self) -> AppResult<NasDoctorReport> {
        let cfg = self.connection_config();
        let configured_host = cfg.host.as_ref().map(|h| format!("{h}:{}", cfg.port));
        let started = Instant::now();
        match self.run_cli(&["system", "info"], Some(20)).await {
            Ok(val) => Ok(NasDoctorReport {
                ok: true,
                configured_mode: cfg.scheme.clone(),
                configured_host: configured_host.clone(),
                effective_mode: Some(cfg.scheme),
                effective_host: configured_host,
                latency_ms: started.elapsed().as_millis() as u64,
                details: val,
                error: None,
            }),
            Err(e) => Ok(NasDoctorReport {
                ok: false,
                configured_mode: cfg.scheme.clone(),
                configured_host,
                effective_mode: None,
                effective_host: None,
                latency_ms: started.elapsed().as_millis() as u64,
                details: json!({}),
                error: Some(e.to_string()),
            }),
        }
    }
}

fn parse_json_output(stdout: &str) -> Option<Value> {
    if stdout.is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<Value>(stdout) {
        return Some(v);
    }
    // Some CLI commands emit status lines before the final JSON payload.
    for line in stdout.lines().rev() {
        let trimmed = line.trim();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                return Some(v);
            }
        }
    }
    None
}

fn is_fnos_error_value(val: &Value) -> bool {
    if let Some(res) = val.get("result").and_then(|v| v.as_str()) {
        if res.eq_ignore_ascii_case("fail") || res.eq_ignore_ascii_case("error") {
            return true;
        }
    }
    if let Some(ok) = val.get("ok").and_then(|v| v.as_bool()) {
        if !ok {
            return true;
        }
    }
    if let Some(errno) = val.get("errno").and_then(|v| v.as_i64()) {
        if errno != 0 {
            return true;
        }
    }
    false
}

fn extract_fnos_error_message(val: &Value, stderr: &str) -> String {
    if let Some(msg) = pick_nested_str(val, &["errmsg", "message", "error", "msg", "detail"]) {
        if let Some(errno) = val.get("errno").and_then(|v| v.as_i64()) {
            return format!("fnOS 错误 ({errno}): {msg}");
        }
        return msg;
    }
    if !stderr.is_empty() {
        return stderr.to_string();
    }
    val.to_string()
}

fn classify_fnos_error(msg: &str) -> AppError {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("unauthorized")
        || lower.contains("not logged in")
        || lower.contains("no session")
        || lower.contains("token")
        || lower.contains("未登录")
        || lower.contains("重新登录")
        || lower.contains("401")
    {
        AppError::NasAuthRequired(msg.to_string())
    } else {
        AppError::NasUnavailable(msg.to_string())
    }
}

fn pick_nested_str(val: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = val.get(*k).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    for container in ["data", "rsp", "result", "info"] {
        if let Some(sub) = val.get(container) {
            for k in keys {
                if let Some(s) = sub.get(*k).and_then(|v| v.as_str()) {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_fnos_global_args_includes_host_port_scheme_and_flags() {
        let cfg = FnosConnectionConfig {
            profile: "my_fnos".into(),
            host: Some("192.168.1.88".into()),
            port: 5666,
            scheme: "http".into(),
            allow_insecure_http: true,
            tls_insecure: true,
            timeout_secs: 30,
        };
        let args: Vec<String> = build_fnos_global_args(&cfg)
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "--profile",
                "my_fnos",
                "--host",
                "192.168.1.88",
                "--port",
                "5666",
                "--scheme",
                "http",
                "--allow-insecure-http",
                "--tls-insecure",
            ]
        );
    }

    #[test]
    fn parse_and_classify_fnos_json_responses() {
        let ok = parse_json_output(r#"{"result":"succ","data":{"hostName":"fnos-box"}}"#).unwrap();
        assert!(!is_fnos_error_value(&ok));
        assert_eq!(
            pick_nested_str(&ok, &["hostName"]).as_deref(),
            Some("fnos-box")
        );

        let err =
            parse_json_output(r#"{"result":"fail","errno":401,"errmsg":"token expired"}"#).unwrap();
        assert!(is_fnos_error_value(&err));
        let msg = extract_fnos_error_message(&err, "");
        assert!(matches!(
            classify_fnos_error(&msg),
            AppError::NasAuthRequired(_)
        ));
    }
}
