export type Priority = "low" | "normal" | "high" | "urgent";
export type TaskStatus = "pending" | "completed" | "active" | "ended";
export type TaskView =
  | "inbox"
  | "today"
  | "upcoming"
  | "overdue"
  | "all"
  | "completed"
  | "repeating";
export type TaskSort = "date" | "priority" | "created";
export type MetaState = "ok" | "missing" | "recovered" | "conflict";

export interface DateTimePoint {
  date: string; // YYYY-MM-DD
  time?: string | null; // HH:MM
}

export interface Schedule {
  all_day: boolean;
  due?: DateTimePoint | null;
  timezone: string;
}

export type Reminder =
  | {
      type: "relative";
      id: string;
      offset_minutes?: number | null;
      offset_days?: number | null;
      day_time?: string | null;
    }
  | {
      type: "absolute";
      id: string;
      at: string;
    };

export type RepeatFreq = "daily" | "weekly" | "monthly" | "yearly";
export type RepeatEnd =
  | { type: "never" }
  | { type: "until"; until: string }
  | { type: "count"; count: number };

export interface LunarSpec {
  month: number;
  day: number;
  leap?: string;
}

export interface RepeatRule {
  freq: RepeatFreq;
  interval: number;
  calendar?: "gregorian" | "lunar";
  by_weekday?: string[] | null;
  by_set_pos?: number | null;
  by_month_day?: number[] | null;
  by_month?: number[] | null;
  lunar?: LunarSpec | null;
  day_filter?: string | null;
  on_invalid_date?: "clamp" | "skip";
  basis?: "schedule" | "completion";
  catch_up?: "latest" | "each";
  end: RepeatEnd;
  dtstart: string;
}

export interface OccurrenceHistoryEntry {
  key: string;
  status: "completed" | "skipped";
  at: string;
}

export interface SeriesState {
  cursor: string;
  overrides?: Record<string, { title?: string; schedule?: Schedule; priority?: Priority }>;
  history: OccurrenceHistoryEntry[];
  ended_at?: string | null;
}

export interface TaskAttachment {
  file_id: string;
  name: string;
  size?: number | null;
  resource_path?: string | null;
  safe_dir?: string | null;
  uploaded_at?: string | null;
}

export interface Task {
  id: number;
  title: string;
  description: string;
  rich_body_protected: boolean;
  status: TaskStatus;
  priority: Priority;
  list?: string | null;
  labels: string[];
  pinned: boolean;
  schedule: Schedule;
  reminders: Reminder[];
  repeat?: RepeatRule | null;
  series?: SeriesState | null;
  effective_current_key?: string | null;
  is_overdue?: boolean | null;
  attachments?: TaskAttachment[];
  completed_at?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
  source: string;
  meta_state: MetaState;
  rev: number;
  etag: string;
}

export interface OccurrenceView {
  key: string;
  state: "completed" | "skipped" | "missed" | "pending" | "future";
  schedule: Schedule;
  acted_at?: string | null;
  overridden?: boolean;
}

export interface CalendarTaskItem {
  task_id: number;
  title: string;
  date: string;
  time?: string | null;
  all_day: boolean;
  priority: Priority;
  list?: string | null;
  done: boolean;
  is_repeating: boolean;
  occurrence_key?: string | null;
}

export interface AuthStatus {
  logged_in: boolean;
  nas_id?: string | null;
  expires_at?: number | null;
  profile: string;
  mode?: string | null;
  host?: string | null;
}

export interface OAuthStartInfo {
  url: string;
  expires_in: number;
}

export type ConnectionMode = "auto" | "cloud" | "lan";
export type CredentialStorePolicy = "file" | "auto" | "keyring";
export type NasVendor = "zspace" | "fnos";
export type FnosScheme = "auto" | "http" | "https";

export interface FnosOAuthStart {
  authorization_url: string;
  authorization_pending: boolean;
  expires_in: number;
}

export interface FnosAuthStatus {
  logged_in: boolean;
  profile: string;
  host?: string | null;
  port: number;
  scheme: string;
  device_name?: string | null;
  trim_version?: string | null;
  error?: string | null;
}

