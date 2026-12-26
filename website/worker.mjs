// The site's Worker entry: /api/activate and the activation page's headers (activate-api.mjs),
// the public relay trial list under /api/trial (trial-api.mjs, with its TrialLog Durable Object),
// the phone push gateway under /api/push/ (push-api.mjs; stores and logs nothing),
// and the app's downloads under /dl/ (resources.mjs); everything else is served from the static assets.
import { connect } from 'cloudflare:sockets';
import { handle } from './activate-api.mjs';
import { handlePush, isPush } from './push-api.mjs';
import { handleResource, isResource } from './resources.mjs';
import { handleTrial, isTrial, TrialLog } from './trial-api.mjs';

export { TrialLog };

export default {
  fetch(request, env) {
    const { pathname } = new URL(request.url);
    if (isResource(pathname)) return handleResource(request);
    if (isTrial(pathname)) return handleTrial(request, env);
    if (isPush(pathname)) return handlePush(request, env);
    return handle(request, env, { connect });
  },
};
