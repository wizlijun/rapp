import test from 'node:test';
import assert from 'node:assert/strict';
import { cp, mkdtemp, mkdir, readFile, rm, writeFile, access } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// The update manifests the site serves (reliability step 1 §5.3): the release copies dist/latest.json to
// update/latest.json (and Windows' to update/windows/latest.json) before building; the build passes them through
// unchanged. Without them nothing is served there, and apps ask GitHub instead.
const here = fileURLToPath(new URL('./', import.meta.url));

// Build in a copy of the site, so the other tests that build into ./dist cannot clear it under us.
async function build(manifests) {
  const dir = await mkdtemp(join(tmpdir(), 'rapp-update-'));
  await cp(here, dir, { recursive: true, filter: src => !/[\\/](dist|node_modules|\.cloudflare|\.wrangler|update)$/.test(src) });
  for (const [path, text] of Object.entries(manifests)) {
    await mkdir(join(dir, path, '..'), { recursive: true });
    await writeFile(join(dir, path), text);
  }
  execFileSync(process.execPath, ['build.mjs'], { cwd: dir, env: { ...process.env, PLAUSIBLE_DOMAIN: '' }, stdio: 'pipe' });
  return dir;
}
const exists = path => access(path).then(() => true, () => false);

test('update manifests in update/ are copied into dist and the Worker assets byte for byte', async () => {
  const mac = '{"version":"0.5.0","host":"重装巡检技能","assets":{}}\n';
  const win = '{"version":"0.5.0","assets":{"windows-x64":{}}}\n';
  const dir = await build({ 'update/latest.json': mac, 'update/windows/latest.json': win });
  try {
    assert.equal(await readFile(join(dir, 'dist/update/latest.json'), 'utf8'), mac);
    assert.equal(await readFile(join(dir, 'dist/update/windows/latest.json'), 'utf8'), win);
    const assets = join(dir, '.cloudflare/output/v1/workers/default/assets');
    assert.equal(await readFile(join(assets, 'update/latest.json'), 'utf8'), mac);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('without update/ the build still works and serves no manifest', async () => {
  const dir = await build({});
  try {
    assert.equal(await exists(join(dir, 'dist/index.html')), true);
    assert.equal(await exists(join(dir, 'dist/update')), false);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('only the macOS one, the Windows path stays empty', async () => {
  const dir = await build({ 'update/latest.json': '{}\n' });
  try {
    assert.equal(await exists(join(dir, 'dist/update/latest.json')), true);
    assert.equal(await exists(join(dir, 'dist/update/windows/latest.json')), false);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
