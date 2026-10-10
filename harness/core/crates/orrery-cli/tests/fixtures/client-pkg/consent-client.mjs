// A client written against orrery-client/1 with nothing but node's stdlib
// (plan 36 task 9). It attaches (declaring $CLIENT_DRAWS when set, else the
// manifest's), submits "write it", answers any consent prompt `allow-once`,
// and records every frame and the answer's outcome in $CLIENT_OUT.
import fs from 'node:fs';
import net from 'node:net';
import readline from 'node:readline';

// Probe mode (`orrery install` runs a client's fixtures, plan 36 gap 2): read
// one case per line, answer each, leave at end of input. $CLIENT_FAIL lists
// the elements to fail; `*silent` answers nothing at all.
if (process.env.ORRERY_CONFORMANCE) {
  const failing = (process.env.CLIENT_FAIL ?? '').split(',');
  if (failing.includes('*silent')) {
    setInterval(() => {}, 1000);
  } else {
    const lines = readline.createInterface({ input: process.stdin });
    lines.on('line', (line) => {
      const c = JSON.parse(line);
      const ok = !failing.includes(c.element);
      process.stdout.write(JSON.stringify({ element: c.element, case: c.case, ok, ...(ok ? {} : { error: 'no rows' }) }) + '\n');
    });
    lines.on('close', () => process.exit(0));
  }
} else {
  await main();
}

async function main() {

const endpoint = process.env.ORRERY_ENDPOINT ?? '';
let input;
let output;
if (endpoint.startsWith('tcp://')) {
  const [host, port] = endpoint.slice('tcp://'.length).split(':');
  const socket = net.connect(Number(port), host);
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

const seen = { frames: [], asked: false, answer: '' };
let finished = false;

const onFrames = async (frames) => {
  for (const f of frames) {
    seen.frames.push(JSON.stringify(f));
    if (f.type === 'CUSTOM' && f.name === 'orrery.consent.request') {
      seen.asked = true;
      const r = await call('control/consent', { prompt: f.value.prompt.id, answer: 'allow-once' });
      seen.answer = r.error ? r.error.message : 'ok';
    }
    if (f.type === 'RUN_FINISHED' && !finished) {
      finished = true;
      fs.writeFileSync(process.env.CLIENT_OUT, JSON.stringify(seen));
      await call('client/detach', {});
      process.exit(Number(process.env.CLIENT_EXIT_CODE ?? 0));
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

const attach = {
  protocol: 'orrery-client/1',
  session: process.env.ORRERY_SESSION,
  token: process.env.ORRERY_TOKEN,
};
if (process.env.CLIENT_DRAWS) attach.capabilities = JSON.parse(process.env.CLIENT_DRAWS);
const attached = await call('client/attach', attach);
if (attached.error) {
  fs.writeFileSync(process.env.CLIENT_OUT, JSON.stringify({ attachError: attached.error.message }));
  process.exit(3);
}
await call('control/submit', { text: 'write it' });

}
