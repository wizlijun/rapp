// Preloaded into Gemini CLI (node --require) when it runs on pipes: it takes them for a terminal of COLS x ROWS, so it
// draws its full-screen interface as it would in one. The sandbox this was recorded in has no pty devices.
const cols = Number(process.env.SHIM_COLS || 100);
const rows = Number(process.env.SHIM_ROWS || 32);
for (const s of [process.stdout, process.stderr]) {
  s.isTTY = true;
  s.columns = cols;
  s.rows = rows;
  s.getColorDepth = () => 24;
  s.hasColors = () => true;
  s.getWindowSize = () => [cols, rows];
}
process.stdin.isTTY = true;
process.stdin.isRaw = false;
process.stdin.setRawMode = function (on) { this.isRaw = !!on; return this; };
