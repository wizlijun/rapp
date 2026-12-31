// Guards the Windows PowerShell scripts against one trap (win-host-version, 0.15.304 Actions run 52878203543).
// `& prog.exe ... | Select-Object -First 1` stops prog.exe once the first line is in: PowerShell kills it, and
// $LASTEXITCODE then says how the kill went, not how the program ended. rapp-host.exe version --json writes two
// lines (the version, then the exit event), so the package self-check failed with "produced no output" although
// the same exe passed stage-windows.ps1, which reads all of the output. A script that checks $LASTEXITCODE must
// run the program to the end first. No PowerShell needed. Run: node --test scripts/windows-native-pipe.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('./', import.meta.url));

// A program started with `&` whose output is piped, on its way, into Select-Object -First.
const NATIVE_FIRST = /&\s*\S.*\|\s*(?:.*\|\s*)?Select-Object\s+-First\b/i;

/** Lines that pipe a program into Select-Object -First and read $LASTEXITCODE on that line or the next three. */
export function firstThenExitCode(text) {
  const lines = text.split(/\r?\n/);
  const found = [];
  lines.forEach((line, i) => {
    if (line.trimStart().startsWith('#') || !NATIVE_FIRST.test(line)) return;
    if (lines.slice(i, i + 4).some(l => l.includes('$LASTEXITCODE'))) found.push(i + 1);
  });
  return found;
}

test('the rule catches the 0.15.304 self-check lines and lets the fixed form through', () => {
  const bad = [
    "        $hostFirst = (& (Join-Path $unpackDir 'rapp-host.exe') version --json | Where-Object { \"$_\".Trim() -ne '' } | Select-Object -First 1)",
    "        if ($LASTEXITCODE -ne 0 -or -not $hostFirst) {",
  ].join('\n');
  assert.deepEqual(firstThenExitCode(bad), [1]);
  const good = [
    '    $out = @(& $exe @arguments)',
    '    $code = $LASTEXITCODE',
    "    $lines = @($out | ForEach-Object { \"$_\" } | Where-Object { $_.Trim() -ne '' })",
  ].join('\n');
  assert.deepEqual(firstThenExitCode(good), []);
  // Without an exit-code check the first line is all that is wanted (package-windows.ps1's flutter --version).
  assert.deepEqual(firstThenExitCode("$line1 = ((& $flutterCmd --version 2>$null | Select-Object -First 1) | Out-String).Trim()"), []);
});

test('no Windows script checks $LASTEXITCODE of a program it cut short with Select-Object -First', () => {
  const offenders = [];
  for (const name of readdirSync(here).filter(n => n.toLowerCase().endsWith('.ps1')).sort()) {
    for (const line of firstThenExitCode(readFileSync(join(here, name), 'utf8'))) offenders.push(`scripts/${name}:${line}`);
  }
  assert.deepEqual(offenders, []);
});
