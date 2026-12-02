use crate::backup_audit::ScannedFileEntry;
use crate::patrol::format_bytes_human;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaIssueItem {
    pub folder: String,
    pub video_count: usize,
    pub sample_video: String,
    pub missing_nfo: bool,
    pub missing_subtitle: bool,
    pub missing_poster: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAuditReport {
    pub generated_at_utc: String,
    pub vendor: String,
    pub root_dir: String,
    pub scanned_files: usize,
    pub video_folders: usize,
    pub issue_folders: usize,
    pub missing_nfo_count: usize,
    pub missing_subtitle_count: usize,
    pub missing_poster_count: usize,
    pub truncated: bool,
    pub items: Vec<MediaIssueItem>,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DuplicateGroup {
    pub name: String,
    pub size_bytes: u64,
    pub count: usize,
    pub reclaimable_bytes: u64,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateScanReport {
    pub generated_at_utc: String,
    pub vendor: String,
    pub root_dir: String,
    pub min_size_mb: u32,
    pub scanned_files: usize,
    pub duplicate_groups: usize,
    pub total_reclaimable_bytes: u64,
    pub truncated: bool,
    pub groups: Vec<DuplicateGroup>,
    pub markdown: String,
}

fn file_ext_lower(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((_, ext)) => ext.to_ascii_lowercase(),
        None => String::new(),
    }
}

fn is_video_file(name: &str) -> bool {
    matches!(
        file_ext_lower(name).as_str(),
        "mkv" | "mp4" | "avi" | "mov" | "m2ts" | "ts" | "iso" | "rmvb" | "wmv" | "flv" | "webm"
    )
}

fn is_subtitle_file(name: &str) -> bool {
    matches!(
        file_ext_lower(name).as_str(),
        "srt" | "ass" | "ssa" | "vtt" | "sub" | "sup" | "idx"
    )
}

fn is_poster_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let is_img = matches!(
        file_ext_lower(&lower).as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "tbn"
    );
    if !is_img {
        return false;
    }
    lower.starts_with("poster.")
        || lower.starts_with("folder.")
        || lower.starts_with("cover.")
        || lower.starts_with("fanart.")
        || lower.contains("-poster.")
        || lower.contains("-fanart.")
}

fn split_parent_and_name(rel_path: &str) -> (&str, &str) {
    match rel_path.rsplit_once('/') {
        Some((parent, name)) => (parent, name),
        None => (".", rel_path),
    }
}

pub fn analyze_media_library(
    vendor: &str,
    root_dir: &str,
    entries: &[ScannedFileEntry],
    truncated: bool,
) -> MediaAuditReport {
    #[derive(Default)]
    struct FolderAcc {
        video_count: usize,
        sample_video: String,
        has_nfo: bool,
        has_sub: bool,
        has_poster: bool,
    }

    let mut folders: BTreeMap<String, FolderAcc> = BTreeMap::new();
    let mut scanned_files = 0usize;

    for e in entries {
        if e.is_dir {
            continue;
        }
        scanned_files += 1;
        let (parent, name) = split_parent_and_name(&e.rel_path);
        let acc = folders.entry(parent.to_string()).or_default();
        if is_video_file(name) {
            acc.video_count += 1;
            if acc.sample_video.is_empty() {
                acc.sample_video = name.to_string();
            }
        } else if file_ext_lower(name) == "nfo" {
            acc.has_nfo = true;
        } else if is_subtitle_file(name) {
            acc.has_sub = true;
        } else if is_poster_file(name) {
            acc.has_poster = true;
        }
    }

    let mut video_folders = 0usize;
    let mut missing_nfo_count = 0usize;
    let mut missing_subtitle_count = 0usize;
    let mut missing_poster_count = 0usize;
    let mut items = Vec::new();

    for (folder, acc) in folders {
        if acc.video_count == 0 {
            continue;
        }
        video_folders += 1;
        let missing_nfo = !acc.has_nfo;
        let missing_subtitle = !acc.has_sub;
        let missing_poster = !acc.has_poster;
        if missing_nfo {
            missing_nfo_count += 1;
        }
        if missing_subtitle {
            missing_subtitle_count += 1;
        }
        if missing_poster {
            missing_poster_count += 1;
        }
        if missing_nfo || missing_subtitle || missing_poster {
            items.push(MediaIssueItem {
                folder,
                video_count: acc.video_count,
                sample_video: acc.sample_video,
                missing_nfo,
                missing_subtitle,
                missing_poster,
            });
        }
    }

    let generated_at_utc = Utc::now().to_rfc3339();
    let issue_folders = items.len();

    let mut md = String::new();
    md.push_str(&format!("# 影视库只读审计报告（{vendor}）\n\n"));
    md.push_str(&format!("- 目录：`{root_dir}`\n"));
    md.push_str(&format!("- 审计时间（UTC）：`{generated_at_utc}`\n"));
    md.push_str(&format!(
        "- 汇总：共 `{video_folders}` 个影片目录 · 存在缺项 `{issue_folders}` 个（缺 NFO `{missing_nfo_count}` / 缺字幕 `{missing_subtitle_count}` / 缺海报 `{missing_poster_count}`）\n\n"
    ));
    if !items.is_empty() {
        md.push_str("| 目录 | 影片数 | 缺失项 |\n");
        md.push_str("| :--- | ---: | :--- |\n");
        for it in items.iter().take(50) {
            let mut tags = Vec::new();
            if it.missing_nfo {
                tags.push("缺 NFO");
            }
            if it.missing_subtitle {
                tags.push("缺字幕");
            }
            if it.missing_poster {
                tags.push("缺海报");
            }
            md.push_str(&format!(
                "| `{}` | {} | {} |\n",
                it.folder,
                it.video_count,
                tags.join(" / ")
            ));
        }
    }

    MediaAuditReport {
        generated_at_utc,
        vendor: vendor.to_string(),
        root_dir: root_dir.to_string(),
        scanned_files,
        video_folders,
        issue_folders,
        missing_nfo_count,
        missing_subtitle_count,
        missing_poster_count,
        truncated,
        items,
        markdown: md,
    }
}

pub fn analyze_duplicates(
    vendor: &str,
    root_dir: &str,
    entries: &[ScannedFileEntry],
    min_size_mb: u32,
    truncated: bool,
) -> DuplicateScanReport {
    let min_bytes = (min_size_mb as u64) * 1024 * 1024;
    let mut buckets: BTreeMap<(String, u64), (String, Vec<String>)> = BTreeMap::new();
    let mut scanned_files = 0usize;

    for e in entries {
        if e.is_dir {
            continue;
        }
        scanned_files += 1;
        if e.size < min_bytes || e.size == 0 {
            continue;
        }
        let (_, name) = split_parent_and_name(&e.rel_path);
        let key = (name.to_ascii_lowercase(), e.size);
        let entry = buckets
            .entry(key)
            .or_insert_with(|| (name.to_string(), Vec::new()));
        entry.1.push(e.rel_path.clone());
    }

    let mut groups: Vec<DuplicateGroup> = buckets
        .into_iter()
        .filter_map(|((_, size_bytes), (name, mut paths))| {
            if paths.len() < 2 {
                return None;
            }
            paths.sort();
            let count = paths.len();
            let reclaimable_bytes = size_bytes.saturating_mul((count - 1) as u64);
            Some(DuplicateGroup {
                name,
                size_bytes,
                count,
                reclaimable_bytes,
                paths,
            })
        })
        .collect();

    groups.sort_by_key(|a| std::cmp::Reverse(a.reclaimable_bytes));

    let total_reclaimable_bytes: u64 = groups.iter().map(|g| g.reclaimable_bytes).sum();
    let duplicate_groups = groups.len();
    let generated_at_utc = Utc::now().to_rfc3339();

    let mut md = String::new();
    md.push_str(&format!("# 重复文件清理计划（只读扫描 · {vendor}）\n\n"));
    md.push_str(&format!(
        "- 扫描目录：`{root_dir}`（最小文件阈值 `{min_size_mb} MB`）\n"
    ));
    md.push_str(&format!("- 扫描时间（UTC）：`{generated_at_utc}`\n"));
    md.push_str(&format!(
        "- 汇总：共发现 `{duplicate_groups}` 组疑似重复文件，预计可释放 **{}**（请人工核对后再手动清理）\n\n",
        format_bytes_human(total_reclaimable_bytes)
    ));
    for g in groups.iter().take(40) {
        md.push_str(&format!(
            "### `{}`（单份 {} · {} 份 · 可释放 {}）\n",
            g.name,
            format_bytes_human(g.size_bytes),
            g.count,
            format_bytes_human(g.reclaimable_bytes)
        ));
        for p in &g.paths {
            md.push_str(&format!("- `{p}`\n"));
        }
        md.push('\n');
    }

    DuplicateScanReport {
        generated_at_utc,
        vendor: vendor.to_string(),
        root_dir: root_dir.to_string(),
        min_size_mb,
        scanned_files,
        duplicate_groups,
        total_reclaimable_bytes,
        truncated,
        groups,
        markdown: md,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_audit_detects_missing_nfo_subtitle_and_poster() {
        let entries = vec![
            ScannedFileEntry {
                rel_path: "Dune/Dune.2021.mkv".into(),
                is_dir: false,
                size: 10_000_000,
            },
            ScannedFileEntry {
                rel_path: "Dune/Dune.2021.nfo".into(),
                is_dir: false,
                size: 1200,
            },
            ScannedFileEntry {
                rel_path: "Dune/Dune.2021.zh.srt".into(),
                is_dir: false,
                size: 4000,
            },
            ScannedFileEntry {
                rel_path: "Dune/poster.jpg".into(),
                is_dir: false,
                size: 50_000,
            },
            ScannedFileEntry {
                rel_path: "Interstellar/Interstellar.mkv".into(),
                is_dir: false,
                size: 20_000_000,
            },
        ];

        let report = analyze_media_library("zspace", "/sata11/movies", &entries, false);
        assert_eq!(report.video_folders, 2);
        assert_eq!(report.issue_folders, 1);
        assert_eq!(report.items[0].folder, "Interstellar");
        assert!(report.items[0].missing_nfo);
        assert!(report.items[0].missing_subtitle);
        assert!(report.items[0].missing_poster);
    }

    #[test]
    fn duplicate_scan_groups_by_name_and_size_and_computes_reclaimable() {
        let mb = 1024u64 * 1024;
        let entries = vec![
            ScannedFileEntry {
                rel_path: "a/movie.mkv".into(),
                is_dir: false,
                size: 500 * mb,
            },
            ScannedFileEntry {
                rel_path: "b/Movie.mkv".into(),
                is_dir: false,
                size: 500 * mb,
            },
            ScannedFileEntry {
                rel_path: "c/tiny.txt".into(),
                is_dir: false,
                size: 1024,
            },
            ScannedFileEntry {
                rel_path: "d/tiny.txt".into(),
                is_dir: false,
                size: 1024,
            },
        ];

        let report = analyze_duplicates("zspace", "/sata11/downloads", &entries, 10, false);
        assert_eq!(report.duplicate_groups, 1);
        assert_eq!(report.total_reclaimable_bytes, 500 * mb);
        assert_eq!(report.groups[0].count, 2);
    }
}
