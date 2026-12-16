// The licences of the crates that are built into VodkaEdit.exe and
// MapMasterSetup.exe, as one text: what each crate says its licence is, and the
// licence files that come with it.
//
//   node tools/licences.mjs <target triple>      e.g. x86_64-pc-windows-gnu
//
// Used by tools/release.ps1. Reads what cargo already has on this computer.
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const target = process.argv[2];
if (!target) throw new Error("which target?");
const manifest = join(dirname(fileURLToPath(import.meta.url)), "..", "editor", "Cargo.toml");
const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", target, "--manifest-path", manifest], {
    maxBuffer: 1 << 28,
    encoding: "utf8",
  }),
);

// What is linked in: from the Studio along everything but build tools and tests.
// Crates that run in the compiler only (procedural macros) are not linked.
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const used = new Set();
const walk = (id) => {
  if (used.has(id)) return;
  used.add(id);
  for (const d of nodes.get(id).deps) {
    const linked = d.dep_kinds.some((k) => k.kind === null);
    const macro = packages.get(d.pkg).targets.some((t) => t.kind.includes("proc-macro"));
    if (linked && !macro) walk(d.pkg);
  }
};
walk(meta.packages.find((p) => p.name === "vodka-editor").id);

const isLicence = (name) => /^(licen[cs]e|copying|copyright|notice|unlicense|ofl|ufl)/i.test(name) || /^[\w-]+\.(txt)$/i.test(name) && /hack|emoji|ubuntu/i.test(name);
function licenceFiles(dir, depth = 0) {
  const out = [];
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.isFile() && isLicence(e.name) && !/\.(rs|html)$/i.test(e.name)) out.push(join(dir, e.name));
    else if (e.isDirectory() && depth < 1 && /^(licen[cs]es?|fonts)$/i.test(e.name)) out.push(...licenceFiles(join(dir, e.name), depth + 1));
  }
  return out.sort();
}

const crates = [...used].map((id) => packages.get(id)).filter((p) => p.source).sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1));
const texts = new Map();
const list = [];
for (const p of crates) {
  if (!p.license && !p.license_file) throw new Error(`${p.name} ${p.version} states no licence`);
  const dir = dirname(p.manifest_path);
  const files = licenceFiles(dir);
  if (p.license_file && !files.some((f) => relative(dir, f) === p.license_file)) files.push(join(dir, p.license_file));
  list.push(`${p.name} ${p.version}: ${p.license ?? "see its text"}${files.length ? "" : " (its package has no licence text)"}`);
  for (const f of files) {
    const text = readFileSync(f, "utf8").replace(/\r\n?/g, "\n").trim();
    const same = texts.get(text) ?? [];
    same.push(`${p.name} ${p.version} (${relative(dir, f).replaceAll("\\", "/")})`);
    texts.set(text, same);
  }
}

const line = "=".repeat(78);
process.stdout.write(
  [
    "Programs of others that are part of MapMaster",
    "",
    "VodkaEdit.exe and MapMasterSetup.exe are written in Rust and contain the Rust",
    "standard library (MIT OR Apache-2.0) and the packages below. Each of them",
    "belongs to its authors and comes under its own licence; the texts follow.",
    "VodkaShop.dll contains nothing but this project's own code and the compiler's",
    "runtime library.",
    "",
    ...list,
    "",
    ...[...texts].flatMap(([text, who]) => [line, ...who, line, "", text, ""]),
  ].join("\n"),
);
