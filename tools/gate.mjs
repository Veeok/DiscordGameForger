// Acceptance gate runner: `node tools/gate.mjs <gate>`; prints "GATE <gate> OK" only when it passes.
import { spawnSync } from "node:child_process";
import { readFileSync, statSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function run(cmd, args, env = {}) {
  const r = spawnSync(cmd, args, { cwd: root, encoding: "utf8", env: { ...process.env, ...env }, maxBuffer: 1 << 28 });
  const out = (r.stdout || "") + (r.stderr || "");
  if (r.status !== 0) {
    // Test results go to stdout and cargo's progress to stderr: show the end of
    // each, so a failing test's report is never cut off by the build log.
    process.stdout.write((r.stdout || "").slice(-12000));
    process.stdout.write((r.stderr || "").slice(-2000));
    fail(`${cmd} ${args.join(" ")} exited ${r.status}`);
  }
  return out;
}

function fail(msg) {
  console.log(`GATE FAILED: ${msg}`);
  process.exit(1);
}

function testTotals(out) {
  let passed = 0;
  for (const m of out.matchAll(/test result: (\w+)\. (\d+) passed; (\d+) failed/g)) {
    if (m[1] !== "ok" || m[3] !== "0") fail(`failing test result: ${m[0]}`);
    passed += Number(m[2]);
  }
  return passed;
}

const gates = {
  fmt() {
    run("cargo", ["fmt", "--all", "--check"]);
  },
  clippy() {
    run("cargo", ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"]);
  },
  test() {
    const passed = testTotals(run("cargo", ["test", "--workspace", "--locked"], { DGF_NO_CRASH_DIALOG: "1" }));
    if (passed < 60) fail(`only ${passed} tests passed (expected >= 60)`);
    return `passed=${passed}`;
  },
  "golden-full"() {
    // Local, git-ignored copy of the full catalog and its C# oracle output (see README).
    const base = join(root, "tests", "fixtures", "full");
    const env = {
      DGF_FULL_SNAPSHOT: process.env.DGF_FULL_SNAPSHOT || join(base, "detectable.json"),
      DGF_FULL_GOLDEN_DIR: process.env.DGF_FULL_GOLDEN_DIR || join(base, "golden"),
    };
    if (!existsSync(env.DGF_FULL_SNAPSHOT)) fail(`missing ${env.DGF_FULL_SNAPSHOT}`);
    const out = run("cargo", ["test", "-p", "forger-core", "--locked", "--test", "golden_catalog", "--test", "golden_paths", "--", "--ignored"], env);
    const passed = testTotals(out);
    if (passed < 2) fail(`only ${passed} full-dataset tests ran`);
    return `passed=${passed}`;
  },
  release() {
    run("cargo", ["build", "--release", "--locked", "-p", "forger-app"]);
    const exe = join(root, "target", "release", "DiscordGameForger.exe");
    const size = statSync(exe).size;
    if (size > 9 * 1024 * 1024) fail(`exe is ${size} bytes`);
    const text = readFileSync(exe).toString("latin1").toLowerCase();
    if (!text.includes("kernel32.dll")) fail("import scan control failed: kernel32.dll not found");
    if (text.includes("vcruntime140.dll")) fail("exe imports VCRUNTIME140.dll (static CRT missing)");
    if (!text.includes("forger-stub") && !text.includes("dgf_stub_window")) fail("embedded stub not found");
    return `size=${size}`;
  },
};

const name = process.argv[2];
if (!gates[name]) fail(`unknown gate '${name}'; known: ${Object.keys(gates).join(", ")}`);
const detail = gates[name]();
console.log(`GATE ${name} OK${detail ? " " + detail : ""}`);
