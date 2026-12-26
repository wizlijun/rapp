import { mkdir, rm, copyFile, readFile, writeFile, cp, access } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { withPlausible } from './analytics.mjs';
import { PAGES, withMeta, robotsTxt, sitemapXml, llmsTxt, llmsFullTxt, changelogHtml, latestReleases, asOfDate } from './seo.mjs';

const destination = new URL('./dist/', import.meta.url);
await rm(destination, { recursive: true, force: true });
await mkdir(destination, { recursive: true });
const files = [
  'index.html',
  'style.css',
  'app.js',
  'releases.mjs',
  'releases.json',
  'install-relay.sh',
  '_headers',
  'activate.html',
  'activate.js',
  'activate-copy.mjs',
  'privacy.html',
  'trial.js',
  'copy.mjs',
  'og.png',
];
// Comparison and question pages, English and Japanese (seo.mjs GUIDES; compare.test.mjs): plain HTML, no scripts of their own.
const pages = PAGES.filter(page => page.kind === 'article').map(page => page.file);
files.push('compare.css', ...pages);
for (const file of files) {
  await mkdir(new URL('.', new URL(file, destination)), { recursive: true });
  await copyFile(new URL(file, import.meta.url), new URL(file, destination));
}
const fingerprint = content => createHash('sha256').update(content).digest('hex').slice(0, 12);
const moduleVersion = fingerprint(await readFile(new URL('releases.mjs', destination)));
const appPath = new URL('app.js', destination);
const trialVersion = fingerprint(await readFile(new URL('trial.js', destination)));
const copyVersion = fingerprint(await readFile(new URL('copy.mjs', destination)));
const app = (await readFile(appPath, 'utf8'))
  .replace("'./releases.mjs'", `'./releases.mjs?v=${moduleVersion}'`)
  .replace("'./trial.js'", `'./trial.js?v=${trialVersion}'`)
  .replace("'./copy.mjs'", `'./copy.mjs?v=${copyVersion}'`);
await writeFile(appPath, app);
const cssVersion = fingerprint(await readFile(new URL('style.css', destination)));
const appVersion = fingerprint(app);
const indexPath = new URL('index.html', destination);
// Plausible only when PLAUSIBLE_DOMAIN is set (off by default; see analytics.mjs).
const plausibleDomain = process.env.PLAUSIBLE_DOMAIN ?? '';
const html = withPlausible((await readFile(indexPath, 'utf8'))
  .replace('href="./style.css"', `href="./style.css?v=${cssVersion}"`)
  .replace('src="./app.js"', `src="./app.js?v=${appVersion}"`), plausibleDomain);
await writeFile(indexPath, html);
const compareVersion = fingerprint(await readFile(new URL('compare.css', destination)));
for (const page of pages) {
  const pagePath = new URL(page, destination);
  await writeFile(pagePath, withPlausible((await readFile(pagePath, 'utf8'))
    .replace('href="/style.css"', `href="/style.css?v=${cssVersion}"`)
    .replace('href="/compare.css"', `href="/compare.css?v=${compareVersion}"`), plausibleDomain));
}
// The activation page's words (activate-copy.mjs) are imported by activate.js: stamp that import too.
const activateCopyVersion = fingerprint(await readFile(new URL('activate-copy.mjs', destination)));
const activatePath = new URL('activate.js', destination);
const activate = (await readFile(activatePath, 'utf8'))
  .replace("'./activate-copy.mjs'", `'./activate-copy.mjs?v=${activateCopyVersion}'`);
await writeFile(activatePath, activate);
const activateVersion = fingerprint(activate);
const pagePath = new URL('activate.html', destination);
const page = (await readFile(pagePath, 'utf8'))
  .replace('href="./style.css"', `href="./style.css?v=${cssVersion}"`)
  .replace('src="./activate.js"', `src="./activate.js?v=${activateVersion}"`);
await writeFile(pagePath, page);

// The changelog page: the last 20 releases in releases.json, styled like the question pages.
const releases = JSON.parse(await readFile(new URL('releases.json', destination), 'utf8'));
await writeFile(new URL('changelog.html', destination), withPlausible(changelogHtml(releases)
  .replace('href="/style.css"', `href="/style.css?v=${cssVersion}"`)
  .replace('href="/compare.css"', `href="/compare.css?v=${compareVersion}"`), plausibleDomain));

