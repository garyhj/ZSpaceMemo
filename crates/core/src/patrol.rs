use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatrolPoolSummary {
    pub name: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub used_pct: f64,
    pub low_space: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatrolAlert {
    pub level: String, // "error" | "warn" | "info"
    pub category: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatrolNodeReport {
    pub vendor: String, // "zspace" | "fnos"
    pub label: String,
    pub configured: bool,
    pub read_only: bool,
    pub online: bool,
    pub latency_ms: u64,
    pub device_name: String,
    pub os_version: String,
    pub cpu_pct: Option<f64>,
    pub mem_pct: Option<f64>,
    pub max_disk_temp_c: Option<f64>,
    pub pools: Vec<PatrolPoolSummary>,
    pub disks_total: usize,
    pub disks_unhealthy: usize,
    pub containers_total: usize,
    pub containers_running: usize,
    pub containers_stopped: usize,
    pub alerts: Vec<PatrolAlert>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DualNasPatrolReport {
    pub generated_at_utc: String,
    pub storage_warn_pct: u8,
    pub min_free_gb: u32,
    pub all_online: bool,
    pub total_alerts: usize,
    pub error_alerts: usize,
    pub warn_alerts: usize,
    pub nodes: Vec<PatrolNodeReport>,
    pub markdown: String,
}

#[allow(clippy::too_many_arguments)]
pub fn build_node_report(
    vendor: &str,
    label: &str,
    configured: bool,
    read_only: bool,
    latency_ms: u64,
    system_val: Option<&Value>,
    storage_val: Option<&Value>,
    disk_val: Option<&Value>,
    containers_val: Option<&Value>,
    probe_error: Option<String>,
    warn_pct: u8,
    min_free_gb: u32,
) -> PatrolNodeReport {
    let mut alerts = Vec::new();
    let online = configured
        && probe_error.is_none()
        && (system_val.is_some() || storage_val.is_some() || disk_val.is_some());

    if !configured {
        return PatrolNodeReport {
            vendor: vendor.to_string(),
            label: label.to_string(),
            configured: false,
            read_only,
            online: false,
            latency_ms,
            device_name: "-".into(),
            os_version: "-".into(),
            cpu_pct: None,
            mem_pct: None,
            max_disk_temp_c: None,
            pools: Vec::new(),
            disks_total: 0,
            disks_unhealthy: 0,
            containers_total: 0,
            containers_running: 0,
            containers_stopped: 0,
            alerts: vec![PatrolAlert {
                level: "info".into(),
                category: "config".into(),
                message: format!("{label} 尚未配置连接地址"),
            }],
            error: probe_error,
        };
    }

    if !online {
        let msg = probe_error
            .clone()
            .unwrap_or_else(|| "无法连接或尚未完成授权".into());
        alerts.push(PatrolAlert {
            level: "error".into(),
            category: "connectivity".into(),
            message: format!("{label} 离线或不可达：{msg}"),
        });
        return PatrolNodeReport {
            vendor: vendor.to_string(),
            label: label.to_string(),
            configured: true,
            read_only,
            online: false,
            latency_ms,
            device_name: "-".into(),
            os_version: "-".into(),
            cpu_pct: None,
            mem_pct: None,
            max_disk_temp_c: None,
            pools: Vec::new(),
            disks_total: 0,
            disks_unhealthy: 0,
            containers_total: 0,
            containers_running: 0,
            containers_stopped: 0,
            alerts,
            error: Some(msg),
        };
    }

    let sys_objs = system_val.map(collect_objects).unwrap_or_default();
    let device_name = pick_str_from(
        &sys_objs,
        &[
            "hostName",
            "hostname",
            "host_name",
            "deviceName",
            "device_name",
            "name",
            "model",
        ],
    )
    .unwrap_or_else(|| label.to_string());
    let os_version = pick_str_from(
        &sys_objs,
        &[
            "trimVersion",
            "trim_version",
            "sys_version",
            "zos_version",
            "osVersion",
            "version",
        ],
    )
    .unwrap_or_else(|| "-".into());

    let cpu_pct = pick_pct_from(
        &sys_objs,
        &["cpu_usage", "cpuUsage", "cpuBusy", "cpu_percent", "cpu"],
    );
    let mem_pct = pick_pct_from(
        &sys_objs,
        &[
            "mem_usage",
            "memUsage",
            "memPercent",
            "mem_percent",
            "memory_usage",
            "memory",
        ],
    );

    // Storage pools
    let pools = extract_pools(storage_val, disk_val, warn_pct, min_free_gb);
    for pool in &pools {
        if pool.low_space {
            alerts.push(PatrolAlert {
                level: "warn".into(),
                category: "storage".into(),
                message: format!(
                    "存储池「{}」剩余空间偏低：剩余 {}（已用 {:.1}%）",
                    pool.name,
                    format_bytes_human(pool.free_bytes),
                    pool.used_pct
                ),
            });
        }
    }

    // Disks & SMART health
    let disk_items = extract_disk_items(disk_val, storage_val);
    let disks_total = disk_items.len();
    let mut disks_unhealthy = 0usize;
    let mut max_temp: Option<f64> = None;
    for d in &disk_items {
        if let Some(t) = pick_num(d, &["temperature", "temp", "disk_temp"]) {
            if t > 0.0 && t < 120.0 {
                max_temp = Some(max_temp.map_or(t, |cur| cur.max(t)));
            }
        }
        let health = pick_str_single(d, &["health", "smart_status", "smartStatus", "status"])
            .unwrap_or_default()
            .to_ascii_lowercase();
        if health.contains("fail")
            || health.contains("err")
            || health.contains("warn")
            || health.contains("bad")
            || health.contains("abnormal")
            || health.contains("异常")
        {
            disks_unhealthy += 1;
        }
    }
    if disks_unhealthy > 0 {
        alerts.push(PatrolAlert {
            level: "error".into(),
            category: "disk".into(),
            message: format!("检测到 {disks_unhealthy} 块硬盘健康状态异常"),
        });
    }
    if let Some(t) = max_temp {
        if t >= 55.0 {
            alerts.push(PatrolAlert {
                level: "warn".into(),
                category: "thermal".into(),
                message: format!("硬盘最高温度偏高：{t:.0}°C"),
            });
        }
    }

    // Docker containers
    let container_items = containers_val
        .map(extract_container_items)
        .unwrap_or_default();
    let containers_total = container_items.len();
    let mut containers_running = 0usize;
    let mut containers_stopped = 0usize;
    for c in &container_items {
        let state = pick_str_single(c, &["state", "State", "status", "Status"])
            .unwrap_or_default()
            .to_ascii_lowercase();
        if state == "running" || state.starts_with("up") {
            containers_running += 1;
        } else {
            containers_stopped += 1;
        }
    }

    PatrolNodeReport {
        vendor: vendor.to_string(),
        label: label.to_string(),
        configured: true,
        read_only,
        online: true,
        latency_ms,
        device_name,
        os_version,
        cpu_pct,
        mem_pct,
        max_disk_temp_c: max_temp,
        pools,
        disks_total,
        disks_unhealthy,
        containers_total,
        containers_running,
        containers_stopped,
        alerts,
        error: None,
    }
}

pub fn finalize_patrol_report(
    nodes: Vec<PatrolNodeReport>,
    storage_warn_pct: u8,
    min_free_gb: u32,
) -> DualNasPatrolReport {
    let generated_at_utc = Utc::now().to_rfc3339();
    let configured_nodes: Vec<&PatrolNodeReport> = nodes.iter().filter(|n| n.configured).collect();
    let all_online = !configured_nodes.is_empty() && configured_nodes.iter().all(|n| n.online);
    let mut error_alerts = 0usize;
    let mut warn_alerts = 0usize;
    for n in &nodes {
        for a in &n.alerts {
            if a.level == "error" {
                error_alerts += 1;
            } else if a.level == "warn" {
                warn_alerts += 1;
            }
        }
    }
    let total_alerts = error_alerts + warn_alerts;
    let markdown = render_patrol_markdown(
        &generated_at_utc,
        &nodes,
        storage_warn_pct,
        min_free_gb,
        all_online,
        error_alerts,
        warn_alerts,
    );

    DualNasPatrolReport {
        generated_at_utc,
        storage_warn_pct,
        min_free_gb,
        all_online,
        total_alerts,
        error_alerts,
        warn_alerts,
        nodes,
        markdown,
    }
}

pub fn render_patrol_markdown(
    generated_at_utc: &str,
    nodes: &[PatrolNodeReport],
    storage_warn_pct: u8,
    min_free_gb: u32,
    all_online: bool,
    error_alerts: usize,
    warn_alerts: usize,
) -> String {
    let mut out = String::new();
    let badge = if error_alerts > 0 {
        "🔴 发现异常"
    } else if warn_alerts > 0 {
        "🟡 存在提醒"
    } else if all_online {
        "🟢 全部正常"
    } else {
        "⚪ 部分未配置"
    };

    out.push_str(&format!("# 双 NAS 联合巡检报告（{badge}）\n\n"));
    out.push_str(&format!("- 生成时间（UTC）：`{generated_at_utc}`\n"));
    out.push_str(&format!(
        "- 告警阈值：存储已用 >= `{storage_warn_pct}%` 或剩余 < `{min_free_gb} GB`\n\n"
    ));

    out.push_str("| 设备 | 状态 | 延迟 | 权限 | CPU / 内存 | 硬盘 | Docker |\n");
    out.push_str("| :--- | :--- | ---: | :--- | :--- | :--- | :--- |\n");
    for n in nodes {
        let st = if !n.configured {
            "未配置"
        } else if n.online {
            "🟢 在线"
        } else {
            "🔴 离线"
        };
        let perm = if n.read_only {
            "只读保护"
        } else {
            "可读写"
        };
        let cpu_mem = format!(
            "{} / {}",
            n.cpu_pct
                .map(|v| format!("{v:.0}%"))
                .unwrap_or_else(|| "-".into()),
            n.mem_pct
                .map(|v| format!("{v:.0}%"))
                .unwrap_or_else(|| "-".into())
        );
        let disk_str = if n.disks_total > 0 {
            format!(
                "{} 盘{}",
                n.disks_total,
                if n.disks_unhealthy > 0 {
                    format!(" ({} 异常)", n.disks_unhealthy)
                } else {
                    String::new()
                }
            )
        } else {
            "-".into()
        };
        let docker_str = if n.containers_total > 0 {
            format!("{}/{} 运行中", n.containers_running, n.containers_total)
        } else {
            "-".into()
        };
        out.push_str(&format!(
            "| {} ({}) | {} | {} ms | {} | {} | {} | {} |\n",
            n.label, n.device_name, st, n.latency_ms, perm, cpu_mem, disk_str, docker_str
        ));
    }

    for n in nodes {
        if !n.pools.is_empty() {
            out.push_str(&format!("\n### {} 存储池\n", n.label));
            for p in &n.pools {
                let flag = if p.low_space { " ⚠️ 低空间" } else { "" };
                out.push_str(&format!(
                    "- **{}**：剩余 {} / 总计 {}（已用 {:.1}%）{}\n",
                    p.name,
                    format_bytes_human(p.free_bytes),
                    format_bytes_human(p.total_bytes),
                    p.used_pct,
                    flag
                ));
            }
        }
    }

    let active_alerts: Vec<(&str, &PatrolAlert)> = nodes
        .iter()
        .flat_map(|n| {
            n.alerts
                .iter()
                .filter(|a| a.level != "info")
                .map(move |a| (n.label.as_str(), a))
        })
        .collect();
    if !active_alerts.is_empty() {
        out.push_str("\n### 告警明细\n");
        for (label, a) in active_alerts {
            let icon = if a.level == "error" { "🔴" } else { "🟡" };
            out.push_str(&format!("- {icon} **[{label}]** {}\n", a.message));
        }
    }

    out
}

pub fn format_bytes_human(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut n = bytes as f64;
    let mut idx = 0usize;
    while n >= 1024.0 && idx < UNITS.len() - 1 {
        n /= 1024.0;
        idx += 1;
    }
    if idx >= 3 {
        format!("{n:.2} {}", UNITS[idx])
    } else {
        format!("{n:.1} {}", UNITS[idx])
    }
}

fn collect_objects(root: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    let mut queue = vec![root];
    while let Some(cur) = queue.pop() {
        if out.len() >= 48 {
            break;
        }
        if let Some(obj) = cur.as_object() {
            out.push(cur);
            for (k, v) in obj {
                if matches!(
                    k.as_str(),
                    "disks" | "disk_list" | "pools" | "pool_list" | "mounts" | "processes"
                ) {
                    continue;
                }
                if v.is_object() || v.is_array() {
                    queue.push(v);
                }
            }
        } else if let Some(arr) = cur.as_array() {
            for item in arr.iter().take(4) {
                if item.is_object() {
                    queue.push(item);
                }
            }
        }
    }
    out
}

fn pick_str_single(val: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = val.get(*k).and_then(|v| v.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn pick_str_from(objs: &[&Value], keys: &[&str]) -> Option<String> {
    for obj in objs {
        if let Some(s) = pick_str_single(obj, keys) {
            return Some(s);
        }
    }
    None
}

fn pick_num(val: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = val.get(*k) {
            if let Some(n) = v.as_f64() {
                if n.is_finite() {
                    return Some(n);
                }
            }
            if let Some(s) = v.as_str() {
                let cleaned = s.trim().trim_end_matches('%');
                if let Ok(n) = cleaned.parse::<f64>() {
                    if n.is_finite() {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

fn pick_pct_from(objs: &[&Value], keys: &[&str]) -> Option<f64> {
    for obj in objs {
        if let Some(n) = pick_num(obj, keys) {
            if (0.0..=100.0).contains(&n) {
                return Some((n * 10.0).round() / 10.0);
            }
        }
    }
    None
}

fn extract_pools(
    storage_val: Option<&Value>,
    disk_val: Option<&Value>,
    warn_pct: u8,
    min_free_gb: u32,
) -> Vec<PatrolPoolSummary> {
    let mut raw_items: Vec<&Value> = Vec::new();
    for root in [storage_val, disk_val].into_iter().flatten() {
        collect_named_arrays(
            root,
            &[
                "pool_list",
                "pools",
                "volumes",
                "vols",
                "mounts",
                "list",
                "data",
            ],
            &mut raw_items,
        );
    }

    let min_free_bytes = (min_free_gb as u64) * 1024 * 1024 * 1024;
    let mut seen = std::collections::HashSet::new();
    let mut pools = Vec::new();

    for item in raw_items {
        let total = pick_u64(
            item,
            &[
                "total",
                "total_size",
                "totalSize",
                "size",
                "capacity",
                "total_bytes",
            ],
        )
        .unwrap_or(0);
        if total < 1024 * 1024 * 1024 {
            // Skip tiny pseudo mounts (< 1 GB)
            continue;
        }
        let used = pick_u64(
            item,
            &["used", "used_size", "usedSize", "used_bytes", "alloc"],
        );
        let free = pick_u64(
            item,
            &[
                "free",
                "avail",
                "available",
                "free_size",
                "freeSize",
                "free_bytes",
            ],
        );
        let (used_bytes, free_bytes) = match (used, free) {
            (Some(u), Some(f)) => (u, f),
            (Some(u), None) => (u, total.saturating_sub(u)),
            (None, Some(f)) => (total.saturating_sub(f), f),
            (None, None) => continue,
        };
        let name = pick_str_single(
            item,
            &[
                "name",
                "pool_name",
                "poolName",
                "mount_point",
                "mountPoint",
                "path",
                "uuid",
            ],
        )
        .unwrap_or_else(|| format!("存储池 #{}", pools.len() + 1));
        if !seen.insert(name.clone()) {
            continue;
        }
        let used_pct = if total > 0 {
            ((used_bytes as f64 / total as f64) * 1000.0).round() / 10.0
        } else {
            0.0
        };
        let low_space =
            used_pct >= f64::from(warn_pct) || (min_free_bytes > 0 && free_bytes < min_free_bytes);
        pools.push(PatrolPoolSummary {
            name,
            total_bytes: total,
            used_bytes,
            free_bytes,
            used_pct,
            low_space,
        });
    }
    pools
}

fn extract_disk_items<'a>(
    disk_val: Option<&'a Value>,
    storage_val: Option<&'a Value>,
) -> Vec<&'a Value> {
    let mut out = Vec::new();
    for root in [disk_val, storage_val].into_iter().flatten() {
        collect_named_arrays(root, &["disks", "disk_list", "diskList"], &mut out);
        if out.is_empty() {
            if let Some(arr) = root.as_array() {
                for item in arr {
                    if item.is_object() {
                        out.push(item);
                    }
                }
            } else if let Some(arr) = root.get("data").and_then(|v| v.as_array()) {
                for item in arr {
                    if item.is_object() {
                        out.push(item);
                    }
                }
            }
        }
    }
    out
}

fn extract_container_items(root: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    if let Some(arr) = root.as_array() {
        for item in arr {
            if item.is_object() {
                out.push(item);
            }
        }
        return out;
    }
    collect_named_arrays(root, &["list", "containers", "data", "items"], &mut out);
    out
}

fn collect_named_arrays<'a>(root: &'a Value, keys: &[&str], out: &mut Vec<&'a Value>) {
    let mut queue = vec![root];
    let mut visited = 0usize;
    while let Some(cur) = queue.pop() {
        if visited >= 48 {
            break;
        }
        visited += 1;
        if let Some(obj) = cur.as_object() {
            for k in keys {
                if let Some(arr) = obj.get(*k).and_then(|v| v.as_array()) {
                    for item in arr {
                        if item.is_object() {
                            out.push(item);
                        }
                    }
                }
            }
            for (k, v) in obj {
                if !keys.contains(&k.as_str()) && v.is_object() {
                    queue.push(v);
                }
            }
        }
    }
}

fn pick_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(v) = val.get(*k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(n) = v.as_f64() {
                if n.is_finite() && n >= 0.0 {
                    return Some(n as u64);
                }
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dual_patrol_flags_low_space_offline_and_unhealthy_disk() {
        let tb = 1024u64 * 1024 * 1024 * 1024;
        let zspace_sys = json!({ "hostName": "bj-nas", "version": "ZOS 2.1", "cpu_usage": 18.5, "mem_usage": 46.2 });
        let zspace_stg = json!({
            "pools": [
                { "name": "MG08-Pool", "total": 16 * tb, "used": 14 * tb + 512u64 * 1024 * 1024 * 1024, "free": 1536u64 * 1024 * 1024 * 1024 }
            ]
        });
        let zspace_disk = json!({
            "disks": [
                { "name": "sda", "temperature": 41, "health": "good" },
                { "name": "sdb", "temperature": 58, "health": "warning" }
            ]
        });
        let zspace_docker = json!({
            "list": [
                { "Id": "1", "State": "running" },
                { "Id": "2", "State": "exited" }
            ]
        });

        let n1 = build_node_report(
            "zspace",
            "极空间",
            true,
            false,
            120,
            Some(&zspace_sys),
            Some(&zspace_stg),
            Some(&zspace_disk),
            Some(&zspace_docker),
            None,
            85,
            2048,
        );
        assert!(n1.online);
        assert_eq!(n1.pools.len(), 1);
        assert!(n1.pools[0].low_space);
        assert_eq!(n1.disks_total, 2);
        assert_eq!(n1.disks_unhealthy, 1);
        assert_eq!(n1.containers_running, 1);
        assert_eq!(n1.containers_stopped, 1);

        let n2 = build_node_report(
            "fnos",
            "飞牛 fnOS",
            true,
            true,
            3000,
            None,
            None,
            None,
            None,
            Some("connection refused".into()),
            85,
            2048,
        );
        assert!(!n2.online);

        let report = finalize_patrol_report(vec![n1, n2], 85, 2048);
        assert!(!report.all_online);
        assert!(report.error_alerts >= 2);
        assert!(report.warn_alerts >= 2);
        assert!(report.markdown.contains("MG08-Pool"));
        assert!(report.markdown.contains("飞牛 fnOS"));
    }
}
