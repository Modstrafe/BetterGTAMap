#!/usr/bin/env node
// Regenerates every PNG of the VodkaShop artwork from the SVG sources.
//
//   node mods/shop/art/export.mjs            export everything, then verify
//   node mods/shop/art/export.mjs --check    verify the existing PNGs only
//   node mods/shop/art/export.mjs --only=dealer,compact   these, no sheet
//   node mods/shop/art/export.mjs --no-sheet     skip contact-sheet.png
//   node mods/shop/art/export.mjs --tmp=DIR      where the scratch folder goes
//   node mods/shop/art/export.mjs --edge=PATH    msedge.exe (or EDGE_PATH)
//
// Needs Node (tested with 24) and Microsoft Edge, which Windows brings along.
// Nothing is installed and nothing is downloaded: headless Edge rasterises
// each SVG, and this file re-packs the result as a small PNG. Edge runs with a
// throw-away profile in a scratch folder that is removed afterwards.
//
//   icons/<name>.svg  ->  ../data/images/<name>.png   256 x 256, transparent
//   items/<name>.svg  ->  ../data/images/<name>.png   800 x 500, opaque
//   (all of them)     ->  contact-sheet.png           review sheet, not shipped

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ART = path.dirname(fileURLToPath(import.meta.url));
const OUT = path.resolve(ART, '..', 'data', 'images');
const SHEET = path.join(ART, 'contact-sheet.png');

const KINDS = [
  { dir: 'icons', width: 256, height: 256, alpha: true, maxBytes: 60 * 1024 },
  { dir: 'items', width: 800, height: 500, alpha: false, maxBytes: 250 * 1024 },
];

const ORDER = [
  'app-marketplace', 'dealer', 'estate', 'jeweller', 'shop-generic', 'shop-garage', 'clothes',
  'my-items', 'mod-status',
  'compact', 'sedan', 'sport', 'garage', 'apartment', 'watch',
  'placeholder-vehicle', 'placeholder-property', 'placeholder-item',
];

// ---------------------------------------------------------------- arguments

const args = process.argv.slice(2);
const flag = (name) => args.includes('--' + name);
const option = (name) => {
  const hit = args.find((a) => a.startsWith('--' + name + '='));
  return hit ? hit.slice(name.length + 3) : null;
};

// ---------------------------------------------------------------------- PNG

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

/** Decodes an 8-bit RGB or RGBA PNG to { width, height, rgba }. */
function decodePng(file) {
  const buf = fs.readFileSync(file);
  if (buf.length < 8 || !buf.subarray(0, 8).equals(PNG_SIGNATURE)) {
    throw new Error('not a PNG: ' + file);
  }
  let pos = 8;
  let width = 0;
  let height = 0;
  let colorType = -1;
  const idat = [];
  while (pos + 8 <= buf.length) {
    const length = buf.readUInt32BE(pos);
    const type = buf.toString('latin1', pos + 4, pos + 8);
    const data = buf.subarray(pos + 8, pos + 8 + length);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      colorType = data[9];
      if (data[8] !== 8 || (colorType !== 2 && colorType !== 6) || data[12] !== 0) {
        throw new Error('unsupported PNG layout in ' + file);
      }
    } else if (type === 'IDAT') {
      idat.push(data);
    } else if (type === 'IEND') {
      break;
    }
    pos += 12 + length;
  }
  const bpp = colorType === 6 ? 4 : 3;
  const stride = width * bpp;
  const raw = zlib.inflateSync(Buffer.concat(idat));
  if (raw.length !== (stride + 1) * height) throw new Error('damaged PNG: ' + file);
  const px = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const src = y * (stride + 1) + 1;
    const dst = y * stride;
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? px[dst + x - bpp] : 0;
      const b = y > 0 ? px[dst + x - stride] : 0;
      const c = x >= bpp && y > 0 ? px[dst + x - stride - bpp] : 0;
      let v = raw[src + x];
      if (filter === 1) v += a;
      else if (filter === 2) v += b;
      else if (filter === 3) v += (a + b) >> 1;
      else if (filter === 4) v += paeth(a, b, c);
      else if (filter !== 0) throw new Error('damaged PNG: ' + file);
      px[dst + x] = v & 255;
    }
  }
  if (bpp === 4) return { width, height, rgba: px };
  const rgba = Buffer.alloc(width * height * 4, 255);
  for (let i = 0, j = 0; i < px.length; i += 3, j += 4) {
    rgba[j] = px[i];
    rgba[j + 1] = px[i + 1];
    rgba[j + 2] = px[i + 2];
  }
  return { width, height, rgba };
}

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  return pb <= pc ? b : c;
}

