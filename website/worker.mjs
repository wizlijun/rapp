// The site's Worker entry: /api/activate and the activation page's headers; everything else is
// served from the static assets as before. See activate-api.mjs.
import { connect } from 'cloudflare:sockets';
import { handle } from './activate-api.mjs';

export default {
  fetch(request, env) {
    return handle(request, env, { connect });
  },
};