export interface AppSettings {
  todo_category_name: string;
  todo_category_id?: number | null;
  timezone: string;
  default_all_day_reminder_time: string;
  upcoming_days: number;
  sync_interval_secs: number;
  show_overdue_in_today: boolean;
  close_to_tray: boolean;
  autostart: boolean;
  default_auto_remind: boolean;
  notification_sound: boolean;
  sticky_category_name: string;
  sticky_category_id?: number | null;
  nas_drop_dir?: string | null;
  bridge_nas_events: boolean;
  connection_mode: ConnectionMode;
  lan_host?: string | null;
  allow_insecure_http: boolean;
  cli_timeout_secs: number;
  global_shortcut?: string;
  credential_store?: CredentialStorePolicy;
  active_nas?: NasVendor;
  fnos_profile?: string;
  fnos_host?: string | null;
  fnos_port?: number;
  fnos_scheme?: FnosScheme;
  fnos_allow_insecure_http?: boolean;
  fnos_tls_insecure?: boolean;
  fnos_drop_dir?: string | null;
  zspace_read_only?: boolean;
  fnos_read_only?: boolean;
  patrol_enabled?: boolean;
  patrol_interval_hours?: number;
  patrol_storage_warn_pct?: number;
  patrol_min_free_gb?: number;
  backup_audit_pairs?: BackupAuditPair[];
  local_ai_endpoint?: string | null;
  local_ai_model?: string;
  local_ai_api_key?: string | null;
}

export interface AssetInventoryReport {
  generated_at_utc: string;
  zspace_containers: number;
  fnos_containers: number;
  zspace_composes: number;
  fnos_composes: number;
  backup_pairs: number;
  markdown: string;
}

export interface AiInboxSuggestion {
  original_name: string;
  suggested_name: string;
  suggested_dir: string;
  category: string;
  tags: string[];
  reason: string;
}

export interface AiInboxPlan {
  generated_at_utc: string;
  vendor: string;
  inbox_dir: string;
  source: "local_llm" | "local_rules" | string;
  model?: string | null;
  note?: string | null;
  suggestions: AiInboxSuggestion[];
  markdown: string;
}

export interface BackupAuditPair {
  id: string;
  name: string;
  zspace_dir: string;
  fnos_dir: string;
  max_depth: number;
}

export interface BackupDiffItem {
  rel_path: string;
  kind: "missing_on_backup" | "size_mismatch" | "extra_on_backup" | string;
  is_dir: boolean;
  zspace_size?: number | null;
  fnos_size?: number | null;
}

export interface BackupPairAuditResult {
  pair_id: string;
  name: string;
  zspace_dir: string;
  fnos_dir: string;
  zspace_count: number;
  fnos_count: number;
  matched_count: number;
  missing_count: number;
  mismatch_count: number;
  extra_count: number;
  missing_bytes: number;
  truncated: boolean;
  error?: string | null;
  diffs: BackupDiffItem[];
}

export interface BackupAuditReport {
  generated_at_utc: string;
  total_pairs: number;
  total_missing: number;
  total_mismatch: number;
  total_extra: number;
  total_missing_bytes: number;
  pairs: BackupPairAuditResult[];
  markdown: string;
}

export interface UnifiedSearchResult {
  zspace: Record<string, unknown> | null;
  zspace_error?: string | null;
  fnos: Record<string, unknown> | null;
  fnos_error?: string | null;
}

export interface MediaIssueItem {
  folder: string;
  video_count: number;
  sample_video: string;
  missing_nfo: boolean;
  missing_subtitle: boolean;
  missing_poster: boolean;
}

export interface MediaAuditReport {
  generated_at_utc: string;
  vendor: string;
  root_dir: string;
  scanned_files: number;
  video_folders: number;
  issue_folders: number;
  missing_nfo_count: number;
  missing_subtitle_count: number;
  missing_poster_count: number;
  truncated: boolean;
  items: MediaIssueItem[];
  markdown: string;
}

export interface DuplicateGroup {
  name: string;
  size_bytes: number;
  count: number;
  reclaimable_bytes: number;
  paths: string[];
}

export interface DuplicateScanReport {
  generated_at_utc: string;
  vendor: string;
  root_dir: string;
  min_size_mb: number;
  scanned_files: number;
  duplicate_groups: number;
  total_reclaimable_bytes: number;
  truncated: boolean;
  groups: DuplicateGroup[];
  markdown: string;
}

