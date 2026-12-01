// Structural checks for the native UI parity plan (docs/superpowers/plans/2026-11-30-native-ui-parity.md).
// Usage: node tools/parity-check.mjs <check>   checks: foundation | palette | artifacts
import { readFileSync, existsSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const app = "crates/forger-app";
const fail = (msg) => { console.error(`FAIL: ${msg}`); process.exit(1); };
const read = (p) => readFileSync(p, "utf8");

function walk(dir) {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

const checks = {
  foundation() {
    for (const f of ["titlebar", "list", "island", "drawer", "settings", "statusbar", "caption", "test_support"]) {
      if (!existsSync(`${app}/src/ui/${f}.rs`)) fail(`missing ui/${f}.rs`);
    }
    for (const w of ["Regular", "Medium", "SemiBold"]) { // the prototype loads Inter 400/500/600 only
      const p = `${app}/assets/fonts/Inter-${w}.ttf`;
      if (!existsSync(p) || statSync(p).size < 10_000) fail(`missing or empty ${p}`);
    }
    if (!existsSync(`${app}/assets/fonts/OFL.txt`)) fail("missing Inter licence");
    if (!/pub themes:\s*Vec<String>/.test(read("crates/forger-core/src/model.rs"))) fail("Game::themes missing");
    const tokens = read(`${app}/src/ui/tokens.rs`);
    for (const name of ["enum Weight", "fn font(", "fn mono(", "fn ease_out(", "fn spring("]) {
      if (!tokens.includes(name)) fail(`tokens.rs lacks ${name}`);
    }
    const mod = read(`${app}/src/ui/mod.rs`);
    if (mod.split("\n").length > 250) fail(`ui/mod.rs still ${mod.split("\n").length} lines; components not split out`);
    console.log("PARITY-FOUNDATION-OK");
  },
  palette() {
    // Positive control: the checker must see the literals that tokens.rs legitimately holds.
    if (!/Color32::from_rgb/.test(read(`${app}/src/ui/tokens.rs`))) fail("control failed: no literals found in tokens.rs");
    const offenders = walk(`${app}/src/ui`)
      .filter((p) => p.endsWith(".rs") && !p.endsWith("tokens.rs"))
      .filter((p) => /Color32::from_(rgb|rgba_unmultiplied|rgba_premultiplied|gray)\(/.test(read(p)));
    if (offenders.length) fail(`colour literals outside tokens.rs: ${offenders.join(", ")}`);
    console.log("PARITY-PALETTE-OK");
  },
  artifacts() {
    const need = ["docs/native-ui/parity/compare.png", "docs/native-ui/results.md"];
    for (const p of need) if (!existsSync(p) || statSync(p).size === 0) fail(`missing ${p}`);
    for (const x of ["a", "b", "c", "d", "e"]) {
      const d = `docs/native-ui/parity/${x}`;
      if (!existsSync(d) || readdirSync(d).filter((n) => n.endsWith(".png")).length < 2) fail(`need light+dark screenshots in ${d}`);
    }
    const results = read("docs/native-ui/results.md");
    for (const k of ["exe", "startup", "idle CPU", "private"]) if (!results.toLowerCase().includes(k.toLowerCase())) fail(`results.md lacks ${k}`);
    console.log("PARITY-ARTIFACTS-OK");
  },
};

const which = process.argv[2];
if (!checks[which]) fail(`unknown check '${which}'`);
checks[which]();