// zlib.crc32 arrived in Node 22.2; older versions get the plain table method.
let crcTable = null;
function crc32(buf) {
  if (typeof zlib.crc32 === 'function') return zlib.crc32(buf) >>> 0;
  if (!crcTable) {
    crcTable = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      crcTable[n] = c >>> 0;
    }
  }
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i++) crc = crcTable[(crc ^ buf[i]) & 255] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(type, 4, 'latin1');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
  return Buffer.concat([head, data, crc]);
}

/** Encodes RGBA pixels as a PNG; without alpha the file is plain RGB. */
function encodePng({ width, height, rgba }, withAlpha) {
  const bpp = withAlpha ? 4 : 3;
  const stride = width * bpp;
  let px = rgba;
  if (!withAlpha) {
    px = Buffer.alloc(stride * height);
    for (let i = 0, j = 0; j < px.length; i += 4, j += 3) {
      px[j] = rgba[i];
      px[j + 1] = rgba[i + 1];
      px[j + 2] = rgba[i + 2];
    }
  }
  const raw = Buffer.alloc((stride + 1) * height);
  const rows = [0, 1, 2, 3, 4].map(() => Buffer.alloc(stride));
  for (let y = 0; y < height; y++) {
    const at = y * stride;
    const cost = [0, 0, 0, 0, 0];
    for (let x = 0; x < stride; x++) {
      const v = px[at + x];
      const a = x >= bpp ? px[at + x - bpp] : 0;
      const b = y > 0 ? px[at + x - stride] : 0;
      const c = x >= bpp && y > 0 ? px[at + x - stride - bpp] : 0;
      const out = [v, v - a, v - b, v - ((a + b) >> 1), v - paeth(a, b, c)];
      for (let f = 0; f < 5; f++) {
        const byte = out[f] & 255;
        rows[f][x] = byte;
        cost[f] += byte < 128 ? byte : 256 - byte;
      }
    }
    let best = 0;
    for (let f = 1; f < 5; f++) if (cost[f] < cost[best]) best = f;
    raw[y * (stride + 1)] = best;
    rows[best].copy(raw, y * (stride + 1) + 1);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = withAlpha ? 6 : 2;
  return Buffer.concat([
    PNG_SIGNATURE,
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9, memLevel: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function crop(image, width, height) {
  if (image.width === width && image.height === height) return image;
  if (image.width < width || image.height < height) {
    throw new Error(`Edge returned ${image.width} x ${image.height}, wanted ${width} x ${height}`);
  }
  const rgba = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    image.rgba.copy(rgba, y * width * 4, y * image.width * 4, y * image.width * 4 + width * 4);
  }
  return { width, height, rgba };
}

const alphaAt = (image, x, y) => image.rgba[(y * image.width + x) * 4 + 3];

function minAlpha(image) {
  let min = 255;
  for (let i = 3; i < image.rgba.length; i += 4) if (image.rgba[i] < min) min = image.rgba[i];
  return min;
}

// --------------------------------------------------------------------- Edge

function findEdge() {
  const asked = option('edge') || process.env.EDGE_PATH;
  const roots = [process.env['ProgramFiles(x86)'], process.env.ProgramFiles, process.env.LOCALAPPDATA];
  const guesses = roots
    .filter(Boolean)
    .map((root) => path.join(root, 'Microsoft', 'Edge', 'Application', 'msedge.exe'));
  for (const candidate of asked ? [asked] : guesses) {
    if (fs.existsSync(candidate)) return candidate;
  }
  throw new Error('msedge.exe not found; pass --edge=PATH or set EDGE_PATH');
}

/** Screenshots one HTML page with headless Edge; returns the decoded picture. */
function shoot(edge, scratch, html, width, height) {
  const page = path.join(scratch, 'page.html');
  const shot = path.join(scratch, 'shot.png');
  fs.writeFileSync(page, html, 'utf8');
  fs.rmSync(shot, { force: true });
  const run = spawnSync(
    edge,
    [
      '--headless',
      '--disable-gpu',
      '--hide-scrollbars',
      '--force-device-scale-factor=1',
      '--no-first-run',
      '--no-default-browser-check',
      '--disable-extensions',
      '--disable-sync',
      '--disable-background-networking',
      '--disable-component-update',
      '--user-data-dir=' + path.join(scratch, 'profile'),
      '--default-background-color=00000000',
      `--window-size=${width},${height}`,
      '--screenshot=' + shot,
      pathToFileURL(page).href,
    ],
    { encoding: 'utf8', timeout: 120000, windowsHide: true },
  );
  if (!fs.existsSync(shot)) {
    throw new Error('Edge wrote no screenshot.\n' + (run.stderr || run.error || ''));
  }
  return crop(decodePng(shot), width, height);
}

const PAGE_HEAD =
  '<!doctype html><html><head><meta charset="utf-8"><style>' +
  'html,body{margin:0;padding:0;background:transparent;overflow:hidden}' +
  'svg,img{display:block}';

function svgPage(svgFile, width, height) {
  let svg = fs.readFileSync(svgFile, 'utf8');
  if (svg.charCodeAt(0) === 0xfeff) svg = svg.slice(1);
  svg = svg.replace(/<\?xml[^>]*\?>/, '').replace(/<!DOCTYPE[^>]*>/i, '');
  return (
    PAGE_HEAD +
    `body>svg{width:${width}px;height:${height}px}` +
    '</style></head><body>' +
    svg +
    '</body></html>'
  );
}

// ------------------------------------------------------------ contact sheet

// Every icon at 64, 96 and 256 px on the phone's dark and light screen colours,
// then every item picture at 440 x 275. All boxes have fixed sizes, so the
// height of the page is known before Edge draws it.
function sheetPage(jobs) {
  const uri = (job) => 'data:image/png;base64,' + fs.readFileSync(job.out).toString('base64');
  const icons = jobs.filter((j) => j.kind.alpha);
  const items = jobs.filter((j) => !j.kind.alpha);
  const img = (job, w, h) => `<img src="${uri(job)}" width="${w}" height="${h}" alt="">`;
  const cell = (job, w, h) => `<div class="cell">${img(job, w, h)}<p>${job.name}.png</p></div>`;
  const band = (cls) =>
    `<div class="band ${cls}">` +
    `<div class="row">${icons.map((j) => img(j, 64, 64)).join('')}</div>` +
    `<div class="row">${icons.map((j) => img(j, 96, 96)).join('')}</div>` +
    `<div class="grid big">${icons.map((j) => cell(j, 256, 256)).join('')}</div></div>`;
  const gap = 20;
  const caption = 24;
  const width = gap + 5 * (256 + gap);
  const bigRows = Math.ceil(icons.length / 5);
  const bandHeight = gap + 64 + gap + 96 + gap + bigRows * (256 + caption + gap);
  const itemRows = Math.ceil(items.length / 3);
  const itemsHeight = gap + itemRows * (275 + caption + gap);
  const height = 2 * bandHeight + itemsHeight;
  const html =
    PAGE_HEAD +
    `body{width:${width}px;height:${height}px;background:#1A1D26;font:13px/${caption}px "Segoe UI",sans-serif}` +
    `.band{box-sizing:border-box;height:${bandHeight}px;padding:${gap}px ${gap}px 0}` +
    '.dark{background:#0F1117;color:#9299A8}.light{background:#F4F5F7;color:#6B7280}' +
    `.row{display:flex;gap:${gap}px;margin-bottom:${gap}px}` +
    `.grid{display:grid;gap:${gap}px}.big{grid-template-columns:repeat(5,256px)}` +
    `.items{box-sizing:border-box;height:${itemsHeight}px;padding:${gap}px ${gap}px 0;` +
    'grid-template-columns:repeat(3,440px);color:#9299A8}' +
    `.cell{overflow:hidden}.cell p{margin:0;height:${caption}px;text-align:center}` +
    '.items img{border-radius:12px}' +
    '</style></head><body>' +
    band('dark') +
    band('light') +
    `<div class="grid items">${items.map((j) => cell(j, 440, 275)).join('')}</div>` +
    '</body></html>';
  return { html, width, height };
}

// --------------------------------------------------------------------- main

function listJobs() {
  const jobs = [];
  const seen = new Map();
  for (const kind of KINDS) {
    const dir = path.join(ART, kind.dir);
    if (!fs.existsSync(dir)) continue;
    for (const file of fs.readdirSync(dir).sort()) {
      if (!file.toLowerCase().endsWith('.svg')) continue;
      const name = file.slice(0, -4);
      if (seen.has(name)) {
        throw new Error(`${kind.dir}/${file} and ${seen.get(name)}/${file} would both become ${name}.png`);
      }
      seen.set(name, kind.dir);
      jobs.push({ name, kind, src: path.join(dir, file), out: path.join(OUT, name + '.png') });
    }
  }
  // The stock pictures in a fixed order; anything a contributor adds follows.
  const rank = (job) => {
    const at = ORDER.indexOf(job.name);
    return at < 0 ? ORDER.length : at;
  };
  return jobs.sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind) || rank(a) - rank(b));
}

function verify(job) {
  const problems = [];
  if (!fs.existsSync(job.out)) return { line: `${job.name}.png  MISSING`, problems: ['missing'] };
  const image = decodePng(job.out);
  const bytes = fs.statSync(job.out).size;
  const { width, height, alpha, maxBytes } = job.kind;
  if (image.width !== width || image.height !== height) problems.push(`size is not ${width} x ${height}`);
  let detail;
  if (alpha) {
    const corner = alphaAt(image, 0, 0);
    const centre = alphaAt(image, image.width >> 1, image.height >> 1);
    if (corner !== 0) problems.push('corner is not transparent');
    if (centre !== 255) problems.push('centre is not opaque');
    detail = `alpha corner ${corner}, centre ${centre}`;
  } else {
    const min = minAlpha(image);
    if (min !== 255) problems.push('not fully opaque');
    detail = `lowest alpha ${min}`;
  }
  if (bytes > maxBytes) problems.push(`larger than ${maxBytes >> 10} KB`);
  const line =
    `${(job.name + '.png').padEnd(26)} ${image.width} x ${image.height}  ` +
    `${String(bytes).padStart(7)} bytes  ${detail}` +
    (problems.length ? '  << ' + problems.join('; ') : '');
  return { line, problems };
}

function main() {
  let jobs = listJobs();
  const only = option('only');
  if (only) {
    const wanted = new Set(only.split(','));
    jobs = jobs.filter((j) => wanted.has(j.name));
  }
  if (!jobs.length) throw new Error('no SVG sources found under ' + ART);

  if (!flag('check')) {
    const edge = findEdge();
    const scratch = fs.mkdtempSync(path.join(option('tmp') || os.tmpdir(), 'vodkashop-art-'));
    try {
      fs.mkdirSync(OUT, { recursive: true });
      for (const job of jobs) {
        const { width, height, alpha } = job.kind;
        const image = shoot(edge, scratch, svgPage(job.src, width, height), width, height);
        if (!alpha && minAlpha(image) !== 255) {
          throw new Error(job.name + '.svg does not cover its whole canvas');
        }
        fs.writeFileSync(job.out, encodePng(image, alpha));
        console.log('exported ' + path.relative(ART, job.out));
      }
      if (!flag('no-sheet') && !only) {
        const sheet = sheetPage(jobs);
        fs.writeFileSync(SHEET, encodePng(shoot(edge, scratch, sheet.html, sheet.width, sheet.height), false));
        console.log('exported ' + path.relative(ART, SHEET));
      }
    } finally {
      // Only the folder this run created; Edge may still hold a file for a moment.
      try {
        fs.rmSync(scratch, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
      } catch {
        console.warn('could not remove ' + scratch);
      }
    }
  }

  let failed = 0;
  for (const job of jobs) {
    const result = verify(job);
    console.log(result.line);
    if (result.problems.length) failed++;
  }
  console.log(failed ? `${failed} of ${jobs.length} pictures need attention` : `all ${jobs.length} pictures pass`);
  process.exitCode = failed ? 1 : 0;
}

try {
  main();
} catch (error) {
  console.error('export failed: ' + error.message);
  process.exitCode = 1;
}
