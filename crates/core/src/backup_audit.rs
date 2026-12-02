use crate::patrol::format_bytes_human;
use crate::storage::BackupAuditPair;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedFileEntry {
    pub rel_path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupDiffItem {
    pub rel_path: String,
    pub kind: String, // "missing_on_backup" | "size_mismatch" | "extra_on_backup"
    pub is_dir: bool,
    pub zspace_size: Option<u64>,
    pub fnos_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPairAuditResult {
    pub pair_id: String,
    pub name: String,
    pub zspace_dir: String,
    pub fnos_dir: String,
    pub zspace_count: usize,
    pub fnos_count: usize,
    pub matched_count: usize,
    pub missing_count: usize,
    pub mismatch_count: usize,
    pub extra_count: usize,
    pub missing_bytes: u64,
    pub truncated: bool,
    pub error: Option<String>,
    pub diffs: Vec<BackupDiffItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupAuditReport {
    pub generated_at_utc: String,
    pub total_pairs: usize,
    pub total_missing: usize,
    pub total_mismatch: usize,
    pub total_extra: usize,
    pub total_missing_bytes: u64,
    pub pairs: Vec<BackupPairAuditResult>,
    pub markdown: String,
}

pub fn diff_scanned_trees(
    pair: &BackupAuditPair,
    zspace_entries: &[ScannedFileEntry],
    fnos_entries: &[ScannedFileEntry],
    truncated: bool,
    error: Option<String>,
) -> BackupPairAuditResult {
    let mut zs_map: BTreeMap<String, &ScannedFileEntry> = BTreeMap::new();
    for e in zspace_entries {
        zs_map.insert(e.rel_path.clone(), e);
    }
    let mut fn_map: BTreeMap<String, &ScannedFileEntry> = BTreeMap::new();
    for e in fnos_entries {
        fn_map.insert(e.rel_path.clone(), e);
    }

    let mut diffs = Vec::new();
    let mut matched_count = 0usize;
    let mut missing_count = 0usize;
    let mut mismatch_count = 0usize;
    let mut extra_count = 0usize;
    let mut missing_bytes = 0u64;

    for (rel, zs) in &zs_map {
        match fn_map.get(rel) {
            None => {
                missing_count += 1;
                if !zs.is_dir {
                    missing_bytes = missing_bytes.saturating_add(zs.size);
                }
                diffs.push(BackupDiffItem {
                    rel_path: rel.clone(),
                    kind: "missing_on_backup".into(),
                    is_dir: zs.is_dir,
                    zspace_size: if zs.is_dir { None } else { Some(zs.size) },
                    fnos_size: None,
                });
            }
            Some(fn_e) => {
                if zs.is_dir != fn_e.is_dir || (!zs.is_dir && zs.size != fn_e.size) {
                    mismatch_count += 1;
                    diffs.push(BackupDiffItem {
                        rel_path: rel.clone(),
                        kind: "size_mismatch".into(),
                        is_dir: zs.is_dir,
                        zspace_size: if zs.is_dir { None } else { Some(zs.size) },
                        fnos_size: if fn_e.is_dir { None } else { Some(fn_e.size) },
                    });
                } else {
                    matched_count += 1;
                }
            }
        }
    }

    for (rel, fn_e) in &fn_map {
        if !zs_map.contains_key(rel) {
            extra_count += 1;
            diffs.push(BackupDiffItem {
                rel_path: rel.clone(),
                kind: "extra_on_backup".into(),
                is_dir: fn_e.is_dir,
                zspace_size: None,
                fnos_size: if fn_e.is_dir { None } else { Some(fn_e.size) },
            });
        }
    }

    BackupPairAuditResult {
        pair_id: pair.id.clone(),
        name: pair.name.clone(),
        zspace_dir: pair.zspace_dir.clone(),
        fnos_dir: pair.fnos_dir.clone(),
        zspace_count: zs_map.len(),
        fnos_count: fn_map.len(),
        matched_count,
        missing_count,
        mismatch_count,
        extra_count,
        missing_bytes,
        truncated,
        error,
        diffs,
    }
}

pub fn finalize_backup_audit(pairs: Vec<BackupPairAuditResult>) -> BackupAuditReport {
    let generated_at_utc = Utc::now().to_rfc3339();
    let total_pairs = pairs.len();
    let total_missing = pairs.iter().map(|p| p.missing_count).sum();
    let total_mismatch = pairs.iter().map(|p| p.mismatch_count).sum();
    let total_extra = pairs.iter().map(|p| p.extra_count).sum();
    let total_missing_bytes = pairs.iter().map(|p| p.missing_bytes).sum();

    let mut md = String::new();
    let badge = if total_missing > 0 || total_mismatch > 0 {
        "⚠️ 存在未同步差异"
    } else if pairs.iter().any(|p| p.error.is_some()) {
        "🔴 部分目录扫描失败"
    } else {
        "🟢 副本一致"
    };
    md.push_str(&format!("# 双 NAS 备份审计报告（{badge}）\n\n"));
    md.push_str(&format!("- 审计时间（UTC）：`{generated_at_utc}`\n"));
    md.push_str(&format!(
        "- 汇总：共 `{total_pairs}` 组目录 · 缺失副本 `{total_missing}` 项（{}） · 大小不一致 `{total_mismatch}` 项 · 异地多余 `{total_extra}` 项\n\n",
        format_bytes_human(total_missing_bytes)
    ));

    md.push_str("| 备份组 | 极空间主目录 | 飞牛备份目录 | 一致 | 缺失 | 大小不符 | 异地多余 |\n");
    md.push_str("| :--- | :--- | :--- | ---: | ---: | ---: | ---: |\n");
    for p in &pairs {
        md.push_str(&format!(
            "| {} | `{}` | `{}` | {} | {} | {} | {} |\n",
            p.name,
            p.zspace_dir,
            p.fnos_dir,
            p.matched_count,
            p.missing_count,
            p.mismatch_count,
            p.extra_count
        ));
    }

    for p in &pairs {
        if let Some(err) = &p.error {
            md.push_str(&format!("\n### {}（扫描异常）\n- 错误：{err}\n", p.name));
            continue;
        }
        if !p.diffs.is_empty() {
            md.push_str(&format!("\n### {} 差异明细（前 30 项）\n", p.name));
            for d in p.diffs.iter().take(30) {
                let tag = match d.kind.as_str() {
                    "missing_on_backup" => "缺失副本",
                    "size_mismatch" => "大小不符",
                    _ => "异地多余",
                };
                md.push_str(&format!("- **[{tag}]** `{}`\n", d.rel_path));
            }
        }
    }

    BackupAuditReport {
        generated_at_utc,
        total_pairs,
        total_missing,
        total_mismatch,
        total_extra,
        total_missing_bytes,
        pairs,
        markdown: md,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_audit_detects_missing_mismatch_and_extra_entries() {
        let pair = BackupAuditPair {
            id: "p1".into(),
            name: "家庭照片".into(),
            zspace_dir: "/sata11/photos".into(),
            fnos_dir: "/vol1/backup/photos".into(),
            max_depth: 3,
        };
        let zs = vec![
            ScannedFileEntry {
                rel_path: "2026/a.jpg".into(),
                is_dir: false,
                size: 1024,
            },
            ScannedFileEntry {
                rel_path: "2026/b.jpg".into(),
                is_dir: false,
                size: 2048,
            },
            ScannedFileEntry {
                rel_path: "2026/only_zs.raw".into(),
                is_dir: false,
                size: 5000,
            },
        ];
        let fnos = vec![
            ScannedFileEntry {
                rel_path: "2026/a.jpg".into(),
                is_dir: false,
                size: 1024,
            },
            ScannedFileEntry {
                rel_path: "2026/b.jpg".into(),
                is_dir: false,
                size: 1900,
            },
            ScannedFileEntry {
                rel_path: "2025/old.jpg".into(),
                is_dir: false,
                size: 800,
            },
        ];

        let res = diff_scanned_trees(&pair, &zs, &fnos, false, None);
        assert_eq!(res.matched_count, 1);
        assert_eq!(res.missing_count, 1);
        assert_eq!(res.mismatch_count, 1);
        assert_eq!(res.extra_count, 1);
        assert_eq!(res.missing_bytes, 5000);

        let report = finalize_backup_audit(vec![res]);
        assert_eq!(report.total_missing, 1);
        assert_eq!(report.total_mismatch, 1);
        assert_eq!(report.total_extra, 1);
        assert!(report.markdown.contains("家庭照片"));
        assert!(report.markdown.contains("only_zs.raw"));
    }
}