// For search engines and AI assistants (seo.mjs): Open Graph, Twitter and JSON-LD on every public page, then
// robots.txt, sitemap.xml, llms.txt and llms-full.txt, all read from the built pages.
const version = latestReleases(releases, 1)[0]?.tag_name.slice(1);
const built = [];
for (const page of PAGES) {
  const path = new URL(page.file, destination);
  const html = withMeta(await readFile(path, 'utf8'), page, { version });
  await writeFile(path, html);
  built.push({ page, html });
}
// The update manifests (reliability step 1 §5.3): the release copies dist/latest.json to update/latest.json (Windows':
// update/windows/latest.json) before building. Passed through unchanged; not there, not served, and apps ask GitHub.
for (const manifest of ['update/latest.json', 'update/windows/latest.json']) {
  const source = new URL(manifest, import.meta.url);
  if (!(await access(source).then(() => true, () => false))) continue;
  await mkdir(new URL('.', new URL(manifest, destination)), { recursive: true });
  await copyFile(source, new URL(manifest, destination));
}
const lastmod = Object.fromEntries(built.map(({ page, html }) => [page.path, asOfDate(html)]).filter(([, date]) => date));
const newest = latestReleases(releases, 1)[0];
if (newest) lastmod['/changelog'] = newest.published_at.slice(0, 10);
const seoFiles = {
  'robots.txt': robotsTxt(),
  'sitemap.xml': sitemapXml(PAGES, lastmod),
  'llms.txt': llmsTxt(built),
  'llms-full.txt': llmsFullTxt(built),
};
for (const [name, text] of Object.entries(seoFiles)) await writeFile(new URL(name, destination), text);

// Emit Cloudflare Build Output Specification v1 so `npx cf deploy --prebuilt` deploys
// the Worker (worker.mjs) alongside static assets without requiring wrangler/workerd.
const workerModules = ['worker.mjs', 'activate-api.mjs', 'activate-crypto.mjs', 'resources.mjs', 'trial-api.mjs', 'push-api.mjs'];
const outputRoot = new URL('./.cloudflare/output/', import.meta.url);
const outputV1 = new URL('./v1/', outputRoot);
const defaultWorker = new URL('./workers/default/', outputV1);
const bundleDir = new URL('./bundle/', defaultWorker);
const assetsDir = new URL('./assets/', defaultWorker);
await rm(outputRoot, { recursive: true, force: true });
await mkdir(bundleDir, { recursive: true });
await mkdir(assetsDir, { recursive: true });
// Everything in dist/, including what was generated above.
await cp(destination, assetsDir, { recursive: true });
for (const mod of workerModules) {
  await copyFile(new URL(mod, import.meta.url), new URL(mod, bundleDir));
}
const rootConfig = {
  producer: { name: 'rapp-website-build', version: '1' },
  settings: { accountId: '9aec351745dbb8adf336b98a0f473761' },
  buildContext: { isPreview: false },
};
const workerConfig = {
  name: 'rapphub-site',
  compatibilityDate: '2026-11-14',
  workersDev: false,
  previewUrls: false,
  assets: {
    notFoundHandling: '404-page',
    runWorkerFirst: ['/api/*', '/dl/*', '/activate', '/activate/', '/activate.html'],
  },
  env: {
    ASSETS: { type: 'assets' },
    ACTIVATE_LIMIT: {
      type: 'rate-limit',
      namespace: '2026120301',
      simple: { limit: 10, period: 60 },
    },
    // The public relay trial list (trial-api.mjs): this Worker's own Durable Object.
    TRIAL_LOG: { type: 'durable-object', worker: 'rapphub-site', exportName: 'TrialLog' },
    // Who may read that list: set with `npx cf workers secrets update TRIAL_ADMIN_KEY`, never in code.
    TRIAL_ADMIN_KEY: { type: 'secret' },
    // The phone push gateway (push-api.mjs): set with `npx cf workers secrets update <NAME>`, never in
    // code. Without all four, /api/push/* answers 503 push_not_set_up.
    APNS_KEY_P8: { type: 'secret' },
    APNS_KEY_ID: { type: 'secret' },
    APNS_TEAM_ID: { type: 'secret' },
    PUSH_TICKET_SECRET: { type: 'secret' },
    // Sends per ticket (by its hash) and tickets per address; counts only, kept a minute.
    PUSH_LIMIT: {
      type: 'rate-limit',
      namespace: '2026122701',
      simple: { limit: 6, period: 60 },
    },
  },
  exports: {
    TrialLog: { type: 'durable-object', storage: 'sqlite' },
  },
  domains: ['rapphub.com', 'www.rapphub.com'],
  manifest: {
    type: 'complete',
    mainModule: 'worker.mjs',
    modules: Object.fromEntries(workerModules.map(mod => [mod, { type: 'esm' }])),
  },
};
await writeFile(new URL('config.json', outputV1), JSON.stringify(rootConfig, null, 2) + '\n');
await writeFile(new URL('worker.config.json', defaultWorker), JSON.stringify(workerConfig, null, 2) + '\n');
console.log(`Visit counting (Plausible): ${plausibleDomain.trim() ? 'on for ' + plausibleDomain.trim() : 'off'}`);
console.log(`Search and AI files: ${Object.keys(seoFiles).join(', ')}; ${PAGES.length} public pages (${(seoFiles['sitemap.xml'].match(/<loc>/g) || []).length} URLs with their ?lang= versions) in sitemap.xml, changelog with ${latestReleases(releases).length} releases`);
console.log(`Prepared the public website in website/dist/ and ${workerModules.length} Worker modules in website/.cloudflare/output/v1/`);
