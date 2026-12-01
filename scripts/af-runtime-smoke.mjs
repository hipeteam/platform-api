import { createHash, createHmac, randomBytes, randomUUID } from "node:crypto";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createServer as createHttpServer } from "node:http";
import { createServer as createTcpServer } from "node:net";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as delay } from "node:timers/promises";

const repoRoot = resolve(fileURLToPath(new URL("../", import.meta.url)));
const apiBinary = join(
  repoRoot,
  "target",
  "debug",
  process.platform === "win32" ? "platform-api.exe" : "platform-api",
);
const runtimeBinary = join(
  repoRoot,
  "target",
  "debug",
  process.platform === "win32" ? "af-runtime.exe" : "af-runtime",
);
const databaseName = "af_runtime_smoke";
const databaseUser = "af_smoke";
const expectedContent = "Approved by AgentFlow smoke test";
const outputName = "approval-smoke.txt";

function runCommand(executable, args, options = {}) {
  return new Promise((resolveCommand, rejectCommand) => {
    const child = spawn(executable, args, {
      cwd: options.cwd ?? repoRoot,
      env: options.env ?? process.env,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => {
      stdout = `${stdout}${chunk}`.slice(-65536);
    });
    child.stderr.on("data", (chunk) => {
      stderr = `${stderr}${chunk}`.slice(-65536);
    });
    child.once("error", rejectCommand);
    child.once("close", (code, signal) => {
      if (code === 0) {
        resolveCommand({ stdout, stderr });
      } else {
        rejectCommand(
          new Error(`${executable} exited with ${code ?? signal}: ${stderr.trim()}`),
        );
      }
    });
  });
}

function startProcess(executable, args, env, cwd = repoRoot) {
  const child = spawn(executable, args, {
    cwd,
    env,
    windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
  });
  child.outputTail = "";
  for (const stream of [child.stdout, child.stderr]) {
    stream.on("data", (chunk) => {
      child.outputTail = `${child.outputTail}${chunk}`.slice(-16384);
    });
  }
  return child;
}

async function stopProcess(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, "exit");
  child.kill();
  await Promise.race([exited, delay(5000)]);
  if (child.exitCode === null && child.signalCode === null) {
    const forcedExit = once(child, "exit");
    child.kill("SIGKILL");
    await Promise.race([forcedExit, delay(5000)]);
  }
}

function listen(server, host = "127.0.0.1") {
  return new Promise((resolveListen, rejectListen) => {
    server.once("error", rejectListen);
    server.listen(0, host, () => {
      server.removeListener("error", rejectListen);
      resolveListen(server.address().port);
    });
  });
}

async function freePort() {
  const server = createTcpServer();
  const port = await listen(server);
  await new Promise((resolveClose, rejectClose) => {
    server.close((error) => (error ? rejectClose(error) : resolveClose()));
  });
  return port;
}

function createMockLlm() {
  let requests = 0;
  const server = createHttpServer(async (request, response) => {
    for await (const _chunk of request) {
      // Drain the request body without retaining prompts or credentials.
    }
    if (request.method !== "POST" || request.url !== "/v1/chat/completions") {
      response.writeHead(404).end();
      return;
    }
    requests += 1;
    const toolCall = requests === 1;
    response.writeHead(200, { "content-type": "application/json" });
    response.end(
      JSON.stringify({
        id: `smoke-${requests}`,
        object: "chat.completion",
        choices: [
          {
            index: 0,
            message: toolCall
              ? {
                  role: "assistant",
                  content: null,
                  tool_calls: [
                    {
                      id: "smoke-fs-write",
                      type: "function",
                      function: {
                        name: "fs_write",
                        arguments: JSON.stringify({
                          path: outputName,
                          content: expectedContent,
                        }),
                      },
                    },
                  ],
                }
              : { role: "assistant", content: "Smoke write completed" },
            finish_reason: toolCall ? "tool_calls" : "stop",
          },
        ],
        usage: { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2 },
      }),
    );
  });
  return {
    server,
    getRequestCount: () => requests,
    resetRequestCount: () => {
      requests = 0;
    },
  };
}

