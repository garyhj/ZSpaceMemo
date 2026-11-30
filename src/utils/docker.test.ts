import assert from "node:assert/strict";
import test from "node:test";
import { cleanDockerLogs } from "./docker.ts";

test("cleanDockerLogs strips Docker stream control headers and ANSI codes", () => {
  const raw =
    "\x01\x00\x00\x00\x00\x00\x00\x14\x1b[32mINFO\x1b[0m server started\r\n" +
    "\x02\x00\x00\x00\x00\x00\x00\x0dERR disk full\n" +
    "\x00\x00\n";
  const cleaned = cleanDockerLogs(raw);
  assert.equal(cleaned, "INFO server started\nERR disk full");
});
