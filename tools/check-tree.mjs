// What must never get into this repository, looked for in every tracked file.
//
//   node tools/check-tree.mjs               the files git knows (and would take)
//   node tools/check-tree.mjs --self-test   whether each rule still finds what it is for
//
// 1. No code that copies the screen. A picture of a window is drawn by the window
//    itself (PrintWindow) or read from what the program drew. A copy of the screen
//    holds whatever the person at the computer has open (2026-12-16: it did once).
// 2. No pictures but those drawn for the mod: none of the game, none of a screen.
// 3. Nothing of the game, no reader of its archives, no keys or passwords.
// 4. No folders or addresses of the people who work on it.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const me = "tools/check-tree.mjs";
const code = /\.(c|cc|cpp|h|hpp|cs|rs|ps1|psm1|js|mjs|ts|py|cmd|bat)$/i;
const all = /./;

const rules = [
  {
    name: "copies the screen",
    files: code,
    // BitBlt is not needed for anything here, so it is not allowed for anything.
    find: /\b(CopyFromScreen|BitBlt|StretchBlt|CAPTUREBLT|GetWindowDC|GetDesktopWindow|IDXGIOutputDuplication|DuplicateOutput1?|GraphicsCaptureItem|GraphicsCaptureSession|ImageGrab|CreateDCW?\s*\(\s*L?"DISPLAY")\b|\b(screenshots|xcap|scrap|mss|pyautogui)::|SendKeys[^\n]*PRTSC|(keybd_event|SendInput)[^\n]*VK_SNAPSHOT/,
    samples: ["$g.CopyFromScreen(0, 0, 0, 0, $s)", "BitBlt(m, 0, 0, w, h, screen, 0, 0, SRCCOPY);", 'static extern bool BitBlt(IntPtr d);', "GetWindowDC(h)"],
    fine: ["PrintWindow(window, memory, 3)", "if (vk == VK_SNAPSHOT) return false;", "ctx.request_screenshot(move |img| {"],
  },
  {
    name: "a key, a token or a password",
    files: all,
    find: /\b(gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|sk-[A-Za-z0-9_-]{32,}|xox[abpr]-[A-Za-z0-9-]{20,})|-----BEGIN [A-Z ]*PRIVATE KEY-----/,
    samples: ["token = ghp_" + "a".repeat(36), "-----BEGIN RSA " + "PRIVATE KEY-----"],
    fine: ["a github token is asked for"],
  },
  {
    name: "somebody's e-mail address",
    files: all,
    find: /[A-Za-z0-9._%+-]+@(?!users\.noreply\.github\.com|example\.(com|org))[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.(com|org|net|sk|cz|eu|io|dev|edu|de|uk)\b/,
    samples: ["write to someone@" + "gmail.com"],
    fine: ["1+x@users.noreply.github.com", "name@example.com", "actions/checkout@v4"],
  },
  {
    name: "a folder of somebody's computer",
    files: all,
    // "me" is the made-up user of the tests and examples.
    find: /\b[A-Za-z]:(\\\\|\\|\/)Users(\\\\|\\|\/)(?!me\b|Public\b|<|%|\$)[A-Za-z0-9._-]+|\b[Dd]:(\\\\|\\|\/)vodka_gta\b/,
    skip: /^docs\/(PROGRESS\.md|kb\/)/, // what was done, where and when
    samples: ["C:\\Users\\Some" + "body\\x", '"D:\\\\vodka' + '_gta\\\\mods"'],
    fine: ["C:\\\\Users\\\\me\\\\AppData", "C:\\Users\\<you>"],
  },
];

const pictures = /\.(png|jpe?g|bmp|gif|webp|tiff?|dds|tga|ico|psd|exr|hdr|mp4|mkv|webm)$/i;
const ours = /^(mods\/shop\/art\/|mods\/shop\/data\/images\/)/;
const forbidden = /\.(rpf|pak|xvd|msixvc|dmp|sav|exe|dll|asi|pdb|i64|idb|pem|pfx|p12|key|ytd|ydr|ztd|zdr|mmscene|vmt|vmo|ttpf|zip|7z|rar)$|(^|\/)\.env|^editor\/gamefiles\/|^docs\/(research|img)\//i;

function look(file, text) {
  const out = [];
  if (pictures.test(file) && !ours.test(file)) out.push(`${file}: a picture outside the folders of the mod's own art`);
  if (forbidden.test(file)) out.push(`${file}: files of this kind stay out of the repository`);
  if (file === me || text === null) return out;
  const lines = text.split(/\r?\n/);
  for (const r of rules) {
    if (!r.files.test(file) || r.skip?.test(file)) continue;
    lines.forEach((l, n) => {
      if (r.find.test(l)) out.push(`${file}:${n + 1}: ${r.name}`); // not the line itself: it may be the secret
    });
  }
  return out;
}

if (process.argv.includes("--self-test")) {
  const wrong = [];
  for (const r of rules) {
    for (const s of r.samples) if (!r.find.test(s)) wrong.push(`"${r.name}" does not see: ${s}`);
    for (const s of r.fine) if (r.find.test(s)) wrong.push(`"${r.name}" is wrong about: ${s}`);
  }
  const files = { "docs/screen.png": 1, "mods/shop/data/images/a.png": 0, "a/levels.rpf": 1, "editor/gamefiles/src/x.rs": 1, "docs/EDITOR.md": 0, ".env": 1 };
  for (const [f, n] of Object.entries(files)) if (look(f, "").length !== n) wrong.push(`${f} is judged wrongly`);
  if (wrong.length) {
    console.error(wrong.join("\n"));
    process.exit(1);
  }
  console.log(`${rules.length + 2} rules find what they are for.`);
  process.exit(0);
}

const git = (...a) => execFileSync("git", ["-C", root, ...a], { encoding: "utf8", maxBuffer: 1 << 28 }).split("\0").filter(Boolean);
const files = git("ls-files", "-z", "--cached", "--others", "--exclude-standard");
const found = files.flatMap((f) => {
  let text = null;
  try {
    const bytes = readFileSync(join(root, f));
    if (!bytes.subarray(0, 8000).includes(0)) text = bytes.toString("utf8");
  } catch {
    return []; // deleted and not committed yet
  }
  return look(f, text);
});
if (found.length) {
  console.error(found.join("\n"));
  console.error(`\n${found.length} thing(s) that do not belong in this repository.`);
  process.exit(1);
}
console.log(`${files.length} files: no copy of the screen, no foreign picture, no secret, no private folder.`);
