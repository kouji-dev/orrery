// A client written against orrery-client/1 with nothing but node's stdlib
// (plan 36 task 2). It attaches, submits a prompt, collects the reply, tries a
// method it may not hold, records what happened in $CLIENT_OUT, and leaves.
import fs from 'node:fs';
import net from 'node:net';

const endpoint = process.env.ORRERY_ENDPOINT ?? '';
let input;
let output;
if (endpoint.startsWith('pipe:')) {
  // A named pipe on Windows, a Unix socket's path elsewhere (decision 0066).
  const name = endpoint.slice('pipe:'.length);
  const socket = net.connect(process.platform === 'win32' ? `\\\\.\\pipe\\${name}` : name);
  input = socket;
  output = socket;
} else {
  input = process.stdin;
  output = process.stdout;
}

let nextId = 1;
const pending = new Map();
const send = (message) => {
  const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...message }));
  output.write(`Content-Length: ${body.length}\r\n\r\n`);
  output.write(body);
};
const call = (method, params) =>
  new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    send({ id, method, params });
  });

const seen = { text: '', seqs: [], refused: '', anims: [], endpoint: endpoint.split(':')[0], grants: [] };
let finished = false;

const onFrames = async (frames) => {
  for (const f of frames) {
    seen.seqs.push(f.metadata?.orrery?.seq);
    if (f.type === 'TEXT_MESSAGE_CONTENT') seen.text += f.delta;
    if (f.type === 'CUSTOM' && f.name === 'orrery.ui.anim') seen.anims.push(f.value.id);
    if (f.type === 'RUN_FINISHED' && !finished) {
      finished = true;
      const refusal = await call('control/consent', { prompt: 'p', answer: 'allow-once' });
      seen.refused = refusal.error ? refusal.error.message : 'ALLOWED';
      fs.writeFileSync(process.env.CLIENT_OUT, JSON.stringify(seen));
      await call('client/detach', {});
      process.exit(0);
    }
  }
};

const onMessage = (m) => {
  if (m.id !== undefined && m.method === undefined) {
    const resolve = pending.get(m.id);
    pending.delete(m.id);
    resolve?.(m);
  } else if (m.method === 'client/frames') {
    void onFrames(m.params.frames);
  }
};

let buf = Buffer.alloc(0);
input.on('data', (chunk) => {
  buf = Buffer.concat([buf, chunk]);
  for (;;) {
    const at = buf.indexOf('\r\n\r\n');
    if (at < 0) return;
    const length = Number(/Content-Length: (\d+)/i.exec(buf.subarray(0, at).toString())[1]);
    if (buf.length < at + 4 + length) return;
    const body = JSON.parse(buf.subarray(at + 4, at + 4 + length).toString());
    buf = buf.subarray(at + 4 + length);
    onMessage(body);
  }
});

const attached = await call('client/attach', {
  protocol: 'orrery-client/1',
  session: process.env.ORRERY_SESSION,
  token: process.env.ORRERY_TOKEN,
});
if (attached.error) {
  fs.writeFileSync(process.env.CLIENT_OUT, JSON.stringify({ attachError: attached.error.message }));
  process.exit(3);
}
seen.grants = attached.result.grants;
await call('control/submit', { text: 'read it' });
