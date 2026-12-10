// A stand-in for the TrialLog Durable Object binding over node:sqlite, for tests and the local
// preview (dev-server.mjs). Not part of the deployed site.

import { DatabaseSync } from 'node:sqlite';
import { TrialLog } from './trial-api.mjs';

/** { binding, db }: binding has idFromName/get like env.TRIAL_LOG; one object for all names. */
export function fakeTrialLog(path = ':memory:') {
  const db = new DatabaseSync(path);
  const sql = {
    exec(query, ...args) {
      const st = db.prepare(query);
      const isRead = /^\s*select/i.test(query);
      const rows = isRead ? st.all(...args) : (st.run(...args), []);
      return { toArray: () => rows, one: () => { if (rows.length !== 1) throw new Error('not one row'); return rows[0]; } };
    },
  };
  const obj = new TrialLog({ storage: { sql } });
  const binding = { idFromName: name => name, get: () => ({ fetch: (url, init) => obj.fetch(new Request(url, init)) }) };
  return { binding, db };
}
