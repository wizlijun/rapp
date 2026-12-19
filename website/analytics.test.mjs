import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { plausibleTag, withPlausible } from './analytics.mjs';

const here = new URL('./', import.meta.url);

test('plausible: no domain, no tag; a domain gives the one deferred script', () => {
  for (const none of [undefined, null, '', '   ']) assert.equal(plausibleTag(none), '');
  assert.equal(plausibleTag(' RappHub.com '), '<script defer data-domain="rapphub.com" src="https://plausible.io/js/script.js"></script>');
  for (const bad of ['rapphub', 'rapphub.com"><script>', 'https://rapphub.com', 'a b.com']) assert.throws(() => plausibleTag(bad), /not a domain/);
});

test('plausible: the tag goes before </head>, and nothing changes without a domain', () => {
  const page = '<html><head><title>x</title></head><body></body></html>';
  assert.equal(withPlausible(page, ''), page);
  const on = withPlausible(page, 'rapphub.com');
  assert.match(on, /<script defer data-domain="rapphub.com" src="https:\/\/plausible.io\/js\/script.js"><\/script>\n<\/head>/);
});

test('plausible: the default build has none; PLAUSIBLE_DOMAIN turns it on', async () => {
  const build = domain => {
    const env = { ...process.env };
    delete env.PLAUSIBLE_DOMAIN;
    if (domain) env.PLAUSIBLE_DOMAIN = domain;
    execFileSync(process.execPath, ['build.mjs'], { cwd: here, env, stdio: 'pipe' });
    return readFile(new URL('./dist/index.html', here), 'utf8');
  };
  try {
    assert.doesNotMatch(await build(''), /plausible/i);
    const on = await build('rapphub.com');
    assert.match(on, /<script defer data-domain="rapphub.com" src="https:\/\/plausible.io\/js\/script.js"><\/script>/);
    assert.doesNotMatch(await readFile(new URL('./dist/privacy.html', here), 'utf8'), /plausible/i);
  } finally {
    await build('');
  }
});
