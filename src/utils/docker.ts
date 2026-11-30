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
