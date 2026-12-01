import assert from "node:assert/strict";
import test from "node:test";
import {
  cleanDockerLogs,
  matchComposeContainers,
  parseCompose,
  parseContainers,
} from "./docker.ts";

test("cleanDockerLogs strips Docker stream control headers and ANSI codes", () => {
  const raw =
    "\x01\x00\x00\x00\x00\x00\x00\x14\x1b[32mINFO\x1b[0m server started\r\n" +
    "\x02\x00\x00\x00\x00\x00\x00\x0dERR disk full\n" +
    "\x00\x00\n";
  const cleaned = cleanDockerLogs(raw);
  assert.equal(cleaned, "INFO server started\nERR disk full");
});

test("parseCompose extracts ZSpace camelCase projectName and filePath", () => {
  const res = parseCompose({
    data: [
      {
        projectName: "immich",
        status: "running(5)",
        filePath: "/sata11/docker/immich/docker-compose.yml",
      },
      {
        status: "running(1)",
        filePath: "/sata11/docker/qinglong/compose.yaml",
      },
    ],
  });
  assert.equal(res.length, 2);
  assert.equal(res[0].name, "immich");
  assert.equal(res[0].status, "running(5)");
  assert.equal(res[0].path, "/sata11/docker/immich/docker-compose.yml");
  assert.equal(res[1].name, "qinglong");
});

test("matchComposeContainers associates containers via compose labels, config path, or prefix", () => {
  const containers = parseContainers({
    data: [
      {
        Id: "aaa111",
        Names: ["/immich_server"],
        Image: "ghcr.io/immich-app/immich-server:release",
        State: "running",
        Status: "Up 2 days",
        Labels: {
          "com.docker.compose.project": "immich",
          "com.docker.compose.service": "immich-server",
          "com.docker.compose.project.config_files": "/sata11/docker/immich/docker-compose.yml",
        },
      },
      {
        Id: "bbb222",
        Names: ["/immich_postgres"],
        Image: "postgres:14",
        State: "exited",
        Status: "Exited (0)",
        Labels: {
          "com.docker.compose.project": "immich",
          "com.docker.compose.service": "database",
        },
      },
      {
        Id: "ccc333",
        Names: ["/qinglong-web"],
        Image: "whyour/qinglong:latest",
        State: "running",
        Status: "Up 5 hours",
      },
    ],
  });

  const projects = parseCompose({
    data: [
      { projectName: "immich", status: "running(1)", filePath: "/sata11/docker/immich/docker-compose.yml" },
      { projectName: "qinglong", status: "running(1)", filePath: "/sata11/docker/qinglong/compose.yaml" },
    ],
  });

  const immichContainers = matchComposeContainers(projects[0], containers);
  assert.equal(immichContainers.length, 2);
  assert.equal(immichContainers[0].name, "immich_server");
  assert.equal(immichContainers[0].composeService, "immich-server");
  assert.equal(immichContainers[1].name, "immich_postgres");

  const qlContainers = matchComposeContainers(projects[1], containers);
  assert.equal(qlContainers.length, 1);
  assert.equal(qlContainers[0].name, "qinglong-web");
});