function issueAdminToken(secret) {
  const now = Math.floor(Date.now() / 1000);
  const encode = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");
  const header = encode({ alg: "HS256", typ: "JWT" });
  const payload = encode({
    sub: randomUUID(),
    email: "af-runtime-smoke@local.invalid",
    name: "AgentFlow Smoke",
    roles: ["admin"],
    scopes: [],
    exp: now + 3600,
    iat: now,
    jti: randomUUID(),
  });
  const signature = createHmac("sha256", secret)
    .update(`${header}.${payload}`)
    .digest("base64url");
  return `${header}.${payload}.${signature}`;
}

async function apiRequest(baseUrl, token, method, pathname, body) {
  const response = await fetch(`${baseUrl}${pathname}`, {
    method,
    headers: {
      authorization: `Bearer ${token}`,
      ...(body === undefined ? {} : { "content-type": "application/json" }),
    },
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    signal: AbortSignal.timeout(5000),
  });
  if (!response.ok) {
    throw new Error(`${method} ${pathname} returned HTTP ${response.status}`);
  }
  if (response.status === 204) return null;
  return response.json();
}

async function waitFor(description, check, timeoutMs = 45000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const result = await check();
    if (result) return result;
    await delay(200);
  }
  throw new Error(`Timed out waiting for ${description}`);
}

async function waitForPostgres(containerName) {
  await waitFor("disposable PostgreSQL", async () => {
    try {
      await runCommand("docker", [
        "exec",
        containerName,
        "pg_isready",
        "-U",
        databaseUser,
        "-d",
        databaseName,
      ]);
      return true;
    } catch {
      return false;
    }
  }, 30000);
  const mappedPort = await runCommand("docker", [
    "port",
    containerName,
    "5432/tcp",
  ]);
  const port = Number(mappedPort.stdout.trim().split(":").at(-1));
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    throw new Error("Docker did not expose a valid local PostgreSQL port");
  }
  return port;
}

