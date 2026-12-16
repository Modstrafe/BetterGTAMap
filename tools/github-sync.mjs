#!/usr/bin/env node
// MapMaster GTA — GitHub contributor-infrastructure sync.
//
// Idempotently creates/updates: labels, milestones (M01..M12), and one issue per
// meaningful UNFINISHED requirement in docs/requirements.json. Writes
// docs/issue-map.json (requirement id -> issue number/url) for the README task
// table. Re-running is safe: labels use --force, milestones/issues are matched
// before creation (issues by a hidden `<!-- req:ID -->` marker).
//
// Requires: gh CLI authenticated with `repo` scope. Project boards (v2) need the
// `project` scope; if absent this script prints the exact command to run and
// continues. Never changes repo visibility or access.
//
//   node tools/github-sync.mjs            # create/update everything
//   node tools/github-sync.mjs --dry-run  # print actions, change nothing

import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const REPO = 'SamoM225/map_masterGTA';
const DRY = process.argv.includes('--dry-run');

function gh(args, { allowFail = false } = {}) {
  // In dry-run, run only clearly read-only calls; print (skip) any mutation.
  const s = args.join(' ');
  const mutates = /\b(create|edit|delete|close|reopen)\b/.test(s) || args.includes('-f') || args.includes('-X') || args.includes('--force');
  if (DRY && mutates) {
    console.log('  [dry-run] gh', s);
    return '';
  }
  try {
    return execFileSync('gh', args, { cwd: ROOT, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  } catch (e) {
    if (allowFail) return null;
    throw new Error(`gh ${args.join(' ')}\n${e.stderr || e.message}`);
  }
}

// ---- Labels -----------------------------------------------------------------
const LABELS = [
  ...['critical:b60205', 'high:d93f0b', 'medium:fbca04', 'low:0e8a16'].map(s => label('priority:' + s.split(':')[0], s.split(':')[1], 'Priority')),
  ...['available:0e8a16', 'in-progress:1d76db', 'blocked:b60205', 'review:5319e7', 'verification:5319e7', 'completed:0b7a4b'].map(s => label('status:' + s.split(':')[0], s.split(':')[1], 'Development status')),
  label('good first issue', '7057ff', 'Approachable for newcomers'),
  label('help wanted', '008672', 'Maintainer would welcome help'),
  label('contributor-ready', '0e8a16', 'Fully specified, ready to pick up'),
  label('documentation', '0075ca', 'Docs work'),
  label('testing', 'c5def5', 'Tests and fixtures'),
  label('research', 'd4c5f9', 'Reverse-engineering / investigation'),
  ...['beginner:c2e0c6', 'intermediate:bfd4f2', 'advanced:f9d0c4', 'expert:e99695'].map(s => label('difficulty:' + s.split(':')[0], s.split(':')[1], 'Difficulty')),
  ...['rust', 'cpp', 'renderer', 'world', 'geometry', 'textures', 'materials', 'inspector', 'doors', 'interiors', 'vehicles', 'photography', 'commerce', 'runtime', 'packages', 'compatibility', 'ui', 'ci', 'documentation'].map(a => label('area:' + a, 'ededed', 'Technical area')),
  ...['no-game-required:0e8a16', 'local-game-required:fbca04', 'gameplay-testing-required:d93f0b', 'headless-compatible:c5def5'].map(s => label('environment:' + s.split(':')[0], s.split(':')[1], 'Environment requirement')),
  ...['unit-tested', 'integration-tested', 'reader-verified', 'editor-verified', 'game-verified'].map(v => label('verification:' + v, 'bfdadc', 'Verification level')),
];
function label(name, color, description) { return { name, color, description }; }

function syncLabels() {
  console.log('Labels:');
  for (const l of LABELS) {
    gh(['label', 'create', l.name, '--repo', REPO, '--color', l.color, '--description', l.description, '--force']);
  }
  console.log(`  ${LABELS.length} labels ensured`);
}

// ---- Milestones -------------------------------------------------------------
const MILESTONES = [
  ['M01', 'Authentic asset rendering'],
  ['M02', 'Authentic world reconstruction'],
  ['M03', 'World inspection and hidden interior discovery'],
  ['M04', 'Functional doors and interior access'],
  ['M05', 'Interior construction and editing'],
  ['M06', 'Vehicle editor and customization'],
  ['M07', 'Photography studio'],
  ['M08', 'Native Real Estate integration'],
  ['M09', 'Native tuning marketplace'],
  ['M10', 'Runtime and package ecosystem'],
  ['M11', 'Multi-build compatibility'],
  ['M12', 'Portable installation and public-ready release'],
];

function syncMilestones() {
  console.log('Milestones:');
  const existing = JSON.parse(gh(['api', `repos/${REPO}/milestones?state=all&per_page=100`]) || '[]');
  const byTitle = new Map(existing.map(m => [m.title, m]));
  const map = new Map();
  for (const [code, name] of MILESTONES) {
    const title = `${code} — ${name}`;
    let m = byTitle.get(title);
    if (!m) {
      const out = gh(['api', `repos/${REPO}/milestones`, '-f', `title=${title}`, '-f', `description=${name}`], { allowFail: true });
      m = out ? JSON.parse(out) : { number: null };
    }
    map.set(code, m.number);
  }
  console.log(`  ${MILESTONES.length} milestones ensured`);
  return map;
}

// ---- Requirement -> issue ---------------------------------------------------
const MODULE_MILESTONE = {
  archive: 'M02', geometry: 'M01', texture: 'M01', material: 'M01', rendering: 'M01',
  world: 'M02', inspector: 'M03', doors: 'M04', interiors: 'M05', vehicles: 'M06',
  photography: 'M07', commerce: 'M09', runtime: 'M10', packages: 'M10',
  compatibility: 'M11', product: 'M12', infra: 'M12',
};
const ID_MILESTONE = { 'COMM-01': 'M08', 'WORLD-04': 'M02', 'INSP-02': 'M03', 'INSP-03': 'M03' };
const MODULE_AREA = {
  archive: ['area:world', 'area:rust'], geometry: ['area:geometry', 'area:rust'],
  texture: ['area:textures', 'area:rust'], material: ['area:materials', 'area:rust'],
  rendering: ['area:renderer', 'area:rust'], world: ['area:world', 'area:rust'],
  inspector: ['area:inspector', 'area:rust'], doors: ['area:doors'], interiors: ['area:interiors'],
  vehicles: ['area:vehicles'], photography: ['area:photography'], commerce: ['area:commerce'],
  runtime: ['area:runtime', 'area:cpp'], packages: ['area:packages', 'area:rust'],
  compatibility: ['area:compatibility'], product: ['area:ui'], infra: ['area:ci'],
};
// Which modules can be developed without local GTA VI (synthetic fixtures / tracked code).
const NO_GAME = new Set(['rendering', 'inspector', 'doors', 'interiors', 'vehicles', 'photography', 'commerce', 'packages', 'product', 'infra']);
const DIFFICULTY = {
  archive: 'expert', geometry: 'advanced', texture: 'advanced', material: 'advanced',
  rendering: 'advanced', world: 'expert', inspector: 'intermediate', doors: 'advanced',
  interiors: 'advanced', vehicles: 'intermediate', photography: 'intermediate',
  commerce: 'intermediate', runtime: 'advanced', packages: 'intermediate',
  compatibility: 'advanced', product: 'beginner', infra: 'intermediate',
};
const PRIORITY_LABEL = p => `priority:${p}`;

function issueBody(r, milestoneCode) {
  const difficulty = DIFFICULTY[r.module] || 'intermediate';
  const noGame = NO_GAME.has(r.module);
  const ev = (r.evidence || []).map(e => `- ${e}`).join('\n') || '- (none recorded)';
  const blk = (r.blockers || []).length ? r.blockers.map(b => `- ${b}`).join('\n') : '- none';
  return `<!-- req:${r.id} -->
**Requirement:** \`${r.id}\` · **Module:** ${r.module} · **Priority:** ${r.priority} · **Milestone:** ${milestoneCode}

### Objective
${r.desc}

### Current implementation state
- Implementation: \`${r.impl}\` · Verification: \`${r.verify}\`

### Technical context
${ev}

### Expected deliverables
- Implement/advance \`${r.id}\` to satisfy its description, with tests.
- Update \`R('${r.id}', …)\` in \`dashboard/generate.js\` and run \`node dashboard/generate.js\`.

### Dependencies / blockers
${blk}

### Acceptance criteria
- The requirement's objective is met and demonstrated with evidence at the required verification level.
- Automated tests cover the new behaviour and pass (\`cargo test\`).
- Registry/dashboard regenerated; no game assets, keys, or personal data added.

### Classification
- Difficulty: **${difficulty}**
- Required verification: **${verifyLevel(r)}**
- Local GTA VI required: **${noGame ? 'no — synthetic fixtures / tracked code' : 'yes — local archives'}**
- Gameplay testing required: **${r.module === 'commerce' || r.module === 'runtime' || r.module === 'doors' ? 'for final verification' : 'no'}**
- Can be completed with synthetic fixtures: **${noGame ? 'yes' : 'partly'}**

_Derived from docs/requirements.json. Do not close on code alone — close when the acceptance criteria are verified._`;
}
function verifyLevel(r) {
  if (['archive', 'geometry', 'texture', 'material', 'world'].includes(r.module)) return 'reader-verified';
  if (['rendering', 'inspector', 'interiors', 'vehicles', 'photography', 'product'].includes(r.module)) return 'editor-verified';
  if (['doors', 'commerce', 'runtime'].includes(r.module)) return 'game-verified';
  return 'unit-tested';
}
function issueLabels(r, milestoneCode) {
  const labels = [PRIORITY_LABEL(r.priority), ...(MODULE_AREA[r.module] || [])];
  labels.push(`difficulty:${DIFFICULTY[r.module] || 'intermediate'}`);
  labels.push(NO_GAME.has(r.module) ? 'environment:no-game-required' : 'environment:local-game-required');
  labels.push(`verification:${verifyLevel(r)}`);
  const blocked = (r.blockers || []).length > 0;
  labels.push(blocked ? 'status:blocked' : 'status:available');
  if (!blocked && NO_GAME.has(r.module)) labels.push('contributor-ready');
  if (DIFFICULTY[r.module] === 'beginner') labels.push('good first issue');
  if (['expert'].includes(DIFFICULTY[r.module])) labels.push('help wanted');
  return [...new Set(labels)];
}

function syncIssues(milestoneNums) {
  console.log('Issues:');
  const reqs = loadReqs().filter(r => ['not_implemented', 'not_started', 'partial'].includes(r.impl));
  const existing = JSON.parse(gh(['issue', 'list', '--repo', REPO, '--state', 'all', '--limit', '300', '--json', 'number,body,title,url,labels']) || '[]');
  const byReq = new Map();
  for (const is of existing) {
    const m = (is.body || '').match(/<!--\s*req:([A-Z0-9-]+)\s*-->/);
    if (m) byReq.set(m[1], is);
  }
  const map = {};
  let created = 0, updated = 0;
  for (const r of reqs) {
    const mcode = ID_MILESTONE[r.id] || MODULE_MILESTONE[r.module] || 'M12';
    const title = `[${r.id}] ${r.desc}`;
    const body = issueBody(r, mcode);
    const labels = issueLabels(r, mcode);
    let is = byReq.get(r.id);
    if (!is) {
      const args = ['issue', 'create', '--repo', REPO, '--title', title, '--body', body];
      for (const l of labels) args.push('--label', l);
      const mnum = milestoneNums.get(mcode);
      if (mnum) args.push('--milestone', mcode + ' — ' + MILESTONES.find(x => x[0] === mcode)[1]);
      const url = gh(args);
      created++;
      map[r.id] = { url, title };
    } else {
      // Keep labels/body in sync (title left as-is to preserve edits).
      const args = ['issue', 'edit', String(is.number), '--repo', REPO, '--body', body];
      for (const l of labels) args.push('--add-label', l);
      // What is said of the state changes: one that is blocked now is not available.
      for (const { name } of is.labels || []) {
        if ((name.startsWith('status:') || name === 'contributor-ready') && !labels.includes(name)) args.push('--remove-label', name);
      }
      gh(args, { allowFail: true });
      updated++;
      map[r.id] = { number: is.number, url: is.url, title: is.title };
    }
  }
  console.log(`  ${created} created, ${updated} updated (${reqs.length} unfinished requirements)`);
  if (!DRY) writeFileSync(join(ROOT, 'docs/issue-map.json'), JSON.stringify({ generated: new Date().toISOString().slice(0, 10), repo: REPO, issues: map }, null, 2) + '\n');
  return map;
}

function loadReqs() {
  const raw = JSON.parse(readFileSync(join(ROOT, 'docs/requirements.json'), 'utf8'));
  return raw.requirements || raw;
}

function checkProjectScope() {
  const out = gh(['auth', 'status'], { allowFail: true }) || '';
  if (!/\bproject\b/.test(out)) {
    console.log('\nGitHub Project board: NOT created — token lacks the `project` scope.');
    console.log('  To enable the Project board run (interactive, one time):');
    console.log('    gh auth refresh -s project,read:project');
    console.log('  then: node tools/github-sync.mjs --project');
  }
}

// ---- Project board (Projects v2) -------------------------------------------
const OWNER = 'SamoM225';
const PROJECT_TITLE = 'MapMaster GTA — Development';
function ghJson(args) {
  const out = gh([...args, '--format', 'json'], { allowFail: true });
  if (!out) return null;
  try { return JSON.parse(out); } catch { return null; }
}
function ensureField(projNum, name, dataType, options) {
  const read = () => (ghJson(['project', 'field-list', String(projNum), '--owner', OWNER]) || { fields: [] }).fields || [];
  let f = read().find(x => x.name === name);
  if (!f) {
    const args = ['project', 'field-create', String(projNum), '--owner', OWNER, '--name', name, '--data-type', dataType];
    if (dataType === 'SINGLE_SELECT') args.push('--single-select-options', options.join(','));
    gh(args, { allowFail: true });
    f = read().find(x => x.name === name);
  }
  return f;
}
function doProject() {
  console.log('Project board:');
  let list = ghJson(['project', 'list', '--owner', OWNER]) || { projects: [] };
  let proj = (list.projects || []).find(p => p.title === PROJECT_TITLE);
  if (!proj) {
    gh(['project', 'create', '--owner', OWNER, '--title', PROJECT_TITLE], { allowFail: true });
    list = ghJson(['project', 'list', '--owner', OWNER]) || { projects: [] };
    proj = (list.projects || []).find(p => p.title === PROJECT_TITLE);
  }
  if (!proj) { console.log('  could not create or find the project'); return; }
  const projNum = proj.number, projId = proj.id;
  console.log(`  ${proj.url || '#' + projNum}`);
  const allModules = [...new Set(loadReqs().map(r => r.module))];
  const fPriority = ensureField(projNum, 'Priority', 'SINGLE_SELECT', ['critical', 'high', 'medium', 'low']);
  const fDiff = ensureField(projNum, 'Difficulty', 'SINGLE_SELECT', ['beginner', 'intermediate', 'advanced', 'expert']);
  const fModule = ensureField(projNum, 'Module', 'SINGLE_SELECT', allModules);
  const fFlow = ensureField(projNum, 'Workflow', 'SINGLE_SELECT', ['Backlog', 'Ready', 'In Progress', 'Review', 'Verification', 'Done', 'Blocked']);
  const fReq = ensureField(projNum, 'Requirement', 'TEXT');
  const fMile = ensureField(projNum, 'Milestone', 'TEXT');
  const issues = JSON.parse(gh(['issue', 'list', '--repo', REPO, '--state', 'open', '--limit', '300', '--json', 'number,url,body']) || '[]');
  const have = new Set(((ghJson(['project', 'item-list', String(projNum), '--owner', OWNER, '--limit', '300']) || {}).items || []).map(it => it.content && it.content.number));
  let added = 0;
  for (const is of issues) { if (!have.has(is.number)) { gh(['project', 'item-add', String(projNum), '--owner', OWNER, '--url', is.url], { allowFail: true }); added++; } }
  const items = (ghJson(['project', 'item-list', String(projNum), '--owner', OWNER, '--limit', '300']) || {}).items || [];
  const closed = new Set(JSON.parse(gh(['issue', 'list', '--repo', REPO, '--state', 'closed', '--limit', '300', '--json', 'number']) || '[]').map(i => i.number));
  const reqOf = {};
  for (const is of issues) { const m = (is.body || '').match(/<!--\s*req:([A-Z0-9-]+)\s*-->/); if (m) reqOf[is.number] = m[1]; }
  const reqById = Object.fromEntries(loadReqs().map(r => [r.id, r]));
  const setSel = (itemId, field, optName) => {
    if (!field) return;
    const opt = (field.options || []).find(o => o.name === optName);
    if (opt) gh(['project', 'item-edit', '--id', itemId, '--project-id', projId, '--field-id', field.id, '--single-select-option-id', opt.id], { allowFail: true });
  };
  const setText = (itemId, field, text) => { if (field && text) gh(['project', 'item-edit', '--id', itemId, '--project-id', projId, '--field-id', field.id, '--text', String(text)], { allowFail: true }); };
  let set = 0;
  for (const it of items) {
    const num = it.content && it.content.number; if (!num) continue;
    if (closed.has(num)) { setSel(it.id, fFlow, 'Done'); continue; }
    const r = reqById[reqOf[num]];
    setText(it.id, fReq, reqOf[num] || '');
    if (r) {
      setSel(it.id, fPriority, r.priority);
      setSel(it.id, fDiff, DIFFICULTY[r.module] || 'intermediate');
      setSel(it.id, fModule, r.module);
      const blocked = (r.blockers || []).length > 0;
      setSel(it.id, fFlow, blocked ? 'Blocked' : (r.impl === 'partial' ? 'In Progress' : 'Ready'));
      setText(it.id, fMile, ID_MILESTONE[r.id] || MODULE_MILESTONE[r.module] || 'M12');
    } else {
      setSel(it.id, fFlow, 'Ready'); // e.g. the archetype-link research issue
    }
    set++;
  }
  console.log(`  ${items.length} items (${added} newly added), ${set} populated; fields: Priority, Difficulty, Module, Workflow, Requirement, Milestone`);
}

console.log(`github-sync -> ${REPO}${DRY ? ' (dry-run)' : ''}`);
if (process.argv.includes('--project')) {
  doProject();
} else {
  syncLabels();
  const ms = syncMilestones();
  syncIssues(ms);
  checkProjectScope();
}
console.log('done.');
