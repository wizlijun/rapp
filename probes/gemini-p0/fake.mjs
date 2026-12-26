// fake.mjs PORT LOG: a stand-in for the Gemini API that Gemini CLI reaches through GOOGLE_GEMINI_BASE_URL (auth type
// "gateway"), so its real screens can be recorded without an account. It answers from what the last user message says:
//   CMD <command>    a run_shell_command call
//   WRITE <path>     a write_file call
//   ASK              an ask_user call with one single-choice question
//   SLOW             text that streams for about 6 seconds
//   FAIL             an HTTP 500
//   anything else    one line of text
// After a function's result it says "Done.". Every request is logged to LOG, one JSON line each (path and a summary).
import http from 'node:http';
import fs from 'node:fs';

const [port, logPath] = process.argv.slice(2);
const log = (o) => fs.appendFileSync(logPath, JSON.stringify({ at: Date.now() / 1000, ...o }) + '\n');
const usage = { promptTokenCount: 120, candidatesTokenCount: 7, totalTokenCount: 127 };

function lastUser(body) {
  const cs = (body.contents || []).filter((c) => c.role === 'user');
  const last = cs[cs.length - 1];
  return last ? last.parts || [] : [];
}

function reply(body) {
  const parts = lastUser(body);
  if (parts.some((p) => p.functionResponse)) return [{ text: 'Done.' }];
  const text = parts.map((p) => p.text || '').join('\n');
  // Only a line of its own: the CLI adds context (the date, the directory) to the first message.
  const line = text.split('\n').map((l) => l.trim()).filter((l) => /^(CMD|WRITE|ASK|SLOW|FAIL)\b/.test(l)).pop() || '';
  let m;
  if ((m = line.match(/^CMD (.+)$/))) return [{ functionCall: { name: 'run_shell_command', args: { command: m[1], description: 'probe command' } } }];
  if ((m = line.match(/^WRITE (.+)$/))) return [{ functionCall: { name: 'write_file', args: { file_path: m[1], content: 'hello from the probe\n' } } }];
  if (line === 'ASK')
    return [{ functionCall: { name: 'ask_user', args: { questions: [{ question: 'Which color do you want?', header: 'Color', type: 'choice', multiSelect: false,
      options: [{ label: 'Red', description: 'warm' }, { label: 'Blue', description: 'cool' }, { label: 'Green', description: 'calm' }] }] } } }];
  if (line === 'SLOW') return 'slow';
  if (line === 'FAIL') return 'fail';
  return [{ text: 'Noted. This is the probe model talking.' }];
}

const chunk = (parts, finish) => ({ candidates: [{ content: { role: 'model', parts }, index: 0, ...(finish ? { finishReason: 'STOP' } : {}) }], usageMetadata: usage, modelVersion: 'probe-1' });

http.createServer((req, res) => {
  let raw = '';
  req.on('data', (c) => (raw += c));
  req.on('end', async () => {
    let body = {};
    try { body = JSON.parse(raw || '{}'); } catch {}
    const url = req.url || '';
    const summary = lastUser(body).map((p) => (p.text ? 'text:' + p.text.slice(-80) : Object.keys(p)[0])).join(' | ');
    log({ method: req.method, url, summary, tools: (body.tools || []).length });
    if (url.includes(':countTokens')) return res.end(JSON.stringify({ totalTokens: 42 }));
    if (url.includes(':streamGenerateContent')) {
      const r = reply(body);
      if (r === 'fail') { res.writeHead(500, { 'content-type': 'application/json' }); return res.end(JSON.stringify({ error: { code: 500, message: 'probe failure', status: 'INTERNAL' } })); }
      res.writeHead(200, { 'content-type': 'text/event-stream' });
      const send = (o) => res.write('data: ' + JSON.stringify(o) + '\r\n\r\n');
      if (r === 'slow') {
        for (let i = 0; i < 12; i++) { send(chunk([{ text: 'Line ' + i + ' of a slow answer.\n' }], false)); await new Promise((d) => setTimeout(d, 500)); }
        send(chunk([{ text: 'The end.' }], true));
      } else send(chunk(r, true));
      return res.end();
    }
    if (url.includes(':generateContent')) {
      // Side calls (routing, checks): JSON when asked for JSON.
      const json = body.generationConfig && body.generationConfig.responseMimeType === 'application/json';
      return res.end(JSON.stringify(chunk([{ text: json ? '{"reasoning":"probe","next_speaker":"user","model_choice":"flash"}' : 'ok' }], true)));
    }
    if (url.includes('/models')) return res.end(JSON.stringify({ models: [{ name: 'models/probe-1', supportedGenerationMethods: ['generateContent'] }] }));
    res.writeHead(404); res.end('{}');
  });
}).listen(Number(port), '127.0.0.1', () => log({ up: port }));
