import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { resolve } from "node:path";
import { mkdtempSync, rmSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
export const fixture = (i) =>
  resolve(
    "fixtures",
    readdirSync("fixtures").find(
      (f) => f.endsWith(".xlsx") && parseInt(f) == i,
    ),
  );
export const sleep = (n) => new Promise((r) => setTimeout(r, n));
export async function start(port = 19382) {
  const exe = resolve(
    process.env.INVENTRA_TEST_EXE ||
      "target/debug/inventra" + (process.platform == "win32" ? ".exe" : ""),
  );
  const tmp = mkdtempSync(resolve(tmpdir(), "inv-"));
  const code = randomUUID(),
    addr = "127.0.0.1:" + port;
  const env = {
    ...process.env,
    INVENTRA_SETUP: code,
    INVENTRA_BIND: addr,
    DATABASE_URL: process.env.TEST_DATABASE_URL || "sqlite://test.db?mode=rwc",
  };
  let child;
  const base = "http://" + addr;
  async function boot() {
    child = spawn(exe, ["--server"], {
      cwd: tmp,
      env,
      windowsHide: true,
      stdio: ["ignore", "ignore", "inherit"],
    });
    for (let i = 0; i < 100; i++) {
      await sleep(100);
      if (child.exitCode != null)
        throw Error("server exited " + child.exitCode);
      if (
        await fetch(base + "/api/config")
          .then((r) => r.ok)
          .catch(() => false)
      )
        return;
    }
    child.kill();
    throw Error("Server startup timeout");
  }
  async function stop() {
    if (child.exitCode == null) {
      await new Promise((r) => {
        child.once("exit", r);
        child.kill();
      });
    }
  }
  async function close() {
    await stop();
    rmSync(tmp, { recursive: true, force: true, maxRetries: 3 });
  }
  await boot();
  return { base, code, close, stop, boot, tmp, exe };
}
