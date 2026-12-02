use crate::error::{AppError, AppResult};
use crate::patrol::{format_bytes_human, DualNasPatrolReport};
use crate::storage::BackupAuditPair;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetInventoryReport {
    pub generated_at_utc: String,
    pub zspace_containers: usize,
    pub fnos_containers: usize,
    pub zspace_composes: usize,
    pub fnos_composes: usize,
    pub backup_pairs: usize,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxFileMeta {
    pub name: String,
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiInboxSuggestion {
    pub original_name: String,
    pub suggested_name: String,
    pub suggested_dir: String,
    pub category: String,
    pub tags: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiInboxPlan {
    pub generated_at_utc: String,
    pub vendor: String,
    pub inbox_dir: String,
    pub source: String, // "local_llm" | "local_rules"
    pub model: Option<String>,
    pub note: Option<String>,
    pub suggestions: Vec<AiInboxSuggestion>,
    pub markdown: String,
}

/// Strictly enforce that local AI endpoints point ONLY to private LAN, loopback,
/// Tailscale CGNAT (`100.64.0.0/10`), or `.local`/`.lan` hostnames so NAS metadata never leaves the home network.
pub fn validate_local_ai_endpoint(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::Validation("本地 AI 接口地址不能为空".into()));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::Validation(
            "本地 AI 接口地址不能包含空格或控制字符".into(),
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
        .ok_or_else(|| {
            AppError::Validation(
                "本地 AI 接口地址必须以 http:// 或 https:// 开头（例如 http://192.168.1.50:11434/v1）"
                    .into(),
            )
        })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err(AppError::Validation("本地 AI 接口缺少主机名或 IP".into()));
    }

    let allowed = if host == "localhost"
        || host.ends_with(".local")
        || host.ends_with(".lan")
        || host.ends_with(".internal")
        || host.ends_with(".ts.net")
    {
        true
    } else if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        match ip {
            std::net::IpAddr::V4(v4) => {
                let o = v4.octets();
                let is_cgnat = o[0] == 100 && (o[1] & 0b1100_0000) == 64; // Tailscale 100.64.0.0/10
                v4.is_loopback() || v4.is_private() || v4.is_link_local() || is_cgnat
            }
            std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
        }
    } else {
        false
    };

    if !allowed {
        return Err(AppError::Validation(
            "安全限制：本地 AI 接口仅允许内网 IP（192.168/10/172.16/100.64 Tailscale）、localhost 或 .local 域名，禁止连接公网模型"
                .into(),
        ));
    }

    Ok(trimmed.to_string())
}

fn extract_names(val: Option<&Value>, keys: &[&str], name_keys: &[&str]) -> Vec<String> {
    let Some(root) = val else {
        return Vec::new();
    };
    let arr = if let Some(a) = root.as_array() {
        Some(a)
    } else {
        keys.iter()
            .find_map(|k| root.get(*k).and_then(|v| v.as_array()))
    };
    let Some(items) = arr else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        for nk in name_keys {
            if let Some(v) = item.get(*nk) {
                if let Some(s) = v.as_str() {
                    let t = s.trim().trim_start_matches('/');
                    if !t.is_empty() {
                        out.push(t.to_string());
                        break;
                    }
                } else if let Some(arr_n) = v.as_array() {
                    if let Some(first) = arr_n.first().and_then(|x| x.as_str()) {
                        let t = first.trim().trim_start_matches('/');
                        if !t.is_empty() {
                            out.push(t.to_string());
                            break;
                        }
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn build_asset_inventory(
    patrol: &DualNasPatrolReport,
    zs_containers_val: Option<&Value>,
    fn_containers_val: Option<&Value>,
    zs_compose_val: Option<&Value>,
    fn_compose_val: Option<&Value>,
    backup_pairs: &[BackupAuditPair],
) -> AssetInventoryReport {
    let generated_at_utc = Utc::now().to_rfc3339();
    let zs_c = extract_names(
        zs_containers_val,
        &["list", "containers", "data", "items"],
        &["name", "Names", "container_name", "Id"],
    );
    let fn_c = extract_names(
        fn_containers_val,
        &["list", "containers", "data", "items"],
        &["name", "Names", "container_name", "Id"],
    );
    let zs_p = extract_names(
        zs_compose_val,
        &["list", "projects", "stacks", "data", "items"],
        &["projectName", "project_name", "name", "Name"],
    );
    let fn_p = extract_names(
        fn_compose_val,
        &["list", "projects", "stacks", "data", "items"],
        &["projectName", "project_name", "name", "Name"],
    );

    let mut md = String::new();
    md.push_str("# 家庭数字资产盘点与应急恢复手册\n\n");
    md.push_str(&format!("- 盘点时间（UTC）：`{generated_at_utc}`\n"));
    md.push_str(&format!(
        "- 资产规模：Docker 容器 `{}`（极空间 `{}` / 飞牛 `{}`） · Compose 栈 `{}` · 异地备份映射 `{}` 组\n\n",
        zs_c.len() + fn_c.len(),
        zs_c.len(),
        fn_c.len(),
        zs_p.len() + fn_p.len(),
        backup_pairs.len()
    ));

    md.push_str("## 1. 节点与存储总览\n\n");
    md.push_str("| 设备 | 状态 | 权限护栏 | CPU / 内存 | 硬盘 | 存储池 |\n");
    md.push_str("| :--- | :--- | :--- | :--- | :--- | :--- |\n");
    for n in &patrol.nodes {
        let st = if !n.configured {
            "未配置"
        } else if n.online {
            "🟢 在线"
        } else {
            "🔴 离线"
        };
        let pools_str = if n.pools.is_empty() {
            "-".to_string()
        } else {
            n.pools
                .iter()
                .map(|p| {
                    format!(
                        "{}（剩 {}/{}）",
                        p.name,
                        format_bytes_human(p.free_bytes),
                        format_bytes_human(p.total_bytes)
                    )
                })
                .collect::<Vec<_>>()
                .join("；")
        };
        md.push_str(&format!(
            "| {} ({}) | {} | {} | {} / {} | {} 盘 | {} |\n",
            n.label,
            n.device_name,
            st,
            if n.read_only {
                "只读保护"
            } else {
                "可读写"
            },
            n.cpu_pct
                .map(|v| format!("{v:.0}%"))
                .unwrap_or_else(|| "-".into()),
            n.mem_pct
                .map(|v| format!("{v:.0}%"))
                .unwrap_or_else(|| "-".into()),
            n.disks_total,
            pools_str
        ));
    }

    md.push_str("\n## 2. 服务与容器清单\n\n");
    md.push_str(&format!(
        "- **极空间 Compose 栈 ({})**：{}\n",
        zs_p.len(),
        if zs_p.is_empty() {
            "无".into()
        } else {
            zs_p.join(", ")
        }
    ));
    md.push_str(&format!(
        "- **极空间容器 ({})**：{}\n",
        zs_c.len(),
        if zs_c.is_empty() {
            "无".into()
        } else {
            zs_c.join(", ")
        }
    ));
    md.push_str(&format!(
        "- **飞牛 Compose 栈 ({})**：{}\n",
        fn_p.len(),
        if fn_p.is_empty() {
            "无".into()
        } else {
            fn_p.join(", ")
        }
    ));
    md.push_str(&format!(
        "- **飞牛容器 ({})**：{}\n",
        fn_c.len(),
        if fn_c.is_empty() {
            "无".into()
        } else {
            fn_c.join(", ")
        }
    ));

    md.push_str("\n## 3. 异地备份映射清单\n\n");
    if backup_pairs.is_empty() {
        md.push_str("- 尚未在「备份审计」中配置目录映射。\n");
    } else {
        for p in backup_pairs {
            md.push_str(&format!(
                "- **{}**：`{}`（极空间） ↔ `{}`（飞牛，扫描深度 {} 层）\n",
                p.name, p.zspace_dir, p.fnos_dir, p.max_depth
            ));
        }
    }

    md.push_str("\n## 4. 应急恢复核查清单\n\n");
    md.push_str(
        "1. **异地节点失联排查**：优先确认 Tailscale / 飞牛 Connect 状态，检查路由器供电与宽带。\n",
    );
    md.push_str("2. **低空间应急**：若主盘剩余低于告警阈值，先运行「影音/查重」生成清理计划，确认后再释放。\n");
    md.push_str("3. **授权与凭据**：ZSpace Kit 本地凭据采用文件存储（应用数据目录 `zspace-cli` / `fnos-cli`），重装系统后在设置页重新扫码 / OAuth 授权即可恢复，不影响 NAS 原始数据。\n");

    AssetInventoryReport {
        generated_at_utc,
        zspace_containers: zs_c.len(),
        fnos_containers: fn_c.len(),
        zspace_composes: zs_p.len(),
        fnos_composes: fn_p.len(),
        backup_pairs: backup_pairs.len(),
        markdown: md,
    }
}

pub fn build_inbox_ai_prompt(vendor: &str, inbox_dir: &str, files: &[InboxFileMeta]) -> String {
    let list = files
        .iter()
        .take(30)
        .map(|f| format!("- {} ({})", f.name, format_bytes_human(f.size)))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "你是家庭 NAS 文件归档助手。目标设备：{vendor}，收件箱目录：{inbox_dir}。\n\
        请根据以下文件名和大小，为每个文件给出归档建议，严格返回 JSON 数组（不要输出多余解释），每项包含字段：\n\
        original_name, suggested_name, suggested_dir, category, tags(字符串数组), reason。\n\n\
        待归档文件：\n{list}"
    )
}

pub fn parse_ai_suggestions_json(raw: &str) -> Option<Vec<AiInboxSuggestion>> {
    let trimmed = raw.trim();
    let candidate = if let Some(start) = trimmed.find('[') {
        if let Some(end) = trimmed.rfind(']') {
            &trimmed[start..=end]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    serde_json::from_str::<Vec<AiInboxSuggestion>>(candidate).ok()
}

pub fn rule_based_inbox_suggestions(
    vendor: &str,
    inbox_dir: &str,
    files: &[InboxFileMeta],
) -> Vec<AiInboxSuggestion> {
    let base = if vendor == "fnos" {
        "/vol1"
    } else {
        "/我的文件"
    };
    files
        .iter()
        .take(50)
        .map(|f| {
            let lower = f.name.to_ascii_lowercase();
            let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            let (category, dir, tags, reason) = if lower.contains("发票")
                || lower.contains("invoice")
                || lower.contains("receipt")
                || lower.contains("账单")
            {
                (
                    "票据账单",
                    format!("{base}/财务票据"),
                    vec!["票据".into(), "待核对".into()],
                    "文件名包含票据/账单关键词",
                )
            } else if matches!(
                ext,
                "jpg" | "jpeg" | "png" | "heic" | "webp" | "raw" | "dng"
            ) {
                (
                    "图片素材",
                    format!("{base}/相册与图片"),
                    vec!["图片".into()],
                    "图片/照片格式文件",
                )
            } else if matches!(ext, "mkv" | "mp4" | "mov" | "avi" | "ts") {
                (
                    "影音视频",
                    format!("{base}/影音库"),
                    vec!["视频".into()],
                    "视频媒体文件",
                )
            } else if matches!(
                ext,
                "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "md" | "txt"
            ) {
                (
                    "文档资料",
                    format!("{base}/文档归档"),
                    vec!["文档".into()],
                    "办公文档或文本资料",
                )
            } else if matches!(
                ext,
                "zip" | "rar" | "7z" | "tar" | "gz" | "dmg" | "exe" | "msi"
            ) {
                (
                    "安装包与归档",
                    format!("{base}/软件与压缩包"),
                    vec!["归档".into()],
                    "压缩包或软件安装镜像",
                )
            } else {
                (
                    "其他文件",
                    format!("{inbox_dir}/待分类"),
                    vec!["待分类".into()],
                    "未命中特定扩展名规则，建议人工确认",
                )
            };

            AiInboxSuggestion {
                original_name: f.name.clone(),
                suggested_name: f.name.clone(),
                suggested_dir: dir,
                category: category.into(),
                tags,
                reason: reason.into(),
            }
        })
        .collect()
}

pub fn finalize_ai_inbox_plan(
    vendor: &str,
    inbox_dir: &str,
    source: &str,
    model: Option<String>,
    note: Option<String>,
    suggestions: Vec<AiInboxSuggestion>,
) -> AiInboxPlan {
    let generated_at_utc = Utc::now().to_rfc3339();
    let mut md = String::new();
    md.push_str(&format!("# 家庭 AI 收件箱归档建议（{vendor}）\n\n"));
    md.push_str(&format!("- 收件箱目录：`{inbox_dir}`\n"));
    md.push_str(&format!(
        "- 生成引擎：`{}`{}\n\n",
        source,
        model
            .as_deref()
            .map(|m| format!("（模型 `{m}`）"))
            .unwrap_or_default()
    ));
    md.push_str("| 原文件 | 分类 | 建议归档目录 | 标签 | 说明 |\n");
    md.push_str("| :--- | :--- | :--- | :--- | :--- |\n");
    for s in &suggestions {
        md.push_str(&format!(
            "| `{}` | {} | `{}` | {} | {} |\n",
            s.original_name,
            s.category,
            s.suggested_dir,
            s.tags.join(", "),
            s.reason
        ));
    }
    AiInboxPlan {
        generated_at_utc,
        vendor: vendor.to_string(),
        inbox_dir: inbox_dir.to_string(),
        source: source.to_string(),
        model,
        note,
        suggestions,
        markdown: md,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_ai_endpoint_validator_allows_lan_and_blocks_public() {
        assert!(validate_local_ai_endpoint("http://192.168.1.50:11434/v1").is_ok());
        assert!(validate_local_ai_endpoint("http://127.0.0.1:11434/v1").is_ok());
        assert!(validate_local_ai_endpoint("http://100.88.12.3:8000/v1").is_ok());
        assert!(validate_local_ai_endpoint("http://bj-home.local:11434/v1").is_ok());
        assert!(validate_local_ai_endpoint("https://api.openai.com/v1").is_err());
        assert!(validate_local_ai_endpoint("http://8.8.8.8:11434/v1").is_err());
    }

    #[test]
    fn rule_based_suggestions_classify_invoice_and_video() {
        let files = vec![
            InboxFileMeta {
                name: "2026_水电发票.pdf".into(),
                path: "/downloads/2026_水电发票.pdf".into(),
                size: 120_000,
            },
            InboxFileMeta {
                name: "trip.mp4".into(),
                path: "/downloads/trip.mp4".into(),
                size: 50_000_000,
            },
        ];
        let res = rule_based_inbox_suggestions("zspace", "/downloads", &files);
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].category, "票据账单");
        assert_eq!(res[1].category, "影音视频");
    }
}
