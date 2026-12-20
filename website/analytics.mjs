// Visit counting for rapphub.com with Plausible (gtm/07): off unless the build is given PLAUSIBLE_DOMAIN.
// Turning it on also means changing privacy.html (drafts in sotvault gtm/04-落地页-预览.md) and an account the owner opens.

const DOMAIN = /^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$/;

/** The script tag for [domain], or '' when there is none. A malformed domain stops the build. */
export function plausibleTag(domain) {
  const d = String(domain ?? '').trim().toLowerCase();
  if (!d) return '';
  if (!DOMAIN.test(d) || d.length > 253) throw new Error(`PLAUSIBLE_DOMAIN is not a domain: ${JSON.stringify(domain)}`);
  return `<script defer data-domain="${d}" src="https://plausible.io/js/script.js"></script>`;
}

/** [html] with the tag put before </head>; unchanged when [domain] is empty. */
export function withPlausible(html, domain) {
  const tag = plausibleTag(domain);
  if (!tag) return html;
  if (!html.includes('</head>')) throw new Error('no </head> to put the Plausible tag before');
  return html.replace('</head>', () => `  ${tag}\n</head>`);
}