function safeTail(text, secrets) {
  let result = text.replace(/postgres(?:ql)?:\/\/[^\s"'<>]+/gi, "[database-url]");
  for (const secret of secrets) {
    if (secret) result = result.replaceAll(secret, "[redacted]");
  }
  return result.trim().split(/\r?\n/).slice(-8).join("\n");
}

async function smoke() {
  let temporaryDirectory;
  let containerName;
  let containerStarted = false;
  let apiProcess;
  let runtimeProcess;
  let mockServer;

  try {
    await runCommand("docker", ["version", "--format", "{{.Server.Version}}"]);
    await runCommand("cargo", ["build", "-p", "platform-api", "-p", "af-runtime"]);

    temporaryDirectory = await mkdtemp(join(tmpdir(), "af-runtime-smoke-"));
    const workspaceRoot = join(temporaryDirectory, "workspace");
    const credentialsPath = join(temporaryDirectory, "credentials.json");
    await mkdir(workspaceRoot, { recursive: true });

    containerName = `af-runtime-smoke-${randomUUID()}`;
    const databasePassword = randomBytes(24).toString("hex");
    await runCommand("docker", [
      "run",
      "--detach",
      "--rm",
      "--name",
      containerName,
      "--publish",
      "127.0.0.1::5432",
      "--env",
      `POSTGRES_USER=${databaseUser}`,
      "--env",
      `POSTGRES_PASSWORD=${databasePassword}`,
      "--env",
      `POSTGRES_DB=${databaseName}`,
      "postgres:16-alpine",
    ]);
    containerStarted = true;
    const databasePort = await waitForPostgres(containerName);

    const mock = createMockLlm();
    mockServer = mock.server;
    const mockPort = await listen(mockServer);
    const apiPort = await freePort();
    const apiUrl = `http://127.0.0.1:${apiPort}`;
    const jwtSecret = randomBytes(32).toString("hex");
    const ticketSecret = randomBytes(32).toString("hex");
    const gatewayKey = randomBytes(32).toString("hex");
    const databaseUrl = `postgresql://${databaseUser}:${databasePassword}@127.0.0.1:${databasePort}/${databaseName}`;
    const apiEnv = {
      ...process.env,
      DATABASE_URL: databaseUrl,
      PORT: String(apiPort),
      JWT_SECRET: jwtSecret,
      BONKIMALS_TICKET_SECRET: ticketSecret,
      ENVIRONMENT: "development",
      AI_HUB_INTERNAL_URL: `http://127.0.0.1:${mockPort}/v1`,
      AGENTFLOW_AI_HUB_KEY: gatewayKey,
      RUST_LOG: "error",
    };
    apiProcess = startProcess(apiBinary, [], apiEnv);
    const ready = await waitFor(
      "platform-api readiness",
      async () => {
        if (apiProcess.exitCode !== null) {
          throw new Error(
            `platform-api exited before readiness: ${safeTail(apiProcess.outputTail, [databaseUrl, jwtSecret, gatewayKey])}`,
          );
        }
        try {
          const response = await fetch(`${apiUrl}/api/ready`, {
            signal: AbortSignal.timeout(1500),
          });
          return response.ok;
        } catch {
          return false;
        }
      },
    );
    if (!ready) throw new Error("platform-api did not become ready");

    const adminToken = issueAdminToken(jwtSecret);
    const prefix = `af-smoke-${randomUUID()}`;
    const provider = await apiRequest(
      apiUrl,
      adminToken,
      "POST",
      "/api/admin/agentflow/providers",
      {
        name: prefix,
        type: "ai-hub",
        config_schema: { default_model: "af-runtime-smoke-model" },
        enabled: true,
      },
    );
    const agent = await apiRequest(
      apiUrl,
      adminToken,
      "POST",
      "/api/admin/agentflow/agents",
      {
        name: prefix,
        description: null,
        role: "assistant",
        engine: "llm",
        provider_id: provider.id,
        model: "af-runtime-smoke-model",
        system_instructions: null,
        capabilities: ["tools"],
        permissions: { tool_policy: { allowed_tools: ["fs_write"] } },
        workspace_permissions: {},
        timeout_seconds: 30,
        retry_policy: {},
        enabled: true,
      },
    );
    const workflow = await apiRequest(
      apiUrl,
      adminToken,
      "POST",
      "/api/admin/agentflow/workflows",
      {
        name: prefix,
        mode: "dag",
        definition: {
          steps: [
            {
              id: "approval-write",
              name: "Approval write",
              agent_id: agent.id,
              provider_id: provider.id,
              prompt_template: "Write the smoke test file.",
            },
          ],
        },
      },
    );

    const pairingToken = randomBytes(32).toString("hex");
    const runtimeResponse = await apiRequest(
      apiUrl,
      adminToken,
      "POST",
      "/api/admin/agentflow/runtimes",
      { name: prefix, status: "disconnected", pairing_token: pairingToken },
    );
    const runtime = runtimeResponse.runtime;
    await writeFile(
      credentialsPath,
      JSON.stringify({
        runtime_id: runtime.id,
        runtime_token_hash: createHash("sha256").update(pairingToken).digest("hex"),
        server_url: apiUrl,
      }),
      { mode: 0o600 },
    );

    runtimeProcess = startProcess(
      runtimeBinary,
      [
        "--server",
        apiUrl,
        "--root",
        workspaceRoot,
        "--credentials-path",
        credentialsPath,
        "--run",
      ],
      { ...process.env, RUST_LOG: "error" },
      temporaryDirectory,
    );
    await waitFor("runtime heartbeat", async () => {
      if (runtimeProcess.exitCode !== null) {
        throw new Error(
          `af-runtime exited: ${safeTail(runtimeProcess.outputTail, [pairingToken])}`,
        );
      }
      try {
        const status = await apiRequest(
          apiUrl,
          adminToken,
          "GET",
          `/api/admin/agentflow/runtimes/${runtime.id}`,
        );
        return status.status === "connected";
      } catch {
        return false;
      }
    });

    const outputPath = join(workspaceRoot, outputName);
    for (let runNumber = 1; runNumber <= 3; runNumber++) {
      console.log(`\n=== SMOKE RUN ${runNumber}/3 ===`);
      mock.resetRequestCount();
      await rm(outputPath, { force: true });

      const run = await apiRequest(
      apiUrl,
      adminToken,
      "POST",
      "/api/admin/agentflow/runs/start",
      {
        workflow_id: workflow.id,
        runtime_id: runtime.id,
        workspace_id: null,
        input_artifact_ref: null,
      },
      );
      const approvalsPath =
      `/api/admin/agentflow/approvals?run_id=${encodeURIComponent(run.id)}&pending_only=true`;
      const pendingApproval = await waitFor("pending tool approval", async () => {
        const approvals = await apiRequest(apiUrl, adminToken, "GET", approvalsPath);
        return approvals[0] ?? false;
      });

      try {
        await readFile(outputPath);
        throw new Error("fs_write created the file before approval");
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
      const commandsBeforeApproval = await apiRequest(
        apiUrl,
        adminToken,
        "GET",
        `/api/admin/agentflow/runtime-commands?runtime_id=${encodeURIComponent(runtime.id)}`,
      );
      if (
        commandsBeforeApproval.some((command) =>
          ["RUNNING", "PROCESSING", "PENDING"].includes(command.status.toUpperCase()),
        )
      ) {
        throw new Error(`Run ${runNumber}: runtime received a tool command before approval`);
      }

      await apiRequest(
        apiUrl,
        adminToken,
        "POST",
        `/api/admin/agentflow/approvals/${pendingApproval.id}/approve`,
        { resolution_note: "Approved by smoke test" },
      );

      const completedRun = await waitFor("successful AgentFlow run", async () => {
        const current = await apiRequest(
          apiUrl,
          adminToken,
          "GET",
          `/api/admin/agentflow/runs/${run.id}`,
        );
        const status = current.status.toLowerCase();
        if (status === "failed" || status === "cancelled") {
          throw new Error(`AgentFlow run ended with status ${current.status}`);
        }
        return status === "succeeded" ? current : false;
      });
      const contents = await readFile(outputPath, "utf8");
      if (contents !== expectedContent) {
        throw new Error(`Run ${runNumber}: runtime wrote unexpected file contents`);
      }

      const commands = await apiRequest(
        apiUrl,
        adminToken,
        "GET",
        `/api/admin/agentflow/runtime-commands?runtime_id=${encodeURIComponent(runtime.id)}`,
      );
      if (
        commands.some((command) =>
          ["RUNNING", "PROCESSING", "PENDING"].includes(command.status.toUpperCase()),
        )
      ) {
        throw new Error(`Run ${runNumber}: A runtime command remained running after completion`);
      }
      if (mock.getRequestCount() !== 2) {
        throw new Error(
          `Run ${runNumber}: mock LLM received ${mock.getRequestCount()} requests instead of 2`,
        );
      }
      if (completedRun.status.toLowerCase() !== "succeeded") {
        throw new Error(`Run ${runNumber}: AgentFlow run did not succeed`);
      }
    }
  } finally {
    await stopProcess(runtimeProcess);
    await stopProcess(apiProcess);
    if (mockServer?.listening) {
      mockServer.closeAllConnections();
      await new Promise((resolveClose) => mockServer.close(resolveClose));
    }
    if (containerStarted) {
      const exists = await runCommand("docker", ["inspect", containerName]).then(
        () => true,
        () => false,
      );
      if (exists) await runCommand("docker", ["rm", "--force", containerName]);
    }
    if (temporaryDirectory) {
      await rm(temporaryDirectory, { recursive: true, force: true });
    }
  }
}

smoke()
  .then(() => {
    console.log("SMOKE OK (3/3 runs passed)");
  })
  .catch((error) => {
    console.error(`SMOKE FAILED: ${error.message}`);
    process.exitCode = 1;
  });
