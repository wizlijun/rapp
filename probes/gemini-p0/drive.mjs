// drive.mjs OUT STEPS.json -- CMD...: runs CMD on pipes (with tty-shim.cjs it takes them for a terminal), writes the
// keys of each step once the screen text matches its `wait` (a regex on everything written so far, escapes taken out,
// after `from`: the length when the step began), and keeps what CMD wrote: OUT.bin (the bytes) and OUT.reads (the byte
// count of each read), the format of rust/term/testdata/ps. Logs each step to stderr.
import { spawn } from 'node:child_process';
import fs from 'node:fs';

const out = process.argv[2];
const steps = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
const argv = process.argv.slice(process.argv.indexOf('--') + 1);
const child = spawn(argv[0], argv.slice(1), { stdio: ['pipe', 'pipe', 'pipe'] });
const bin = fs.openSync(out + '.bin', 'w');
const t0 = Date.now();
const reads = [];
let text = '';
let raw = '';
let mark = { text: 0, raw: 0 };
const plain = (b) => b.toString('utf8').replace(/\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, '').replace(/\x1b\[[0-9;?<>=]*[ -\/]*[@-~]/g, '').replace(/\x1b./g, '');
const times = [];
const onData = (b) => { fs.writeSync(bin, b); reads.push(b.length); times.push(Date.now() - t0); text += plain(b); raw += b.toString('utf8'); };
child.stdout.on('data', onData);
child.stderr.on('data', onData);
const say = (m) => process.stderr.write(((Date.now() - t0) / 1000).toFixed(1) + 's ' + m + '\n');
const keys = { Enter: '\r', Esc: '\x1b', Tab: '\t', Up: '\x1b[A', Down: '\x1b[B', Right: '\x1b[C', Left: '\x1b[D', 'C-c': '\x03', 'C-d': '\x04', 'S-Tab': '\x1b[Z' };
async function run() {
  for (const s of steps) {
    // `raw`: match the bytes as written (window titles included) instead of the text.
    const src = () => (s.raw ? raw : text);
    // Fresh: only what came after the last step wrote (a fast answer can come before this step starts).
    const from = s.fresh ? (s.raw ? mark.raw : mark.text) : 0;
    const re = s.wait ? new RegExp(s.wait) : null;
    const until = Date.now() + (s.timeout || 30) * 1000;
    while (re && !re.test(src().slice(from)) && Date.now() < until) await new Promise((r) => setTimeout(r, 100));
    if (re && !re.test(src().slice(from))) { say('TIMEOUT waiting for ' + s.wait); break; }
    say('seen ' + (s.wait || '-'));
    if (s.sleep) await new Promise((r) => setTimeout(r, s.sleep * 1000));
    mark = { text: text.length, raw: raw.length };
    for (const k of s.keys || []) {
      child.stdin.write(k in keys ? keys[k] : k);
      await new Promise((r) => setTimeout(r, 150));
    }
    if (s.text) { child.stdin.write(s.text); await new Promise((r) => setTimeout(r, 300)); child.stdin.write('\r'); }
    say('sent ' + JSON.stringify(s.keys || s.text || ''));
  }
  await new Promise((r) => setTimeout(r, 1500));
  child.kill('SIGTERM');
}
child.on('exit', (code) => {
  fs.closeSync(bin);
  fs.writeFileSync(out + '.reads', reads.join('\n') + '\n');
  fs.writeFileSync(out + '.txt', text);
  fs.writeFileSync(out + '.times', times.join('\n') + '\n');
  say('exit ' + code);
  process.exit(0);
});
run();
