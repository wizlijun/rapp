// The site's Worker entry: /api/activate and the activation page's headers (activate-api.mjs), and
// the app's downloads under /dl/ (resources.mjs); everything else is served from the static assets.
import { connect } from 'cloudflare:sockets';
import { handle } from './activate-api.mjs';
import { handleResource, isResource } from './resources.mjs';

export default {
  fetch(request, env) {
    if (isResource(new URL(request.url).pathname)) return handleResource(request);
    return handle(request, env, { connect });
  },
};