export interface AuditLogEntry {
  id: number;
  timestamp_utc: string;
  vendor: string;
  module: string;
  action: string;
  target: string;
  status: "ok" | "blocked" | "error" | string;
  duration_ms: number;
  error?: string | null;
}

export interface PatrolPoolSummary {
  name: string;
  total_bytes: number;
  used_bytes: number;
  free_bytes: number;
  used_pct: number;
  low_space: boolean;
}

export interface PatrolAlert {
  level: "error" | "warn" | "info" | string;
  category: string;
  message: string;
}

export interface PatrolNodeReport {
  vendor: string;
  label: string;
  configured: boolean;
  read_only: boolean;
  online: boolean;
  latency_ms: number;
  device_name: string;
  os_version: string;
  cpu_pct?: number | null;
  mem_pct?: number | null;
  max_disk_temp_c?: number | null;
  pools: PatrolPoolSummary[];
  disks_total: number;
  disks_unhealthy: number;
  containers_total: number;
  containers_running: number;
  containers_stopped: number;
  alerts: PatrolAlert[];
  error?: string | null;
}

export interface DualNasPatrolReport {
  generated_at_utc: string;
  storage_warn_pct: number;
  min_free_gb: number;
  all_online: boolean;
  total_alerts: number;
  error_alerts: number;
  warn_alerts: number;
  nodes: PatrolNodeReport[];
  markdown: string;
}

export interface NasDoctorReport {
  ok: boolean;
  configured_mode: string;
  configured_host?: string | null;
  effective_mode?: string | null;
  effective_host?: string | null;
  latency_ms: number;
  details: Record<string, unknown> | null;
  error?: string | null;
}

export interface UploadBatchProgress {
  batch_id: string;
  job_id: string;
  name: string;
  local_path: string;
  dest_dir: string;
  status: "uploading" | "done" | "error";
  error?: string | null;
  current: number;
  total: number;
}

export interface UploadBatchSummary {
  batch_id: string;
  total_files: number;
  succeeded: number;
  failed: number;
  created_dirs: number;
  skipped_count: number;
}

export interface NasEventNotice {
  id: string;
  title: string;
  body: string;
  level: string;
  time: string;
}

export interface SystemOverview {
  system: Record<string, unknown> | null;
  storage: Record<string, unknown> | null;
  disk: Record<string, unknown> | null;
  smart?: Record<string, unknown> | null;
  backup?: Record<string, unknown> | null;
  errors: string[];
}

export type StickyColor = "yellow" | "blue" | "green" | "pink" | "purple" | "white";

export interface StickyNote {
  id: number;
  title: string;
  content: string;
  color: StickyColor;
  pinned: boolean;
  floating: boolean;
  created_at?: string | null;
  updated_at?: string | null;
  rev: number;
  etag: string;
}

export interface CreateStickyInput {
  title?: string;
  content?: string;
  color?: StickyColor;
  pinned?: boolean;
  floating?: boolean;
}

export interface UpdateStickyInput {
  title?: string;
  content?: string;
  color?: StickyColor;
  pinned?: boolean;
  floating?: boolean;
}

export interface SyncSummary {
  total_notes: number;
  fetched_details: number;
  recovered_count: number;
  synced_at: string;
}

export interface NotificationRecord {
  id: number;
  job_key: string;
  task_id: number;
  occurrence_key: string;
  title: string;
  body: string;
  fired_at_utc: string;
  late: boolean;
  read: boolean;
}

export interface CreateTaskInput {
  title: string;
  description?: string;
  priority?: Priority;
  list?: string | null;
  labels?: string[];
  pinned?: boolean;
  schedule?: Schedule;
  reminders?: Reminder[];
  repeat?: RepeatRule | null;
}

export interface UpdateTaskInput {
  title?: string;
  description?: string;
  status?: TaskStatus;
  priority?: Priority;
  list?: string | null;
  labels?: string[];
  pinned?: boolean;
  schedule?: Schedule;
  reminders?: Reminder[];
  repeat?: RepeatRule | null;
  attachments?: TaskAttachment[];
  etag?: string;
  force?: boolean;
}
