import { mkdir, rm, copyFile, readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { withPlausible } from './analytics.mjs';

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
];
// Comparison and question pages, English and Japanese (compare.test.mjs): plain HTML, no scripts of their own.
const pages = [
  'compare/claude-code-remote-control-vs-rapp.html',
  'guides/approve-agent-prompts-from-phone.html',
  'guides/coding-agents-on-several-computers.html',
  'ja/compare/claude-code-remote-control-vs-rapp.html',
  'ja/guides/approve-agent-prompts-from-phone.html',
  'ja/guides/coding-agents-on-several-computers.html',
];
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

// Emit Cloudflare Build Output Specification v1 so `npx cf deploy --prebuilt` deploys
// the Worker (worker.mjs) alongside static assets without requiring wrangler/workerd.
const workerModules = ['worker.mjs', 'activate-api.mjs', 'activate-crypto.mjs', 'resources.mjs', 'trial-api.mjs'];
const outputRoot = new URL('./.cloudflare/output/', import.meta.url);
const outputV1 = new URL('./v1/', outputRoot);
const defaultWorker = new URL('./workers/default/', outputV1);
const bundleDir = new URL('./bundle/', defaultWorker);
const assetsDir = new URL('./assets/', defaultWorker);
await rm(outputRoot, { recursive: true, force: true });
await mkdir(bundleDir, { recursive: true });
await mkdir(assetsDir, { recursive: true });
for (const file of files) {
  await mkdir(new URL('.', new URL(file, assetsDir)), { recursive: true });
  await copyFile(new URL(file, destination), new URL(file, assetsDir));
}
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
console.log(`Prepared ${files.length} public website files in website/dist/ and ${workerModules.length} Worker modules in website/.cloudflare/output/v1/`);
