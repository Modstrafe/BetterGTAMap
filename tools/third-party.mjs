// docs/third-party.json says what of others is used, under what licence, what it
// does here and what stands in the way. This writes docs/THIRD_PARTY.md from it,
// or checks that both say what is so.
//
//   node tools/third-party.mjs            write the page
//   node tools/third-party.mjs --check    fail when the page is old, a crate in
//                                         a Cargo.toml is not in the list, one in
//                                         the list is not used, or an open
//                                         requirement has no reason
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (p) => readFileSync(join(root, p), "utf8").replaceAll("\r\n", "\n");
const list = JSON.parse(read("docs/third-party.json"));
const registry = JSON.parse(read("docs/requirements.json")).requirements;
const wrong = [];

// Every field is there, and every word is one of those explained.
const fields = ["id", "kind", "group", "name", "origin", "license", "authorization", "redistribution", "supports", "compatibility", "have", "missing", "evidence", "state", "next"];
const ids = new Set(registry.map((r) => r.id));
for (const r of list.resources) {
  for (const f of fields) if (!r[f]) wrong.push(`${r.id}: "${f}" is empty`);
  if (!list.states[r.state]) wrong.push(`${r.id}: unknown state ${r.state}`);
  if (!list.authorizations[r.authorization]) wrong.push(`${r.id}: unknown authorization ${r.authorization}`);
  for (const q of r.requirements) if (!ids.has(q)) wrong.push(`${r.id}: there is no requirement ${q}`);
  // What may not be used, or of which nobody knows, is in no program.
  if (r.state === "in_product" && !["yes", "conditions"].includes(r.authorization)) wrong.push(`${r.id} is in the product without a permission`);
}

// Crates: those in the files are those in the list.
const named = new Map(list.resources.filter((r) => r.kind === "crate").flatMap((r) => r.name.split(", ").map((n) => [n, r])));
const used = new Set();
for (const file of ["editor/Cargo.toml", "editor/view3d/Cargo.toml"]) {
  let inside = false;
  for (const line of read(file).split("\n")) {
    if (line.startsWith("[")) inside = /^\[(target\..*\.)?dependencies\]/.test(line);
    const name = inside && /^([\w-]+)\s*=/.exec(line)?.[1];
    if (name && !line.includes("path =")) used.add(name);
  }
}
// These two come with eframe and have its licence.
["egui", "egui_glow"].forEach((n) => used.delete(n));
for (const n of used) if (!named.has(n)) wrong.push(`the crate ${n} is used and not in docs/third-party.json`);
for (const n of named.keys()) if (!used.has(n)) wrong.push(`the crate ${n} is in docs/third-party.json and not used`);

// Every requirement that is not done says why, and no other does.
const open = new Map(list.open.map((o) => [o.id, o]));
for (const r of registry) {
  const done = r.impl === "implemented";
  if (!done && !open.has(r.id)) wrong.push(`${r.id} is open and docs/third-party.json does not say why`);
  if (done && open.has(r.id)) wrong.push(`${r.id} is done and still listed as open`);
}
for (const o of list.open) {
  if (!ids.has(o.id)) wrong.push(`there is no requirement ${o.id}`);
  for (const c of o.classes) if (!list.classes[c]) wrong.push(`${o.id}: unknown class ${c}`);
}

const cell = (t) => String(t || "–").replaceAll("|", "\\|").replaceAll("\n", " ");
const says = { yes: "yes", conditions: "with conditions", unknown: "unknown", no: "**no**" };
const state = { in_product: "in the product", development: "development only", candidate: "candidate", not_used: "not used", paused: "paused" };
const link = (r) => (/^https:\S+$/.test(r.origin) ? `[${cell(r.name)}](${r.origin})` : cell(r.name));
const title = (id) => registry.find((r) => r.id === id)?.desc ?? "";
const page = `# What of others is used, and what stands in the way

<!-- Written by tools/third-party.mjs from docs/third-party.json: change that file. -->

Looked at on ${list.checked}. This page is about sources, tools and data of others. What the mod can do in the game is in [CAPABILITY_MATRIX.md](CAPABILITY_MATRIX.md); the crates with their exact versions and licence texts are in the \`THIRD-PARTY.txt\` of a release.

A licence of a tool says what may be done with the tool. It says nothing about the files one opens with it. A missing document is never taken for a permission, and never for a ban: then it says "unknown".

${[...new Set(list.resources.map((r) => r.group))]
  .map(
    (g) => `## ${g}

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
${list.resources
  .filter((r) => r.group === g)
  .map((r) => `| ${link(r)} | ${cell(r.license)} | ${says[r.authorization]} | ${cell(r.supports)} | ${cell(r.have)} | ${cell(r.missing)} | ${state[r.state]} |`)
  .join("\n")}

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
${list.resources
  .filter((r) => r.group === g)
  .map((r) => `| ${cell(r.name)} | ${cell(r.redistribution)} | ${cell(r.compatibility)} | ${cell(r.evidence)} | ${cell(r.blocker)} | ${cell(r.next)} | ${r.requirements.join(", ") || "–"} |`)
  .join("\n")}
`,
  )
  .join("\n")}
## Why the open requirements are open

${Object.entries(list.classes)
  .map(([k, v]) => `- **${k.replace("_", " ")}**: ${v}.`)
  .join("\n")}

| Requirement | | Kind | What it needs | What can be done without it |
|---|---|---|---|---|
${list.open.map((o) => `| ${o.id} | ${cell(title(o.id))} | ${o.classes.map((c) => c.replace("_", " ")).join(", ")} | ${cell(o.needs)} | ${cell(o.next)} |`).join("\n")}
`;

const path = "docs/THIRD_PARTY.md";
if (process.argv.includes("--check")) {
  let now = "";
  try {
    now = read(path);
  } catch {}
  if (now !== page) wrong.push(`${path} is old: run node tools/third-party.mjs`);
} else {
  writeFileSync(join(root, path), page);
  console.log(`${path}: ${list.resources.length} resources, ${list.open.length} open requirements`);
}
if (wrong.length) {
  console.error(wrong.join("\n"));
  process.exit(1);
}
