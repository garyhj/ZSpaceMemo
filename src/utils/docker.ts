/**
 * Sanitize raw Docker container logs by stripping 8-byte multiplexed stream header control bytes
 * and ANSI terminal escape sequences while preserving readable lines.
 */
// eslint-disable-next-line no-control-regex
const ANSI_CSI_RE = /\x1b\[[0-9;?]*[ -/]*[@-~]/g;
// eslint-disable-next-line no-control-regex
const LEADING_CTRL_RE = /^[\x00-\x08\x0b-\x1f]+/;
// eslint-disable-next-line no-control-regex
const INLINE_CTRL_RE = /[\x00-\x08\x0b-\x1f\x7f]/g;

export function cleanDockerLogs(raw: string): string {
  return raw
    .replace(/\r\n/g, "\n")
    .split("\n")
    .map((line) =>
      line
        .replace(ANSI_CSI_RE, "")
        .replace(LEADING_CTRL_RE, "")
        .replace(INLINE_CTRL_RE, "")
    )
    .filter((line) => line.length > 0)
    .join("\n");
}

export interface ContainerItem {
  id: string;
  name: string;
  image: string;
  state: string;
  statusText: string;
  running: boolean;
  cpu?: string;
  mem?: string;
  composeProject?: string;
  composeService?: string;
  composeConfigFiles?: string;
}

export interface ComposeItem {
  name: string;
  status: string;
  services: string;
  path: string;
  embeddedContainerIds: string[];
  embeddedContainerNames: string[];
}

function pickNonEmptyString(...candidates: unknown[]): string {
  for (const val of candidates) {
    if (typeof val === "string") {
      const trimmed = val.trim();
      if (trimmed) return trimmed;
    } else if (Array.isArray(val)) {
      const parts = val
        .map((item) => {
          if (typeof item === "string") return item.trim();
          if (item && typeof item === "object") {
            const o = item as Record<string, unknown>;
            return String(o.name ?? o.service ?? o.Service ?? "").trim();
          }
          return "";
        })
        .filter(Boolean);
      if (parts.length > 0) return parts.join(", ");
    } else if (typeof val === "number" && Number.isFinite(val)) {
      return String(val);
    }
  }
  return "";
}

function inferProjectNameFromPath(path: string): string {
  const clean = path.trim().replace(/\\/g, "/").replace(/\/+$/, "");
  if (!clean) return "";
  const segs = clean.split("/").filter(Boolean);
  if (segs.length === 0) return "";
  const last = segs[segs.length - 1];
  if (/\.(ya?ml)$/i.test(last) && segs.length >= 2) {
    return segs[segs.length - 2];
  }
  return last;
}

function normalizeDirPath(p: string): string {
  const clean = p.trim().replace(/\\/g, "/").replace(/\/+$/, "");
  if (!clean) return "";
  if (/\.(ya?ml)$/i.test(clean)) {
    const idx = clean.lastIndexOf("/");
    return idx > 0 ? clean.slice(0, idx) : clean;
  }
  return clean;
}

export function parseContainers(data: Record<string, unknown>): ContainerItem[] {
  const arr = (
    Array.isArray(data)
      ? data
      : data.list ?? data.containers ?? data.data ?? data.items
  ) as Record<string, unknown>[] | undefined;
  if (!Array.isArray(arr)) return [];
  return arr.map((r) => {
    const id = String(r.id ?? r.container_id ?? r.Id ?? "");
    const rawName = r.name ?? r.Names ?? r.container_name ?? id.slice(0, 12);
    const name = Array.isArray(rawName)
      ? String(rawName[0] ?? "").replace(/^\//, "")
      : String(rawName).replace(/^\//, "");
    const image = String(r.image ?? r.Image ?? "-");
    const state = String(r.state ?? r.State ?? r.status ?? "").toLowerCase();
    const statusText = String(r.status_text ?? r.Status ?? r.status ?? state);
    const running = state === "running" || statusText.toLowerCase().startsWith("up");

    const rawLabels = r.Labels ?? r.labels;
    const labels =
      rawLabels && typeof rawLabels === "object" && !Array.isArray(rawLabels)
        ? (rawLabels as Record<string, unknown>)
        : null;

    const composeProject =
      pickNonEmptyString(
        labels?.["com.docker.compose.project"],
        r.compose_project,
        r.composeProject,
        r.projectName,
        r.project_name,
        r.project
      ) || undefined;
    const composeService =
      pickNonEmptyString(
        labels?.["com.docker.compose.service"],
        r.compose_service,
        r.composeService,
        r.service
      ) || undefined;
    const composeConfigFiles =
      pickNonEmptyString(
        labels?.["com.docker.compose.project.config_files"],
        labels?.["com.docker.compose.project.working_dir"]
      ) || undefined;

    return {
      id,
      name,
      image,
      state,
      statusText,
      running,
      composeProject,
      composeService,
      composeConfigFiles,
    };
  });
}

export function parseCompose(data: Record<string, unknown>): ComposeItem[] {
  const arr = (
    Array.isArray(data)
      ? data
      : data.list ?? data.projects ?? data.stacks ?? data.compose ?? data.data ?? data.items
  ) as Record<string, unknown>[] | undefined;
  if (!Array.isArray(arr)) return [];

  return arr.map((r) => {
    const path = pickNonEmptyString(
      r.filePath,
      r.file_path,
      r.path,
      r.config_files,
      r.ConfigFiles,
      r.configPath,
      r.workDir,
      r.work_dir,
      r.dir
    );
    const name =
      pickNonEmptyString(
        r.projectName,
        r.project_name,
        r.name,
        r.Name,
        r.project,
        r.stackName,
        r.stack_name,
        r.title
      ) ||
      inferProjectNameFromPath(path) ||
      "未命名项目";
    const status = pickNonEmptyString(r.status, r.Status, r.state, r.State) || "未知";
    const services = pickNonEmptyString(
      r.services,
      r.Services,
      r.serviceNames,
      r.service_names,
      r.containerCount,
      r.container_count
    );

    const embeddedContainerIds: string[] = [];
    const embeddedContainerNames: string[] = [];
    const rawContainers = r.containers ?? r.Containers ?? r.containerList ?? r.container_list;
    if (Array.isArray(rawContainers)) {
      for (const item of rawContainers) {
        if (typeof item === "string" && item.trim()) {
          embeddedContainerNames.push(item.trim().replace(/^\//, ""));
        } else if (item && typeof item === "object") {
          const o = item as Record<string, unknown>;
          const cid = pickNonEmptyString(o.id, o.Id, o.container_id, o.containerId);
          const cname = pickNonEmptyString(o.name, o.Name, o.container_name, o.containerName).replace(
            /^\//,
            ""
          );
          if (cid) embeddedContainerIds.push(cid);
          if (cname) embeddedContainerNames.push(cname);
        }
      }
    }

    return {
      name,
      status,
      services,
      path,
      embeddedContainerIds,
      embeddedContainerNames,
    };
  });
}

export function matchComposeContainers(
  project: ComposeItem,
  containers: ContainerItem[]
): ContainerItem[] {
  const projKey = project.name.trim().toLowerCase();
  const projDir = normalizeDirPath(project.path).toLowerCase();
  const embeddedIds = project.embeddedContainerIds.map((id) => id.toLowerCase());
  const embeddedNames = new Set(project.embeddedContainerNames.map((n) => n.toLowerCase()));

  const matched = containers.filter((c) => {
    const cidLower = c.id.toLowerCase();
    const cnameLower = c.name.toLowerCase();

    if (
      embeddedIds.length > 0 &&
      embeddedIds.some((eid) => cidLower === eid || cidLower.startsWith(eid) || eid.startsWith(cidLower))
    ) {
      return true;
    }
    if (embeddedNames.has(cnameLower)) {
      return true;
    }
    if (c.composeProject && projKey && projKey !== "未命名项目") {
      if (c.composeProject.trim().toLowerCase() === projKey) return true;
    }
    if (projDir && c.composeConfigFiles) {
      const cfgParts = c.composeConfigFiles.split(",").map((part) => normalizeDirPath(part).toLowerCase());
      if (cfgParts.some((dir) => dir && dir === projDir)) {
        return true;
      }
    }
    if (!c.composeProject && projKey && projKey !== "未命名项目") {
      if (
        cnameLower === projKey ||
        cnameLower.startsWith(`${projKey}-`) ||
        cnameLower.startsWith(`${projKey}_`)
      ) {
        return true;
      }
    }
    return false;
  });

  return matched.sort((a, b) => {
    if (a.running !== b.running) return a.running ? -1 : 1;
    return (a.composeService ?? a.name).localeCompare(b.composeService ?? b.name);
  });
}
