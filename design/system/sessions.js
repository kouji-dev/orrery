/* Orrery · shared agent sessions — ONE source for the ADE and Orrery Cloud prototypes.
   Load after components.js:  <script src="system/sessions.js"></script>

   window.OrrSessions   the store: agents, transcripts, files, and the turn engine
     agents() · agent(id) · items(id) · state(id) · files(id) · diff(id, path)
     send(id, text) · stop(id) · answer(id, 'once'|'always'|'deny') · setModel(id, harness, model)
     subscribe(fn) → unsubscribe        fn({ id, kind })  kind: 'items' | 'state' | 'agent' | 'commit'
   <orr-session sid="stripe-retry">     the conversation + composer, drawn from the store
     attributes: sid · readonly · ro-text (read-only placeholder)   (a still page calls OrrSessions.configure({ still: true }))
     slot "dock": content pinned between the thread and the composer (a review card, a banner)
     events: orr-open-changes {sid, path} · orr-session-send {sid, text}

   Transcript items (one shape everywhere):
     meta · user · agent{streaming} · reason{secs, open} · event · tool{label, cmd, tok, lines, state, out[]}
     ext{ext, prompt, state, answer|error} · edits · consent{title, cmd, run[], final, deny}
     ask{ext, kind: choose|text|form|confirm, …} */
(() => {
  // exported HTML can run this file before components.js: wait for the kit, then build the store and <orr-session>
  const boot = (KIT) => {
  const { OrrElement, def, esc, emit, svgIcon } = KIT;

  // ───────────────────────── harnesses and models ─────────────────────────
  const HARNESS = {
    claude: { name: 'Claude Code', glyph: '✳', ink: 'var(--tool-claude)', provs: ['anthropic'] },
    codex: { name: 'Codex', glyph: '◆', ink: 'var(--tool-codex)', provs: ['openai'] },
    gemini: { name: 'Gemini', glyph: '✦', ink: 'var(--tool-gemini)', provs: ['google'] },
    copilot: { name: 'Copilot', glyph: '⬡', ink: 'var(--tool-copilot)', provs: ['anthropic', 'openai', 'google'] },
    cursor: { name: 'Cursor', glyph: '▸', ink: 'var(--tool-cursor)', provs: ['cursor', 'anthropic', 'openai'] },
    orrery: { name: 'Orrery', glyph: '', logo: true, ink: 'var(--accent-ink)', provs: ['anthropic', 'openai', 'google', 'ollama'] },
  };
  const PROVIDERS = [
    { id: 'anthropic', name: 'Anthropic', auth: 'Claude Max', models: [['opus-4.6', 'most capable', 15, 75], ['sonnet-4.6', 'balanced · default', 3, 15], ['haiku-4.5', 'fast', 1, 5]] },
    { id: 'openai', name: 'OpenAI', auth: 'API key', models: [['gpt-5.1-codex', 'code · default', 1.25, 10], ['gpt-5.1', 'general', 1.25, 10], ['gpt-5-mini', 'fast', 0.25, 2]] },
    { id: 'google', name: 'Google', auth: 'Gemini API key', models: [['gemini-2.5-pro', 'long context', 1.25, 10], ['gemini-2.5-flash', 'fast · default', 0.3, 2.5]] },
    { id: 'cursor', name: 'Cursor', auth: 'Cursor account', models: [['composer-1', 'agentic coding', 1.25, 10]] },
    { id: 'ollama', name: 'Ollama', auth: 'this machine', models: [['qwen3-coder', 'local · free', 0, 0]] },
  ];
  const provOf = (model) => (PROVIDERS.find((p) => p.models.some((m) => m[0] === model)) || PROVIDERS[0]).id;

  // ───────────────────────── the sessions ─────────────────────────
  // `host` is how the ADE names the machine; `machine` is the same machine in Orrery Cloud.
  const AGENTS = [
    { id: 'jwt-refresh', project: 'payments-service', task: 'Migrate auth to short-lived JWT + rotating refresh tokens', machine: 'VECTORGP66', prov: 'claude', model: 'opus-4.6', add: 256, del: 75, mark: true, elapsed: '21m 24s', cost: '$4.73', ctx: '82%', tok: '180k', wt: 'agent-a2' },
    { id: 'node22', project: 'payments-service', task: 'Upgrade runtime to Node 22 and bump all dependencies', machine: 'VECTORGP66', prov: 'gemini', model: 'gemini-2.5-flash', add: 29, del: 29, mark: true, elapsed: '38s', cost: '$0.91', ctx: '61%', tok: '175k', wt: 'agent-a3' },
    { id: 'checkout-tests', project: 'payments-service', task: 'Write integration tests for the checkout → capture flow', machine: 'VECTORGP66', prov: 'claude', model: 'sonnet-4.6', add: 236, del: 4, mark: true, elapsed: '10m 42s', cost: '$0.36', ctx: '57%', tok: '67k', wt: 'agent-a4' },
    { id: 'stripe-retry', project: 'payments-service', task: 'Add exponential-backoff retry to Stripe webhook handler', machine: 'VECTORGP66', prov: 'claude', model: 'sonnet-4.6', add: 250, del: 8, mark: true, elapsed: '6m 58s', cost: '$1.93', ctx: '46%', tok: '361k', wt: 'agent-a1' },
    { id: 'reconcile-refactor', project: 'payments-service', task: 'Refactor nightly reconciliation job into idempotent steps', machine: 'cloud-orrery-1', prov: 'codex', model: 'gpt-5.1-codex', add: 257, del: 80, mark: false, elapsed: '3m 24s', cost: '$0.89', ctx: '61%', tok: '177k', wt: 'agent-a5' },
    { id: 'idempotency-keys', project: 'payments-service', task: 'Add idempotency keys to the public payments API', machine: 'VECTORGP66', prov: 'cursor', model: 'composer-1', add: 0, del: 0, noCounts: true, mark: false, elapsed: '—', cost: '$0.29', ctx: '30%', tok: '59k', wt: 'agent-a6' },
    { id: 'a11y-audit', project: 'web-dashboard', task: 'Fix WCAG AA contrast + keyboard-nav issues across the dashboard', machine: 'cloud-orrery-1', prov: 'codex', model: 'gpt-5.1-codex', add: 53, del: 23, mark: true, elapsed: '2m 2s', cost: '$0.41', ctx: '38%', tok: '88k', wt: 'agent-b1' },
    { id: 'settings-redesign', project: 'web-dashboard', task: 'Rebuild the account settings page with the new design tokens', machine: 'cloud-orrery-1', prov: 'claude', model: 'sonnet-4.6', add: 234, del: 100, mark: false, elapsed: '5m 16s', cost: '$1.69', ctx: '47%', tok: '333k', wt: 'agent-b2' },
    { id: 'tf-modules', project: 'infra-terraform', task: 'Split monolithic main.tf into reusable network/db/cache modules', machine: 'build-box', kept: true, offlineSince: '14:02', unsynced: 2, prov: 'gemini', model: 'gemini-2.5-pro', add: 246, del: 240, mark: true, elapsed: '15m 4s', cost: '$0.83', ctx: '93%', tok: '162k', wt: 'agent-c1' },
  ].map((a) => Object.assign(a, {
    host: a.machine === 'VECTORGP66' ? 'local · this machine' : 'host · ' + a.machine,
    repo: 'kouji-dev/' + a.project, branch: 'agent/' + a.id, path: '~/.orchestra/worktrees/' + a.wt, effort: 'medium',
  }));
  const STATES = { 'jwt-refresh': 'blocked', 'node22': 'waiting', 'checkout-tests': 'done', 'stripe-retry': 'blocked', 'reconcile-refactor': 'running', 'idempotency-keys': 'idle', 'a11y-audit': 'waiting', 'settings-redesign': 'running', 'tf-modules': 'done' };

  // ───────────────────────── files each session changed (unified diff lines: " " context, "+" added, "-" removed) ─────────────────────────
const FILE_SRC = {
    'stripe-retry': [
      { path: 'src/webhooks/stripe.ts', status: 'M', src: [
        " import type { Request, Response } from 'express';",
        " import Stripe from 'stripe';",
        " import { config } from '../config';",
        "+import { withRetry, isRetryable } from './retry';",
        "+import { queueConfig } from '../config/queue';",
        ' ',
        ' const stripe = new Stripe(config.stripeKey);',
        ' ',
        ' export async function handleWebhook(req: Request, res: Response) {',
        "   const sig = req.headers['stripe-signature'] as string;",
        '   let event: Stripe.Event;',
        '   try {',
        '     event = stripe.webhooks.constructEvent(req.body, sig, config.webhookSecret);',
        '   } catch (err) {',
        '     return res.status(400).send(`Webhook Error: ${(err as Error).message}`);',
        '   }',
        ' ',
        '-  await dispatch(event);',
        '-  res.json({ received: true });',
        '+',
        '+  if (await alreadyProcessed(event.id)) {',
        '+    return res.json({ received: true, duplicate: true });',
        '+  }',
        '+',
        '+  try {',
        '+    await withRetry(() => dispatch(event), {',
        '+      attempts: queueConfig.retry.attempts,',
        '+      baseMs: queueConfig.retry.baseMs,',
        '+      maxMs: queueConfig.retry.maxMs,',
        '+      retryOn: isRetryable,',
        '+    });',
        '+    await markProcessed(event.id);',
        '+    res.json({ received: true });',
        '+  } catch (err) {',
        "+    log.error('stripe webhook failed after retries', { id: event.id, err });",
        '+    res.status(500).json({ received: false });',
        '+  }',
        ' }',
        ' ',
        ' async function dispatch(event: Stripe.Event) {',
        '   switch (event.type) {',
        "     case 'payment_intent.succeeded':",
        '       return onPaymentSucceeded(event.data.object as Stripe.PaymentIntent);',
        "-    case 'charge.refunded':",
        '-      return onRefund(event.data.object as Stripe.Charge);',
        '-    default:',
        '-      return;',
        "+    case 'charge.refunded':",
        '+      return onRefund(event.data.object as Stripe.Charge);',
        "+    case 'invoice.payment_failed':",
        '+      return onInvoiceFailed(event.data.object as Stripe.Invoice);',
        '+    default:',
        "+      log.debug('ignored stripe event', { type: event.type });",
        '+      return;',
        '   }',
        ' }',
        ' ',
        '+async function alreadyProcessed(id: string) {',
        '+  return (await db.webhookEvents.findUnique({ where: { id } })) !== null;',
        '+}',
        '+',
        '+async function markProcessed(id: string) {',
        '+  await db.webhookEvents.create({ data: { id, at: new Date() } });',
        '+}',
      ] },
      { path: 'src/webhooks/retry.ts', status: 'A', src: [
        '+/**',
        '+ * Exponential backoff for outbound calls made while handling a webhook.',
        '+ * Schedule: 1s, 2s, 4s, 8s, 16s (capped), with ±20% jitter.',
        '+ * Only 429 and 5xx are retried; Retry-After wins when present.',
        '+ */',
        '+',
        '+export interface RetryOptions {',
        '+  attempts: number;',
        '+  baseMs: number;',
        '+  maxMs: number;',
        '+  retryOn?: (err: unknown) => boolean;',
        '+  sleep?: (ms: number) => Promise<void>;',
        '+  onRetry?: (info: RetryInfo) => void;',
        '+}',
        '+',
        '+export interface RetryInfo {',
        '+  attempt: number;',
        '+  delayMs: number;',
        '+  error: unknown;',
        '+}',
        '+',
        '+export class RetryExhausted extends Error {',
        '+  constructor(public readonly attempts: number, public readonly last: unknown) {',
        '+    super(`gave up after ${attempts} attempts`);',
        "+    this.name = 'RetryExhausted';",
        '+  }',
        '+}',
        '+',
        '+const defaultSleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));',
        '+',
        '+export function isRetryable(err: unknown): boolean {',
        '+  const status = statusOf(err);',
        '+  if (status === undefined) return true; // network error: retry',
        '+  return status === 429 || status >= 500;',
        '+}',
        '+',
        '+export function statusOf(err: unknown): number | undefined {',
        "+  if (typeof err !== 'object' || err === null) return undefined;",
        '+  const e = err as { status?: number; statusCode?: number };',
        '+  return e.status ?? e.statusCode;',
        '+}',
        '+',
        '+export function retryAfterMs(err: unknown): number | undefined {',
        "+  if (typeof err !== 'object' || err === null) return undefined;",
        '+  const headers = (err as { headers?: Record<string, string> }).headers;',
        "+  const raw = headers?.['retry-after'];",
        '+  if (!raw) return undefined;',
        '+  const secs = Number(raw);',
        '+  if (!Number.isNaN(secs)) return secs * 1000;',
        '+  const at = Date.parse(raw);',
        '+  return Number.isNaN(at) ? undefined : Math.max(0, at - Date.now());',
        '+}',
        '+',
        '+export function delayFor(attempt: number, opts: RetryOptions): number {',
        '+  const exp = Math.min(opts.maxMs, opts.baseMs * 2 ** (attempt - 1));',
        '+  const jitter = exp * 0.2 * (Math.random() * 2 - 1);',
        '+  return Math.round(exp + jitter);',
        '+}',
        '+',
        '+export async function withRetry<T>(fn: () => Promise<T>, opts: RetryOptions): Promise<T> {',
        '+  const sleep = opts.sleep ?? defaultSleep;',
        '+  const retryOn = opts.retryOn ?? isRetryable;',
        '+  let last: unknown;',
        '+',
        '+  for (let attempt = 1; attempt <= opts.attempts; attempt++) {',
        '+    try {',
        '+      return await fn();',
        '+    } catch (err) {',
        '+      last = err;',
        '+      if (!retryOn(err) || attempt === opts.attempts) break;',
        '+',
        '+      const delayMs = retryAfterMs(err) ?? delayFor(attempt, opts);',
        '+      opts.onRetry?.({ attempt, delayMs, error: err });',
        '+      await sleep(delayMs);',
        '+    }',
        '+  }',
        '+',
        '+  throw new RetryExhausted(opts.attempts, last);',
        '+}',
        '+',
        '+export const DEFAULT_RETRY: RetryOptions = {',
        '+  attempts: 5,',
        '+  baseMs: 1000,',
        '+  maxMs: 16000,',
        '+};',
        '+',
        '+/** One attempt, no delay: for tests and dry runs. */',
        '+export const NO_RETRY: RetryOptions = { attempts: 1, baseMs: 0, maxMs: 0 };',
      ] },
      { path: 'src/config/queue.ts', status: 'M', src: [
        ' export const queueConfig = {',
        "   name: 'stripe-webhooks',",
        '   concurrency: 4,',
        '-  retries: 3,',
        '-  backoff: 2000,',
        '+  retry: {',
        '+    attempts: Number(process.env.STRIPE_RETRY_ATTEMPTS ?? 5),',
        '+    baseMs: 1000,',
        '+    maxMs: 16000,',
        '+  },',
        ' };',
      ] },
      { path: 'test/webhooks/retry.test.ts', status: 'A', src: [
        "+import { describe, it, expect, vi } from 'vitest';",
        "+import { withRetry, isRetryable, retryAfterMs, delayFor, RetryExhausted } from '../../src/webhooks/retry';",
        '+',
        '+const opts = { attempts: 5, baseMs: 1000, maxMs: 16000, sleep: vi.fn(async () => {}) };',
        '+const fail = (status?: number, headers?: Record<string, string>) => Object.assign(new Error(), { status, headers });',
        '+',
        "+describe('withRetry', () => {",
        "+  it('returns the first success', async () => {",
        "+    const fn = vi.fn().mockResolvedValue('ok');",
        "+    await expect(withRetry(fn, opts)).resolves.toBe('ok');",
        '+    expect(fn).toHaveBeenCalledTimes(1);',
        '+  });',
        '+',
        "+  it('retries 5xx until it succeeds', async () => {",
        "+    const fn = vi.fn().mockRejectedValueOnce(fail(503)).mockRejectedValueOnce(fail(502)).mockResolvedValue('ok');",
        "+    await expect(withRetry(fn, opts)).resolves.toBe('ok');",
        '+    expect(fn).toHaveBeenCalledTimes(3);',
        '+  });',
        '+',
        "+  it('gives up after 5 attempts', async () => {",
        '+    const fn = vi.fn().mockRejectedValue(fail(500));',
        '+    await expect(withRetry(fn, opts)).rejects.toBeInstanceOf(RetryExhausted);',
        '+    expect(fn).toHaveBeenCalledTimes(5);',
        '+  });',
        '+',
        "+  it('does not retry a 4xx other than 429', async () => {",
        '+    const fn = vi.fn().mockRejectedValue(fail(400));',
        '+    await expect(withRetry(fn, opts)).rejects.toBeInstanceOf(RetryExhausted);',
        '+    expect(fn).toHaveBeenCalledTimes(1);',
        '+  });',
        '+',
        "+  it('honors Retry-After', async () => {",
        '+    const sleep = vi.fn(async () => {});',
        "+    const fn = vi.fn().mockRejectedValueOnce(fail(429, { 'retry-after': '3' })).mockResolvedValue('ok');",
        '+    await withRetry(fn, { ...opts, sleep });',
        '+    expect(sleep).toHaveBeenCalledWith(3000);',
        '+  });',
        '+});',
        '+',
        "+describe('helpers', () => {",
        "+  it('classifies statuses', () => {",
        '+    expect(isRetryable(fail(429))).toBe(true);',
        '+    expect(isRetryable(fail(500))).toBe(true);',
        '+    expect(isRetryable(fail(404))).toBe(false);',
        '+    expect(isRetryable(new Error())).toBe(true);',
        '+  });',
        '+',
        "+  it('reads Retry-After in seconds', () => {",
        "+    expect(retryAfterMs(fail(429, { 'retry-after': '2' }))).toBe(2000);",
        '+  });',
        '+',
        "+  it('caps the delay at maxMs', () => {",
        '+    for (let i = 0; i < 20; i++) {',
        '+      expect(delayFor(10, opts)).toBeLessThanOrEqual(16000 * 1.2);',
        '+    }',
        '+  });',
        "+  it('grows exponentially', () => {",
        '+    const mid = (n: number) => opts.baseMs * 2 ** (n - 1);',
        '+    expect(mid(3)).toBe(4000);',
        '+  });',
        '+});',
      ] },
      { path: 'docs/webhooks/retry-design.md', status: 'M', src: [
        ' # Stripe webhook retries',
        ' ',
        '+Webhook events are deduplicated by `event.id` before any work starts.',
        '+',
        '+## Schedule',
        '+',
        '+Outbound calls made while handling an event retry with exponential backoff:',
        '+5 attempts, 1s → 2s → 4s → 8s → 16s, each with ±20% jitter.',
        '+',
        '+| Attempt | Base delay | With jitter |',
        '+|---|---|---|',
        '+| 1 | 1s | 0.8–1.2s |',
        '+| 2 | 2s | 1.6–2.4s |',
        '+| 3 | 4s | 3.2–4.8s |',
        '+| 4 | 8s | 6.4–9.6s |',
        '+| 5 | 16s | 12.8–19.2s |',
        '+',
        '+## What is retried',
        '+',
        '+- HTTP 429 and every 5xx.',
        '+- Network errors with no status.',
        '+- Nothing else: a 4xx is a bug on our side and retrying it only hides it.',
        '+',
        '+When the response carries `Retry-After`, it wins over the schedule.',
        '+',
        '+## After the last attempt',
        '+',
        '+The handler answers 500 so Stripe redelivers the event later; Stripe keeps',
        '+trying for up to three days. Our own five attempts only cover short outages.',
        '+',
        '+## Configuration',
        '+',
        '+`STRIPE_RETRY_ATTEMPTS` overrides the attempt count. The delays are fixed.',
        '+',
        '+## Idempotency',
        '+',
        '+Every processed `event.id` is written to `webhook_events`. A redelivered',
        '+event is acknowledged with `duplicate: true` and does no work.',
        '+',
        '+## Observability',
        '+',
        '+- `stripe.webhook.retry` counter, tagged with the attempt number.',
        '+- `stripe.webhook.exhausted` counter when all attempts fail.',
        '+- A log line at error level with the event id and the last error.',
        '+',
        '+## Out of scope',
        '+',
        '+- Retrying inbound delivery: Stripe owns that.',
        '+- A dead-letter queue: tracked separately.',
        '+- Changing the handler timeout (30s): unchanged.',
        '+- Retrying our own outbound webhooks: a separate plan.',
        '+- Alerting on the exhausted counter: in the on-call runbook.',
        '+',
        '+## Testing',
        '+',
        '+`test/webhooks/retry.test.ts` covers the schedule, the status rules and',
        '+`Retry-After`. The sleep function is injected, so the suite runs in',
        '+milliseconds.',
        '+',
        '+## Rollout',
        '+',
        '+Ships behind no flag: the old path had no retry at all, so any retry is an',
        '+improvement. Watch the exhausted counter for the first week.',
        '+',
        ' ## Related',
        ' ',
        ' - docs/webhooks/overview.md',
      ] },
    ],
    'jwt-refresh': [
      { path: 'src/auth/jwt.ts', status: 'M', src: [
        " import jwt from 'jsonwebtoken';",
        ' ',
        '-export const ACCESS_TTL = 60 * 60 * 24;',
        "+export const ACCESS_TTL = 15 * 60; // 15 minutes",
        ' ',
        ' export function sign(userId: string) {',
        '   return jwt.sign({ sub: userId }, secret(), { expiresIn: ACCESS_TTL });',
        ' }',
      ] },
      { path: 'src/auth/refresh.ts', status: 'A', src: [
        "+import { randomBytes } from 'node:crypto';",
        '+',
        '+export const REFRESH_TTL = 60 * 60 * 24 * 30;',
        '+',
        '+export async function issue(userId: string, store: TokenStore) {',
        "+  const token = randomBytes(32).toString('base64url');",
        '+  await store.put(token, userId, REFRESH_TTL);',
        '+  return token;',
        '+}',
        '+',
        '+export async function rotate(old: string, store: TokenStore) {',
        '+  const userId = await store.take(old); // one use only',
        "+  if (!userId) throw new Error('refresh token reused or expired');",
        '+  return issue(userId, store);',
        '+}',
      ] },
    ],
    'node22': [
      { path: 'package.json', status: 'M', src: [
        ' {',
        '   "engines": {',
        '-    "node": ">=20.11"',
        '+    "node": ">=22.11"',
        '   },',
        '   "devDependencies": {',
        '-    "@types/node": "^20.11.0",',
        '-    "typescript": "^5.4.5"',
        '+    "@types/node": "^22.9.0",',
        '+    "typescript": "^5.6.3"',
        '   }',
        ' }',
      ] },
      { path: '.nvmrc', status: 'M', src: ['-20.11.0', '+22.11.0'] },
    ],
    'checkout-tests': [
      { path: 'test/integration/checkout.test.ts', status: 'A', src: [
        "+import { describe, it, expect } from 'vitest';",
        "+import { checkout, capture } from '../helpers';",
        '+',
        "+describe('checkout → capture', () => {",
        "+  it('captures an authorised payment', async () => {",
        '+    const intent = await checkout({ amount: 4200 });',
        '+    const result = await capture(intent.id);',
        "+    expect(result.status).toBe('succeeded');",
        '+  });',
        '+});',
      ] },
    ],
    'reconcile-refactor': [
      { path: 'src/jobs/reconcile.ts', status: 'M', src: [
        '-export async function reconcile() {',
        '-  // 240 lines: fetch, diff, write, notify',
        '-}',
        "+import { fetchLedger, diffLedger, writeFixes, notify } from './steps';",
        '+',
        '+export async function reconcile(day: string) {',
        '+  const ledger = await fetchLedger(day);',
        '+  const fixes = diffLedger(ledger);',
        '+  await writeFixes(day, fixes); // idempotent: keyed by day + row',
        '+  await notify(day, fixes.length);',
        '+}',
      ] },
    ],
    'idempotency-keys': [],
    'a11y-audit': [
      { path: 'src/components/Button.tsx', status: 'M', src: [
        ' export function Button({ children, ...rest }: Props) {',
        '-  return <div className="btn" onClick={rest.onClick}>{children}</div>;',
        '+  return <button type="button" className="btn" {...rest}>{children}</button>;',
        ' }',
      ] },
    ],
    'settings-redesign': [
      { path: 'src/pages/Settings.tsx', status: 'M', src: [
        ' export default function Settings() {',
        '   return (',
        '-    <div style={{ background: "#fff", padding: 24 }}>',
        '+    <div className="page" style={{ background: "var(--panel)", padding: "var(--sp-9)" }}>',
        '       <h1>Account</h1>',
        '     </div>',
        '   );',
        ' }',
      ] },
    ],
    'tf-modules': [
      { path: 'main.tf', status: 'M', src: [
        '-resource "aws_vpc" "main" {',
        '-  cidr_block = "10.0.0.0/16"',
        '-}',
        '+module "network" {',
        '+  source = "./modules/network"',
        '+  cidr   = "10.0.0.0/16"',
        '+}',
      ] },
      { path: 'modules/network/main.tf', status: 'A', src: [
        '+variable "cidr" { type = string }',
        '+',
        '+resource "aws_vpc" "this" {',
        '+  cidr_block = var.cidr',
        '+}',
      ] },
    ],
  };

  // ───────────────────────── transcripts ─────────────────────────
  function seedTx() {
    const U = (text, time) => ({ k: 'user', text: text, time: time || 'now' });
    const A = (text, time) => ({ k: 'agent', text: text, time: time || 'now' });
    const R = (secs, text) => ({ k: 'reason', secs: secs, text: text });
    const T = (label, cmd, tok, lines, state, out) => ({ k: 'tool', label: label, cmd: cmd, tok: tok, lines: lines, state: state || 'ok', out: out || null });
    const E = (text) => ({ k: 'event', text: text });
    const M = { k: 'meta' };
    const docs = 'Plan is in: the reconciliation job becomes four steps (fetch, diff, write, notify), each keyed by day so a rerun writes nothing twice. Splitting the 240-line function now.';
    return {
      'stripe-retry': [M,
        U('Add retry with exponential backoff to the Stripe webhook handler. Cap at 5 attempts.', '−6m'),
        R(6, 'Stripe retries failed webhooks on its own schedule, so a local retry only has to cover the outbound calls. Retry 429 and 5xx, never 4xx; honour Retry-After when it is sent.'),
        A("On it. I'll add a `withRetry` helper with a 1→16s schedule, mark only 429/5xx as retryable, and honor `Retry-After`.", '−6m'),
        E('worktree mounted → worktrees/agent-a1'),
        T('git checkout', 'git checkout -b agent/stripe-retry a3f91c2', '877 tok', '1 lines', 'ok', ["Switched to a new branch 'agent/stripe-retry'"]),
        { k: 'ext', ext: 'git', prompt: 'Name the branch from the task in three words', state: 'done', tok: '231 tok', answer: 'stripe-webhook-retry', usage: '224 in · 7 out' },
        T('deps', 'pnpm install --frozen-lockfile', '442 tok', '1 lines', 'ok', ['Lockfile is up to date, resolution step is skipped · Done in 2.1s']),
        T('test', 'pnpm vitest run test/webhooks/retry.test.ts', '923 tok', '2 lines', 'ok', ['✓ test/webhooks/retry.test.ts (6 tests) 41ms', 'Test Files  1 passed (1) · Tests  6 passed (6)']),
        T('typecheck', 'pnpm tsc --noEmit', '861 tok', '1 lines', 'ok', ['no errors']),
        { k: 'edits' },
        A("Helper + tests in place, 6/6 passing. Type-check is running — I'll commit once it's green.", 'now'),
        { k: 'consent', title: 'stripe-retry wants to run', cmd: 'pnpm add p-retry@5', time: 'now',
          run: [{ label: 'deps', cmd: 'pnpm add p-retry@5', tok: '512 tok', lines: '3 lines', ms: 1500, out: ['+ p-retry 5.1.2', 'Progress: resolved 412, reused 411, downloaded 1', 'Done in 3.4s'] }, { label: 'typecheck', cmd: 'pnpm tsc --noEmit', tok: '861 tok', lines: '1 lines', ms: 1800, out: ['no errors'] }, { label: 'git commit', cmd: 'git commit -m "webhooks: retry Stripe calls with backoff"', tok: '402 tok', lines: '1 lines', ms: 1200, commit: 'webhooks: retry Stripe calls with backoff', out: ['[agent/stripe-retry e41c09b] webhooks: retry Stripe calls with backoff · 5 files changed, 250 insertions(+), 8 deletions(-)'] }],
          final: 'Type-check is green and the change is committed on agent/stripe-retry. Push and open the PR when you are happy with the diff.',
          deny: 'Understood, no new dependency. The hand-rolled `withRetry` covers it; I will finish the type-check and commit.' },
      ],
      'jwt-refresh': [M,
        U('Migrate auth to short-lived JWT + rotating refresh tokens.', '−22m'),
        R(11, 'Short access tokens are only safe if refresh tokens rotate and a reused one revokes the family. That needs a store with atomic swap.'),
        A('Access tokens now live 15 minutes; refresh tokens rotate on every use. 11 jwt tests pass, `refresh.test.ts` fails: the token store is not configured yet.', '−3m'),
        T('test', 'pnpm vitest run test/auth', '1.2k tok', '14 lines', 'error', ['✓ test/auth/jwt.test.ts (11 tests)', '✗ test/auth/refresh.test.ts > rotates on use', '  Error: TokenStore is not configured', 'Tests  1 failed | 11 passed (12)']),
        A('I need a store for refresh tokens. Redis is already in docker-compose for sessions, so I propose to use it.', '−2m'),
        { k: 'consent', title: 'jwt-refresh wants to run', cmd: 'docker compose up -d redis && pnpm add ioredis', time: '2m',
          run: [{ label: 'deps', cmd: 'docker compose up -d redis && pnpm add ioredis', tok: '640 tok', lines: '4 lines', ms: 1600, out: ['Container payments-redis-1  Started', '+ ioredis 5.4.1'] }, { label: 'test', cmd: 'pnpm vitest run test/auth', tok: '1.1k tok', lines: '2 lines', ms: 2000, out: ['Tests  13 passed (13)'] }],
          final: 'Refresh tokens are stored in Redis now; all 13 auth tests pass.',
          deny: 'Then I will keep the store in Postgres: a `refresh_tokens` table with a unique index. Say if you prefer that.' },
      ],
      'node22': [M,
        U('Upgrade runtime to Node 22 and bump all dependencies.', '−4m'),
        T('deps', 'pnpm up --latest', '2.3k tok', '41 lines', 'ok', ['Packages: +18 -21', 'express 4.21.1 → 5.0.1', 'vitest 2.1.4 → 3.0.2', '… 38 more']),
        T('ci', 'gh workflow run ci.yml --ref agent/node22', '310 tok', '1 lines', 'ok', ['✓ Created workflow_dispatch event for ci.yml at agent/node22']),
        A('Engines and `.nvmrc` are on 22.11. 3 checks are queued: lint, typecheck, test-matrix. Should I wait for them or open the PR now?', '38s'),
        { k: 'ask', ext: 'ci', kind: 'choose', many: true, q: 'Which checks must pass before the PR opens?', choices: ['lint', 'typecheck', 'test-matrix'], sel: ['lint', 'typecheck'], time: '30s' },
      ],
      'checkout-tests': [M,
        U('Write integration tests for the checkout → capture flow.', '−11m'),
        T('test', 'pnpm vitest run test/integration', '1.4k tok', '6 lines', 'ok', ['✓ checkout.test.ts > creates a payment intent', '✓ checkout.test.ts > captures on confirm', '✓ checkout.test.ts > refunds a capture', 'Tests  9 passed (9)']),
        T('git commit', "git commit -am 'test: checkout capture integration suite'", '390 tok', '1 lines', 'ok', ['[agent/checkout-tests 9b21e07] test: checkout capture integration suite']),
        { k: 'edits' },
        A('Task complete: 3 files, 236 insertions, all green. Ready to merge into main.', '−1m'),
        { k: 'ext', ext: 'git', prompt: 'Write the PR description from the diff', state: 'error', tok: '—', error: 'provider error 429: rate limited · try again from /git pr in a minute' },
        { k: 'ask', ext: 'git', kind: 'confirm', q: 'Merge agent/checkout-tests into main?', detail: '3 commits · fast-forward · deletes the branch afterwards', time: 'now' },
      ],
      'reconcile-refactor': [M,
        U('Refactor the nightly reconciliation job into idempotent steps.', '−4m'),
        R(8, 'The job writes ledger rows and sends emails in one pass. If each step is keyed by the business day, a rerun can skip what it already did.'),
        T('read', 'src/jobs/reconcile.ts', '2.1k tok', '240 lines'),
        T('test', 'pnpm vitest run src/jobs', '—', 'running', 'running'),
        { k: 'ext', ext: 'lint', prompt: 'Explain the 3 new warnings in reconcile.ts', state: 'running', tok: '—', answer: 'Two are unused imports left by the split; the third is a floating promise in notify' },
        { k: 'agent', text: docs, time: 'now', streaming: true, shown: 0, after: 'reconcileDone' },
      ],
      'idempotency-keys': [M,
        U('Add idempotency keys to the public payments API.', '−1m'),
        E('queued — awaiting worktree allocation'),
        { k: 'ask', ext: 'jira', kind: 'text', q: 'Which ticket is this work for?', placeholder: 'PAY-123', time: 'now' },
      ],
      'a11y-audit': [M,
        U('Fix WCAG AA contrast + keyboard-nav issues across the dashboard.', '−3m'),
        T('audit', 'pnpm axe ./src --tags wcag2aa', '3.0k tok', '12 lines', 'ok', ['color-contrast  7 nodes', 'button-name     2 nodes', 'focus-order     3 nodes']),
        { k: 'edits' },
        A('12 issues. I fixed the `Button` (it was a div). Before I touch colours: may I change the brand grey `#9aa0a6` to `#6b7178` so it passes 4.5:1?', '2m'),
        { k: 'ask', ext: 'a11y', kind: 'choose', q: 'Which contrast target should the audit hold the dashboard to?', choices: ['AA · 4.5:1', 'AAA · 7:1', 'AA large text only'], dflt: 'AA · 4.5:1', sel: 'AA · 4.5:1', time: '1m' },
      ],
      'settings-redesign': [M,
        U('Rebuild the account settings page with the new design tokens.', '−6m'),
        T('dev', 'pnpm vite', '—', 'VITE v5.4.0 ready', 'running', ['VITE v5.4.0  ready in 412 ms', '➜  Local:   http://localhost:5173/']),
        A('Applying the new tokens to `Settings.tsx`; 3 components rebuilt so far.', 'now'),
        { k: 'ask', ext: 'changelog', kind: 'text', multiline: true, q: 'What changed for users? It goes in the release notes.', placeholder: 'One line per change, e.g. Settings has a new Billing tab', time: 'now' },
      ],
      'tf-modules': [M,
        U('Split monolithic main.tf into reusable network/db/cache modules.', '−16m'),
        T('plan', 'terraform plan', '4.4k tok', '0 to add, 0 to change', 'ok', ['No changes. Your infrastructure matches the configuration.']),
        { k: 'edits' },
        A('Done: three modules, and `terraform plan` shows no changes against prod. Ready to merge.', '−1m'),
        { k: 'ask', ext: 'deploy', kind: 'form', q: 'Promote tf-modules to staging', time: 'now', vals: { workspace: 'staging-eu' }, errs: {},
          fields: [{ name: 'workspace', label: 'Workspace', placeholder: 'staging-eu', required: true, hint: 'a workspace name' }, { name: 'approver', label: 'Approver', placeholder: '@handle', required: true, hint: 'a teammate\'s handle, e.g. @sam' },
            { name: 'window', label: 'Window', placeholder: 'now, or 18:00 UTC' }, { name: 'notify', label: 'Notify', placeholder: '#releases' }] },
      ],
    };
  }

  // ───────────────────────── files: parsed once, shared by every Changes view ─────────────────────────
  const parse = (src) => {
    const out = []; let o = 0, n = 0;
    src.forEach((raw) => {
      const s = raw.charAt(0), t = raw.slice(1);
      if (s === '+') { n++; out.push({ kind: 'add', n: n, b: n, text: t }); }
      else if (s === '-') { o++; out.push({ kind: 'del', n: o, a: o, text: t }); }
      else { o++; n++; out.push({ kind: 'ctx', n: n, a: o, b: n, text: t }); }
    });
    return out;
  };
  const fcache = {};
  function files(id) {
    if (!fcache[id]) {
      fcache[id] = (FILE_SRC[id] || []).map((f) => {
        const lines = parse(f.src); const changes = [];
        lines.forEach((l, i) => { if (l.kind !== 'ctx' && (i === 0 || lines[i - 1].kind === 'ctx')) changes.push(i); });
        const parts = f.path.split('/');
        return { path: f.path, status: f.status, lines: lines, changes: changes, name: parts.pop(), dir: parts.join('/'),
          add: lines.filter((l) => l.kind === 'add').length, del: lines.filter((l) => l.kind === 'del').length };
      });
    }
    return fcache[id];
  }
  // orr-diff rows for one file: hunks around each change, 3 lines of context
  function diff(id, path) {
    const f = files(id).find((x) => x.path === path); if (!f) return [];
    const near = f.lines.map((l, i) => f.lines.slice(Math.max(0, i - 3), i + 4).some((x) => x.kind !== 'ctx'));
    const rows = []; let open = false;
    f.lines.forEach((l, i) => {
      if (!near[i]) { open = false; return; }
      if (!open) { rows.push({ t: 'hunk', text: '@@ ' + (l.a || l.n) + ' @@' }); open = true; }
      rows.push(l.kind === 'add' ? { t: 'add', b: l.b, text: l.text } : l.kind === 'del' ? { t: 'del', a: l.a, text: l.text } : { t: 'ctx', a: l.a, b: l.b, text: l.text });
    });
    return rows;
  }

  // ───────────────────────── the store ─────────────────────────
  let seq = 0; const key = () => 'i' + (++seq);
  const S = { agents: AGENTS.map((a) => Object.assign({}, a)), tx: {}, state: Object.assign({}, STATES), queue: {}, drafts: {}, still: false, subs: [], timers: [], iv: null };
  const seed = seedTx();
  Object.keys(seed).forEach((id) => { S.tx[id] = seed[id].map((x) => Object.assign({ _k: key() }, x)); });

  const notify = (id, kind) => { S.subs.slice().forEach((fn) => { try { fn({ id: id, kind: kind }); } catch (e) { console.error(e); } }); };
  const later = (id, ms, fn) => { if (S.still) return; const t = setTimeout(() => { S.timers = S.timers.filter((x) => x.t !== t); fn(); }, ms); S.timers.push({ t: t, id: id }); };
  const cancel = (id) => { S.timers.filter((x) => x.id === id).forEach((x) => clearTimeout(x.t)); S.timers = S.timers.filter((x) => x.id !== id); };
  const agent = (id) => S.agents.find((a) => a.id === id);
  const items = (id) => S.tx[id] || [];
  const set = (id, arr, quiet) => { S.tx[id] = arr.map((x) => (x._k ? x : Object.assign({ _k: key() }, x))); if (!quiet) notify(id, 'items'); };
  const push = (id, item) => { const it = Object.assign({ _k: key() }, item); set(id, items(id).concat([it])); ensureTick(); return it._k; };
  const patch = (id, k, p, quiet) => set(id, items(id).map((x) => (x._k === k ? Object.assign({}, x, typeof p === 'function' ? p(x) : p) : x)), quiet);
  const setState = (id, s) => { if (S.state[id] === s) return; S.state[id] = s; notify(id, 'state'); };
  const num = (s) => { const m = /([\d.]+)\s*k/.exec(String(s)); return m ? parseFloat(m[1]) * 1000 : parseFloat(String(s).replace(/[^\d.]/g, '')) || 0; };
  const spend = (id, tok) => {
    const a = agent(id); if (!a) return;
    const p = PROVIDERS.find((x) => x.id === provOf(a.model)); const m = p && p.models.find((x) => x[0] === a.model);
    const t = num(a.tok) + tok; const usd = num(a.cost) + tok / 1e6 * ((m ? m[2] * 0.8 + m[3] * 0.2 : 3));
    a.tok = t >= 1000 ? (t / 1000).toFixed(t >= 100000 ? 0 : 1) + 'k' : String(t); a.cost = '$' + usd.toFixed(2);
    a.ctx = Math.min(97, (parseInt(a.ctx, 10) || 0) + Math.max(1, Math.round(tok / 4000))) + '%';
    notify(id, 'agent');
  };

  // streaming: one ticker for the whole page, only while something streams
  function ensureTick() {
    if (S.still || S.iv) return;
    S.iv = setInterval(() => {
      let any = false;
      Object.keys(S.tx).forEach((id) => {
        const arr = S.tx[id]; const i = arr.findIndex((x) => x.streaming); if (i < 0) return;
        any = true;
        const it = Object.assign({}, arr[i]); it.shown = Math.min(it.text.length, (it.shown || 0) + 4);
        let after = null; if (it.shown >= it.text.length) { it.streaming = false; after = it.after; }
        const next = arr.slice(); next[i] = it; S.tx[id] = next; notify(id, 'items');
        if (after) runAfter(id, after);
      });
      if (!any) { clearInterval(S.iv); S.iv = null; }
    }, 32);
  }
  function say(id, text, after) {
    push(id, { k: 'agent', text: text, time: 'now', streaming: !S.still, shown: S.still ? text.length : 0, after: after });
    spend(id, Math.round(text.length * 1.6));
    if (S.still) runAfter(id, after);
  }
  function runAfter(id, key) {
    if (key === 'reconcileDone') {
      later(id, 1400, () => {
        set(id, items(id).map((x) => (x.k === 'tool' && x.state === 'running' ? Object.assign({}, x, { state: 'ok', tok: '1.6k tok', lines: '9 passed', out: ['✓ src/jobs/reconcile.test.ts (9 tests)'] }) : x.k === 'ext' && x.state === 'running' ? Object.assign({}, x, { state: 'done', tok: '402 tok', usage: '380 in · 22 out' }) : x)));
        later(id, 900, () => say(id, 'All four steps pass their tests and a rerun of the same day writes nothing. Ready for your review.', 'toWaiting'));
      });
    }
    if (key === 'toWaiting') { setState(id, 'waiting'); nextQueued(id); }
    if (key === 'toDone') setState(id, 'done');
  }
  function runSeq(id, steps, final, i) {
    i = i || 0;
    if (i >= steps.length) { if (final) say(id, final, 'toWaiting'); else { setState(id, 'waiting'); nextQueued(id); } return; }
    const r = steps[i];
    const k = push(id, { k: 'tool', label: r.label, cmd: r.cmd, tok: '…', lines: 'running', state: 'running', out: null });
    later(id, r.ms || 1200, () => {
      patch(id, k, { state: r.fail ? 'error' : 'ok', tok: r.tok, lines: r.lines, out: r.out || null });
      spend(id, num(r.tok) || 400);
      if (r.commit) notify(id, 'commit:' + r.commit);
      if (r.event) push(id, { k: 'event', text: r.event });
      if (r.edits) push(id, { k: 'edits' });
      runSeq(id, steps, final, i + 1);
    });
  }
  function answer(id, choice) {
    const c = items(id).find((x) => x.k === 'consent'); if (!c) return;
    const label = { once: 'Allowed once', always: 'Always allowed', deny: 'Denied' }[choice];
    set(id, items(id).filter((x) => x !== c).concat([{ k: 'event', text: label + ' · ' + c.cmd + ' · by you', tone: choice === 'deny' ? 'del' : 'add' }]));
    setState(id, 'running');
    if (choice === 'deny') { say(id, c.deny || 'Understood, I will not run it.', 'toWaiting'); return; }
    runSeq(id, c.run || [], c.final);
  }
  function askDone(id, x, a) {
    set(id, items(id).filter((y) => y._k !== x._k).concat([{ k: 'event', text: x.ext + ' asked · ' + x.q + ' → ' + (a === null ? 'skipped' : a) + ' · by you' }]));
    if (a !== null && !S.still) { setState(id, 'running'); later(id, 500, () => say(id, replyForAsk(id, x, a), 'toWaiting')); }
  }
  function askSubmit(id, k) {
    const x = items(id).find((y) => y._k === k); if (!x) return;
    const bad = (err, errs) => patch(id, k, { err: err, errs: errs || {} });
    if (x.kind === 'form') {
      const vals = x.vals || {}; const errs = {};
      (x.fields || []).forEach((f) => { if (f.required && !(vals[f.name] || '').trim()) errs[f.name] = f.label + ' is required: ' + f.hint; });
      if (Object.keys(errs).length) return bad('', errs);
      return askDone(id, x, (x.fields || []).map((f) => vals[f.name] || '—').join(' · '));
    }
    if (x.kind === 'choose') { const a = x.many ? (x.sel || []).join(', ') : x.sel; return a ? askDone(id, x, a) : bad(x.many ? 'Pick at least one, or Skip.' : 'Pick one, or Skip.'); }
    const t = (x.val || '').trim();
    return t ? askDone(id, x, t.split('\n').join(' / ')) : bad('Type an answer, or Skip.');
  }
  function replyForAsk(id, x, a) {
    if (x.kind === 'confirm') return a === 'Yes' ? 'Merged fast-forward into main and deleted the branch.' : 'Leaving the branch as it is; it stays ready to merge.';
    if (id === 'node22') return 'Waiting for ' + a + ', then I open the PR. I will ping you if test-matrix fails on 22.';
    if (id === 'a11y-audit') return 'Holding the dashboard to ' + a + '. Changing the grey to `#6b7178` everywhere it is used, then rerunning axe.';
    if (id === 'idempotency-keys') return 'Linked to ' + a + '. Reading the payments routes first.';
    if (id === 'tf-modules') return 'Promotion queued: ' + a + '.';
    return 'Thanks, noted: ' + a + '.';
  }

  // a turn: what the agent does depends on what you ask, the way a real harness picks tools
  const fileFor = (id) => { const f = files(id)[0]; return f ? f.path : 'README.md'; };
  const testCmd = (id) => ({ 'infra-terraform': 'terraform validate', 'web-dashboard': 'pnpm vitest run src/pages' }[agent(id).project] || 'pnpm vitest run');
  function plan(id, text) {
    const t = text.toLowerCase(); const a = agent(id); const f = fileFor(id); const fs = files(id);
    const read = { label: 'read', cmd: f, tok: '1.1k tok', lines: (fs[0] ? fs[0].lines.length : 40) + ' lines', ms: 700 };
    if (/\b(why|what|how|explain|where|which)\b|\?$/.test(t)) return {
      reason: 'Answer from the code, not from memory: read the files the question is about and quote where the behaviour lives.',
      steps: [read, { label: 'grep', cmd: (t.match(/[a-z][\w-]{4,}/g) || ['retry'])[0] + ' src/', tok: '640 tok', lines: '4 matches', ms: 600, out: [f + ':12', f + ':31', 'test/' + (f.split('/').pop() || 'index') + ':8', 'README.md:20'] }],
      reply: 'It lives in `' + f + '`. ' + (a.id === 'stripe-retry' ? '`withRetry` wraps every outbound Stripe call: 429 and 5xx retry on a 1→16s schedule with full jitter, and a `Retry-After` header wins over the schedule.' : 'The entry point reads its config once, then each step runs in order; the tests in `test/` cover the happy path and one failure.'),
    };
    if (/\b(install|add (a )?(dep|package|lib)|upgrade|bump|deploy|push|migrate|drop|delete|rm )/.test(t)) {
      const cmd = /push/.test(t) ? 'git push -u origin ' + a.branch : /deploy/.test(t) ? 'pnpm deploy --env staging' : /migrat/.test(t) ? 'pnpm prisma migrate dev' : 'pnpm add ' + ((t.match(/(?:add|install)\s+([@\w/.-]+)/) || [])[1] || 'zod');
      return { reason: 'This changes something outside the worktree, so it needs your OK first.', steps: [read], consent: { title: a.id + ' wants to run', cmd: cmd, time: 'now',
        run: [{ label: /push/.test(t) ? 'git push' : /deploy/.test(t) ? 'deploy' : 'deps', cmd: cmd, tok: '520 tok', lines: '3 lines', ms: 1500, out: ['done in 3.1s'], event: /push/.test(t) ? 'pushed ' + a.branch + ' → origin' : '' }, { label: 'test', cmd: testCmd(id), tok: '900 tok', lines: '2 lines', ms: 1700, out: ['Tests  14 passed (14)'] }],
        final: /push/.test(t) ? 'Pushed `' + a.branch + '`. The PR can open from Changes when you are ready.' : 'Done, and the tests still pass.', deny: 'Understood, I will not run that. Tell me another way you want it done.' } };
    }
    if (/\b(test|fail|fix|bug|error|broken)\b/.test(t)) return {
      reason: 'Reproduce first: run the suite, read the failure, fix the smallest thing, run it again.',
      steps: [{ label: 'test', cmd: testCmd(id), tok: '1.3k tok', lines: '1 failed', ms: 1500, fail: true, out: ['✗ ' + f + ' > handles an empty payload', '  TypeError: Cannot read properties of undefined (reading \'id\')', 'Tests  1 failed | 13 passed (14)'] },
        read, { label: 'edit', cmd: f, tok: '700 tok', lines: '+4 −1', ms: 900, out: ['guarded the empty payload before reading event.id'] },
        { label: 'test', cmd: testCmd(id), tok: '1.2k tok', lines: '14 passed', ms: 1500, out: ['Tests  14 passed (14)'], edits: true }],
      reply: 'Found it: an empty payload reached `event.id` unguarded. Guarded it in `' + f + '`; 14/14 tests pass now.',
    };
    if (/\bcommit\b/.test(t)) return { reason: 'Stage only what this task touched; one commit, message from the diff.', steps: [{ label: 'git commit', cmd: 'git commit -am "' + a.task.toLowerCase().slice(0, 48) + '"', tok: '400 tok', lines: '1 lines', ms: 1100, commit: a.task.toLowerCase().slice(0, 48), out: ['[' + a.branch + ' 3c0f9a2] ' + a.task.toLowerCase().slice(0, 48)] }], reply: 'Committed on `' + a.branch + '`.' };
    return {
      reason: 'Small change: read the code around it, edit, then run the tests that cover it.',
      steps: [read, { label: 'edit', cmd: f, tok: '900 tok', lines: '+12 −3', ms: 1100, out: ['updated ' + f], edits: true }, { label: 'test', cmd: testCmd(id), tok: '1.1k tok', lines: '14 passed', ms: 1500, out: ['Tests  14 passed (14)'] }],
      reply: { 'stripe-retry': 'Done. The cap is in `queueConfig` now, so each endpoint can set its own; five stays the default.', 'node22': 'Done, and the engines field matches `.nvmrc`.', 'a11y-audit': 'Changed, and axe reports 0 contrast issues on the pages I touched.' }[id] || 'Done: edited `' + f + '` and the tests pass. Changes has the diff.',
    };
  }
  function send(id, text) {
    const v = (text || '').trim(); if (!v) return;
    // busy, or waiting on a permission answer: the message runs after this turn
    if (S.state[id] === 'running' || S.state[id] === 'blocked') { S.queue[id] = (S.queue[id] || []).concat([v]); notify(id, 'queue'); return; }
    push(id, { k: 'user', text: v, time: 'now' });
    setState(id, 'running');
    if (S.still) return;
    const p = plan(id, v); const t0 = Date.now();
    later(id, 900, () => {
      push(id, { k: 'reason', secs: Math.max(1, Math.round((Date.now() - t0) / 1000) + 1), text: p.reason });
      spend(id, 900);
      const end = () => (p.consent ? (push(id, Object.assign({ k: 'consent' }, p.consent)), setState(id, 'blocked')) : say(id, p.reply, 'toWaiting'));
      runSteps(id, p.steps, end);
    });
  }
  function runSteps(id, steps, done, i) {
    i = i || 0; if (i >= steps.length) { later(id, 300, done); return; }
    const r = steps[i];
    const k = push(id, { k: 'tool', label: r.label, cmd: r.cmd, tok: '…', lines: 'running', state: 'running', out: null });
    later(id, r.ms || 1000, () => {
      patch(id, k, { state: r.fail ? 'error' : 'ok', tok: r.tok, lines: r.lines, out: r.out || null });
      spend(id, num(r.tok) || 400);
      if (r.commit) notify(id, 'commit:' + r.commit);
      if (r.edits) push(id, { k: 'edits' });
      runSteps(id, steps, done, i + 1);
    });
  }
  function nextQueued(id) {
    const q = S.queue[id] || []; if (!q.length) return;
    S.queue[id] = q.slice(1); notify(id, 'queue');
    later(id, 500, () => send(id, q[0]));
  }
  function stop(id) {
    cancel(id);
    set(id, items(id).map((x) => {
      if (x.streaming) return Object.assign({}, x, { streaming: false, text: x.text.slice(0, x.shown) + ' …', after: null });
      if (x.k === 'tool' && x.state === 'running') return Object.assign({}, x, { state: 'error', lines: 'stopped' });
      return x;
    }).concat([{ k: 'event', text: 'stopped by you · the turn ended, the session stays' }]));
    setState(id, 'waiting');
  }
  function setModel(id, harness, model) {
    const a = agent(id); if (!a) return;
    const was = HARNESS[a.prov].name + ' · ' + a.model;
    a.prov = harness; a.model = model;
    push(id, { k: 'event', text: 'model ' + was + ' → ' + HARNESS[harness].name + ' · ' + model + ' · from the next turn' });
    notify(id, 'agent');
  }
  function command(id, line) {
    const [name] = line.trim().split(/\s+/); const a = agent(id);
    if (name === '/compact') { const before = a.tok; a.ctx = '9%'; push(id, { k: 'event', text: 'history summarized · ' + before + ' → 9k tok · ctx 9%' }); notify(id, 'agent'); return true; }
    if (name === '/cost') { push(id, { k: 'event', text: 'this session · ' + a.tok + ' tok · ' + a.cost + ' · ctx ' + a.ctx + ' · ' + HARNESS[a.prov].name + ' · ' + a.model }); return true; }
    if (name === '/clear') { set(id, [{ k: 'meta' }, { k: 'event', text: 'conversation cleared · same model, no history' }]); a.ctx = '3%'; notify(id, 'agent'); return true; }
    if (name === '/help') { push(id, { k: 'event', text: '/model switch model · /compact summarize · /cost usage · /review open changes · /clear new conversation · @ add a file · ↵ send · ⇧↵ newline · Esc stop' }); return true; }
    return false;
  }

  const OrrSessions = window.OrrSessions = {
    HARNESS: HARNESS, PROVIDERS: PROVIDERS, provOf: provOf,
    agents: () => S.agents, agent: agent, items: items, set: (id, arr) => set(id, arr), push: push, patch: patch,
    state: (id) => S.state[id], states: () => S.state, setState: setState,
    queue: (id) => S.queue[id] || [], unqueue: (id, i) => { S.queue[id] = (S.queue[id] || []).filter((_, j) => j !== i); notify(id, 'queue'); },
    draft: (id) => S.drafts[id] || '', setDraft: (id, v) => { S.drafts[id] = v; },
    files: files, diff: diff, fileSrc: () => FILE_SRC,
    say: say, send: send, stop: stop, answer: answer, askSubmit: askSubmit, askDone: (id, k, a) => { const x = items(id).find((y) => y._k === k); if (x) askDone(id, x, a); },
    runSeq: runSeq, setModel: setModel, command: command, spend: spend,
    restream: (id, k) => { if (S.still) return; patch(id, k, { streaming: true, shown: 0, time: 'now', after: 'toWaiting' }); setState(id, 'running'); ensureTick(); },
    addAgent: (a, tx) => { if (agent(a.id)) return; S.agents.push(Object.assign({ effort: 'medium', repo: 'kouji-dev/' + a.project, branch: 'agent/' + a.id, tok: '0', cost: '$0.00', ctx: '1%' }, a)); S.tx[a.id] = []; set(a.id, tx || [{ k: 'meta' }], true); S.state[a.id] = 'idle'; notify(a.id, 'agent'); },
    configure: (o) => { if (o && o.still) { S.still = true; Object.keys(S.tx).forEach((id) => { S.tx[id] = S.tx[id].map((x) => (x.streaming ? Object.assign({}, x, { streaming: false, shown: x.text.length }) : x)); }); } },
    isStill: () => S.still,
    subscribe: (fn) => { S.subs.push(fn); return () => { S.subs = S.subs.filter((x) => x !== fn); }; },
  };
  setTimeout(ensureTick, 0);

  // ───────────────────────── <orr-session> ─────────────────────────
  const CSS = `
:host{display:flex;flex-direction:column;min-height:0;min-width:0;position:relative;font-family:var(--font-ui);color:var(--ink)}
*{box-sizing:border-box}
button{font:inherit;color:inherit}
.thread{flex:1 1 auto;min-height:0;overflow-y:auto;overflow-x:hidden;padding:10px 16px 14px;scroll-behavior:auto}
.col{max-width:768px;margin:0 auto;display:flex;flex-direction:column;gap:6px}
.mono{font-family:var(--font-mono)}
.meta{font:12px/18px var(--font-mono);color:var(--ink-4);padding:2px 0 6px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.msg{display:flex;flex-direction:column;gap:4px;margin-top:4px}
.who{display:flex;align-items:center;gap:7px;height:18px;font:12px var(--font-mono);color:var(--ink-4)}
.you{padding:0 5px;height:16px;line-height:16px;border-radius:4px;background:color-mix(in oklch,var(--accent),transparent 78%);color:var(--accent-ink);font-size:11px}
.gl{width:14px;height:14px;display:grid;place-items:center;border-radius:4px;font-size:8.7px;line-height:1;border:1px solid}
.acts{margin-left:auto;display:flex;gap:2px;opacity:0;transition:opacity var(--dur-fast,120ms)}
.msg:hover .acts,.msg:focus-within .acts{opacity:1}
.ib{width:24px;height:22px;display:grid;place-items:center;border:0;border-radius:5px;background:transparent;color:var(--ink-3);cursor:pointer;padding:0}
.ib:hover{background:var(--panel-3);color:var(--ink)}
.ib:focus-visible,.chip:focus-visible,.row:focus-visible,.fold:focus-visible,.opt:focus-visible{outline:none;box-shadow:var(--ui-ring)}
.box{padding:9px 12px;border:1px solid var(--hair-2);border-radius:8px;background:var(--panel);font-size:14px;line-height:1.55;color:var(--ink);overflow-wrap:anywhere}
.msg.user .box{background:var(--panel-2)}
.box code,.q code{font:12.5px var(--font-mono);padding:1px 5px;border-radius:4px;background:var(--panel-3);border:1px solid var(--hair)}
.caret{display:inline-block;width:7px;height:15px;margin-left:2px;vertical-align:-2px;background:var(--accent-ink);animation:blink 1s steps(1) infinite}
@keyframes blink{50%{opacity:0}}
@keyframes pulse{0%,100%{opacity:1}50%{opacity:.35}}
@keyframes spin{to{transform:rotate(360deg)}}
.ev{display:flex;align-items:flex-start;gap:7px;font:12px/18px var(--font-mono);color:var(--ink-3);padding:1px 0}
.ev .i{color:var(--ink-4);flex:none}
.ev.add{color:var(--sem-add)}.ev.del{color:var(--sem-del)}
.fold{display:inline-flex;align-items:center;gap:6px;border:0;background:transparent;padding:2px 0;font:12px var(--font-mono);color:var(--ink-3);cursor:pointer;width:max-content;border-radius:4px}
.fold:hover{color:var(--ink)}
.fold .s{color:var(--accent-ink)}
.rbody{margin:2px 0 4px 6px;padding:2px 0 2px 12px;border-left:1px solid var(--hair-2);font-size:13px;line-height:1.55;color:var(--ink-3);font-style:italic}
.tool{display:flex;flex-direction:column}
.row{display:flex;align-items:center;gap:7px;min-width:0;border:0;background:transparent;padding:2px 4px;margin:0 -4px;border-radius:5px;text-align:left;cursor:pointer;font-size:13px;color:var(--ink-2)}
.row:hover{background:var(--panel-2)}
.row .d{width:6px;height:6px;border-radius:50%;flex:none;background:var(--ink-3)}
.row .d.running{background:var(--sem-live);animation:pulse 1.4s ease-in-out infinite}
.row .d.error{background:var(--sem-del)}
.row .lb{flex:none;color:var(--ink-2)}
.row .cmd{font:12.5px var(--font-mono);color:var(--ink-3);min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.row .mt{flex:none;font:12px var(--font-mono);color:var(--ink-4)}
.row .mt.err{color:var(--sem-del)}
.row .ch{flex:none;color:var(--ink-4);transition:transform var(--dur-fast,120ms)}
.row[aria-expanded="true"] .ch{transform:rotate(180deg)}
.ext{margin-left:16px}
.out{margin:2px 0 4px 13px;padding:6px 10px;border-radius:6px;background:var(--panel-2);border:1px solid var(--hair);font:12px/18px var(--font-mono);color:var(--ink-2);white-space:pre-wrap;overflow-wrap:anywhere}
.out .e{color:var(--sem-del)}.out .o{color:var(--sem-add)}
.out .u{color:var(--ink-4)}
.card{border:1px solid var(--hair-2);border-radius:8px;background:var(--panel);overflow:hidden;margin:2px 0}
.card .hd{display:flex;align-items:center;gap:8px;padding:8px 12px;font-size:13px;color:var(--ink)}
.card .hd .t{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.card .hd .r{margin-left:auto;font:12px var(--font-mono);color:var(--ink-4);flex:none}
.card .bd{padding:0 12px 10px;display:flex;flex-direction:column;gap:8px}
.lnk{border:0;background:transparent;color:var(--ink-3);font-size:12px;cursor:pointer;padding:2px 4px;border-radius:4px}
.lnk:hover{color:var(--accent-ink)}
.add{color:var(--sem-add)}.del{color:var(--sem-del)}
.chips{display:flex;flex-wrap:wrap;gap:6px}
.fchip{display:inline-flex;align-items:center;gap:6px;height:24px;padding:0 8px;border:1px solid var(--hair-2);border-radius:5px;background:var(--panel-2);font:12px var(--font-mono);color:var(--ink);cursor:pointer}
.fchip:hover{border-color:var(--ink-4)}
.consent{border-color:color-mix(in oklch,var(--sem-attn),transparent 50%)}
.consent .hd svg{color:var(--sem-attn)}
.cmdbox{font:12.5px var(--font-mono);color:var(--ink);padding:8px 10px;border-radius:6px;background:var(--panel-2);border:1px solid var(--hair);overflow-wrap:anywhere}
.btns{display:flex;flex-wrap:wrap;align-items:center;gap:6px}
.btns .hint{margin-left:auto;font:12px var(--font-mono);color:var(--ink-4)}
.o-btn .o-kbd{margin-left:6px}
.ask{border-color:color-mix(in oklch,var(--accent),transparent 55%)}
.ask .hd svg{color:var(--accent-ink)}
.q{font-size:14px;line-height:1.5;color:var(--ink)}
.det{font-size:12.5px;color:var(--ink-3)}
.opts{display:flex;flex-wrap:wrap;gap:6px}
.opt{display:inline-flex;align-items:center;gap:6px;height:28px;padding:0 10px;border:1px solid var(--hair-2);border-radius:6px;background:transparent;font-size:13px;color:var(--ink-2);cursor:pointer}
.opt[aria-pressed="true"]{border-color:var(--accent);background:color-mix(in oklch,var(--accent),transparent 86%);color:var(--ink)}
.opt .sub{font-size:11px;color:var(--ink-4)}
.fld{display:flex;flex-direction:column;gap:4px}
.fld label{font-size:12px;color:var(--ink-3)}
.err{font-size:12px;color:var(--sem-del)}
.inp{width:100%;height:30px;padding:0 10px;border:1px solid var(--hair-2);border-radius:6px;background:var(--panel-2);color:var(--ink);font:13px var(--font-ui);outline:none}
textarea.inp{height:auto;min-height:60px;padding:6px 10px;resize:vertical;line-height:1.5}
.inp:focus{border-color:var(--ui-focus,var(--accent));box-shadow:var(--ui-ring)}
.inp.bad{border-color:var(--sem-del)}
.grid2{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
.working{display:flex;align-items:center;gap:8px;font:12px var(--font-mono);color:var(--ink-3);padding:4px 0}
.spin{width:12px;height:12px;border-radius:50%;border:1.5px solid var(--hair-2);border-top-color:var(--sem-live);animation:spin .8s linear infinite}
.empty{display:flex;flex-direction:column;gap:8px;padding:18px 0}
.empty h3{margin:0;font:600 15px var(--font-ui);color:var(--ink)}
.sugg{display:flex;align-items:center;gap:10px;padding:9px 12px;border:1px solid var(--hair-2);border-radius:8px;background:var(--panel);text-align:left;cursor:pointer;font-size:13.5px;color:var(--ink-2)}
.sugg:hover{border-color:var(--ink-4);color:var(--ink)}
.sugg .n{font:12px var(--font-mono);color:var(--ink-4)}
.queue{display:flex;flex-wrap:wrap;gap:6px;padding:0 16px 6px;max-width:800px;margin:0 auto;width:100%}
.queue:empty{display:none}
.qchip{display:inline-flex;align-items:center;gap:6px;max-width:100%;height:24px;padding:0 4px 0 8px;border:1px dashed var(--hair-2);border-radius:5px;font-size:12px;color:var(--ink-3)}
.qchip span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.dock{display:block}
.cwrap{padding:8px 16px 12px;border-top:1px solid var(--hair)}
.cmp{position:relative;max-width:768px;margin:0 auto;border:1px solid var(--hair-2);border-radius:10px;background:var(--panel);transition:border-color var(--dur-fast,120ms)}
.cmp:focus-within{border-color:var(--accent);box-shadow:var(--ui-ring)}
.cmp.busy{border-color:var(--live-line,var(--sem-live))}
.cmp.ro{opacity:.7}
.ta{display:block;width:100%;min-height:42px;max-height:220px;resize:none;border:0;outline:none;background:transparent;color:var(--ink);padding:10px 12px 4px;font:13px/1.5 var(--font-mono)}
.ta::placeholder{color:var(--ink-4)}
.bar{display:flex;align-items:center;gap:6px;padding:4px 8px 8px}
.chip{display:inline-flex;align-items:center;gap:6px;height:24px;padding:0 8px;border:1px solid var(--hair-2);border-radius:6px;background:var(--panel-2);font-size:12.5px;color:var(--ink-2);cursor:pointer;white-space:nowrap}
.chip:hover,.chip[aria-expanded="true"]{color:var(--ink);border-color:var(--ink-4)}
.chip .m{font-family:var(--font-mono)}
.use{font:11.5px var(--font-mono);color:var(--ink-4);padding:0 6px;height:22px;display:inline-flex;align-items:center;border:1px solid var(--hair);border-radius:5px;white-space:nowrap}
.sp{flex:1}
.send{min-width:72px}
.pop{position:absolute;left:8px;bottom:calc(100% + 6px);z-index:20;min-width:280px;max-width:min(440px,calc(100% - 16px));max-height:340px;overflow:auto;padding:4px;border:1px solid var(--hair-2);border-radius:8px;background:var(--panel);box-shadow:0 12px 32px rgba(0,0,0,.35)}
.pop[hidden]{display:none}
.pop .gh{padding:6px 8px 3px;font-size:10.5px;letter-spacing:.08em;text-transform:uppercase;color:var(--ink-4);display:flex;gap:8px}
.pop .gh span{margin-left:auto;text-transform:none;letter-spacing:0}
.mi{display:flex;align-items:center;gap:8px;width:100%;min-height:28px;padding:4px 8px;border:0;border-radius:5px;background:transparent;text-align:left;cursor:pointer;font-size:13px;color:var(--ink-2)}
.mi:hover,.mi[aria-selected="true"]{background:var(--panel-3);color:var(--ink)}
.mi .k{font-family:var(--font-mono)}
.mi .sub{margin-left:auto;font-size:11.5px;color:var(--ink-4);white-space:nowrap}
.mi .ck{width:14px;color:var(--accent-ink);flex:none}
.mi[disabled]{opacity:.45;cursor:default}
.seg{display:flex;gap:2px;padding:4px 8px 6px}
.seg button{flex:1;height:24px;border:1px solid var(--hair-2);border-radius:5px;background:transparent;font-size:12px;color:var(--ink-3);cursor:pointer}
.seg button[aria-pressed="true"]{border-color:var(--accent);color:var(--ink);background:color-mix(in oklch,var(--accent),transparent 86%)}
.hr{height:1px;background:var(--hair);margin:4px 0}
@media (prefers-reduced-motion: reduce){.caret,.spin,.row .d.running{animation:none}}
`;
  const ICO = (n, s) => svgIcon(n, s || 'sm');
  const md = (t) => esc(t).replace(/`([^`]+)`/g, '<code>$1</code>');
  const harnessChip = (h) => '<span class="gl" style="color:' + h.ink + ';border-color:color-mix(in oklch,' + h.ink + ',transparent 64%);background:color-mix(in oklch,' + h.ink + ',transparent 84%)">' + (h.logo ? '<orr-logo size="12"></orr-logo>' : h.glyph) + '</span>';
  const CMDS = [['/extensions', 'browse, install and manage extensions'], ['/model', 'switch the model or the harness'], ['/compact', 'summarize the history to free context'], ['/cost', 'tokens and cost for this session'], ['/review', 'open the changes'], ['/clear', 'a fresh conversation, same model'], ['/help', 'what you can type']];

  def('orr-session', class extends OrrElement {
    static attrs = ['sid', 'still', 'readonly', 'ro-text'];
    static css = CSS;
    attrChanged(n) {
      if (n === 'sid') { this.saveDraft(); this.cache = {}; this.menu = null; this.stick = true; if (this.$('.col')) { this.$('.col').innerHTML = ''; this.paint(); this.loadDraft(); } return true; }
      if (n === 'still') return true;
      if (this.$('.cmp')) { this.paint(); return true; }
      return false;
    }
    get sid() { return this.a('sid', 'stripe-retry'); }
    mounted() {
      this.unsub = OrrSessions.subscribe((e) => { if (e.id === this.sid) this.schedule(); });
    }
    unmounted() { if (this.unsub) this.unsub(); this.unsub = null; }
    schedule() { if (this.raf) return; this.raf = requestAnimationFrame(() => { this.raf = 0; this.paint(); }); }
    render() {
      this.cache = {}; this.stick = true;
      this.html('<div class="thread" part="thread"><div class="col" role="log" aria-live="polite" aria-relevant="additions"></div></div>' +
        '<slot name="dock" class="dock"></slot><div class="queue" aria-label="Queued messages"></div>' +
        '<div class="cwrap"><div class="cmp"><div class="pop" hidden role="listbox"></div>' +
        '<textarea class="ta" rows="1" aria-label="Message"></textarea><div class="bar"></div></div></div>');
      const th = this.$('.thread'), ta = this.$('.ta');
      th.addEventListener('scroll', () => { this.stick = th.scrollHeight - th.scrollTop - th.clientHeight < 48; });
      // the dock or the composer can grow after a paint: a thread that followed the end keeps following it
      try { this._ro = new ResizeObserver(() => { if (this.stick) th.scrollTop = th.scrollHeight; }); this._ro.observe(th); this._ro.observe(this.$('.col')); } catch (e) {}
      th.addEventListener('click', (e) => this.onThreadClick(e));
      th.addEventListener('input', (e) => this.onThreadInput(e));
      th.addEventListener('keydown', (e) => this.onThreadKey(e));
      ta.addEventListener('input', () => { this.grow(); OrrSessions.setDraft(this.sid, ta.value); this.updatePop(); this.paintBar(); });
      ta.addEventListener('keydown', (e) => this.onKey(e));
      ta.addEventListener('blur', () => setTimeout(() => { if (!this.shadowRoot.activeElement || !this.$('.pop').contains(this.shadowRoot.activeElement)) { if (this.menu && this.menu.auto) this.closePop(); } }, 120));
      this.$('.bar').addEventListener('click', (e) => this.onBar(e));
      this.$('.pop').addEventListener('mousedown', (e) => e.preventDefault());
      this.$('.pop').addEventListener('click', (e) => this.onPop(e));
      this.$('.queue').addEventListener('click', (e) => { const b = e.target.closest('[data-unq]'); if (b) OrrSessions.unqueue(this.sid, +b.dataset.unq); });
      this.addEventListener('keydown', (e) => { if (e.key === 'Escape' && this.menu) { e.preventDefault(); this.closePop(); this.$('.ta').focus(); } });
      this.loadDraft();
      this.paint();
    }
    saveDraft() { const t = this.$('.ta'); if (t) OrrSessions.setDraft(this.sid, t.value); }
    loadDraft() { const t = this.$('.ta'); if (t) { t.value = OrrSessions.draft(this.sid); this.grow(); } }
    grow() { const t = this.$('.ta'); t.style.height = 'auto'; t.style.height = Math.min(t.scrollHeight, 220) + 'px'; }

    // ── thread ──
    paint() {
      const col = this.$('.col'); if (!col) return;
      const id = this.sid; const a = OrrSessions.agent(id); if (!a) { col.innerHTML = '<div class="ev">no session ' + esc(id) + '</div>'; return; }
      const tx = OrrSessions.items(id); const st = OrrSessions.state(id);
      const th = this.$('.thread'); const stick = this.stick;
      const parts = tx.map((x) => [x._k, this.item(x, a)]);
      const streaming = tx.some((x) => x.streaming); const runTool = tx.filter((x) => x.k === 'tool' && x.state === 'running').pop();
      if (st === 'running' && !streaming && !tx.some((x) => x.k === 'consent')) parts.push(['_work', '<div class="working"><span class="spin" aria-hidden="true"></span>' + esc(runTool ? runTool.label + ' · ' + runTool.cmd : 'thinking') + '</div>']);
      if (tx.every((x) => x.k === 'meta') && !this.has('readonly')) parts.push(['_empty', this.emptyHtml(a)]);
      // keyed patch: only changed items are rebuilt, so inputs inside cards keep focus and scroll stays put
      const have = new Map(); Array.from(col.children).forEach((n) => have.set(n.dataset.k, n));
      let prev = null;
      parts.forEach(([k, html]) => {
        let n = have.get(k);
        if (!n || this.cache[k] !== html) {
          const tmp = document.createElement('div'); tmp.dataset.k = k; tmp.innerHTML = html;
          if (n) {
            const f = this.shadowRoot.activeElement; const inside = f && n.contains(f);
            const sel = inside && f.dataset ? (f.dataset.val ? '[data-val="' + f.dataset.val + '"]' : f.dataset.fval ? '[data-fval="' + f.dataset.fval + '"][data-f="' + f.dataset.f + '"]' : '') : '';
            const pos = inside && f.selectionStart != null ? f.selectionStart : null;
            n.replaceWith(tmp); n = tmp;
            if (sel) { const g = n.querySelector(sel); if (g) { g.focus(); if (pos != null) try { g.setSelectionRange(pos, pos); } catch (er) {} } }
          } else n = tmp;
          this.cache[k] = html;
        }
        have.delete(k);
        const want = prev ? prev.nextSibling : col.firstChild;
        if (want !== n) col.insertBefore(n, want);
        prev = n;
      });
      have.forEach((n, k) => { n.remove(); delete this.cache[k]; });
      if (stick) th.scrollTop = th.scrollHeight;
      const q = OrrSessions.queue(id);
      this.$('.queue').innerHTML = q.map((t, i) => '<span class="qchip" title="Runs after this turn">' + ICO('clock', 'xs') + '<span>' + esc(t) + '</span><button class="ib" data-unq="' + i + '" aria-label="Remove from the queue">' + ICO('x', 'xs') + '</button></span>').join('');
      this.paintBar();
    }
    emptyHtml(a) {
      const S = ['Pick up the work on ' + a.branch + ': what is left to do?', 'Explain how ' + (OrrSessions.files(a.id)[0] || { path: 'this project' }).path + ' works', 'Run the tests and fix what fails'];
      return '<div class="empty"><h3>' + esc(a.task) + '</h3>' + S.map((s, i) => '<button class="sugg" data-sugg="' + esc(s) + '"><span class="n">' + (i + 1) + '</span>' + esc(s) + '</button>').join('') + '</div>';
    }
    item(x, a) {
      const H = OrrSessions.HARNESS[a.prov] || OrrSessions.HARNESS.claude;
      if (x.k === 'meta') return '<div class="meta">── session: ' + esc(a.wt + ' · ' + a.branch + ' · ' + H.name + ' · ' + a.model) + ' ──</div>';
      if (x.k === 'user') return '<div class="msg user"><div class="who"><span class="you">you</span><span>' + esc(x.time) + '</span><span class="acts"><button class="ib" data-act="edit" data-k="' + x._k + '" title="Edit and resend">' + ICO('edit', 'xs') + '</button><button class="ib" data-act="copy" data-k="' + x._k + '" title="Copy">' + ICO('copy', 'xs') + '</button></span></div><div class="box">' + md(x.text) + '</div></div>';
      if (x.k === 'agent') {
        const txt = x.streaming ? x.text.slice(0, x.shown || 0) : x.text;
        return '<div class="msg agent"><div class="who">' + harnessChip(H) + '<span>' + esc(x.time) + '</span><span class="acts"><button class="ib" data-act="copy" data-k="' + x._k + '" title="Copy">' + ICO('copy', 'xs') + '</button><button class="ib" data-act="retry" data-k="' + x._k + '" title="Retry this answer">' + ICO('refresh', 'xs') + '</button></span></div><div class="box">' + md(txt) + (x.streaming ? '<span class="caret" aria-hidden="true"></span>' : '') + '</div></div>';
      }
      if (x.k === 'reason') return '<div><button class="fold" data-tog="' + x._k + '" aria-expanded="' + !!x.open + '"><span class="s">✻</span>Thought for ' + esc(x.secs) + 's ' + (x.open ? '▾' : '▸') + '</button>' + (x.open ? '<div class="rbody">' + md(x.text) + '</div>' : '') + '</div>';
      if (x.k === 'event') return '<div class="ev ' + (x.tone || '') + '"><span class="i">⟡</span><span>' + esc(x.text) + '</span></div>';
      if (x.k === 'tool') {
        const has = !!(x.out && x.out.length);
        return '<div class="tool"><button class="row" data-tog="' + x._k + '" aria-expanded="' + (!!x.open && has) + '"' + (has ? '' : ' aria-disabled="true"') + '><span class="d ' + esc(x.state) + '"></span><span class="lb">' + esc(x.label) + '</span><span class="cmd">' + esc(x.cmd) + '</span><span class="mt' + (x.state === 'error' ? ' err' : '') + '">' + esc([x.tok, x.lines].filter(Boolean).join(' · ')) + '</span>' + (has ? '<span class="ch">' + ICO('chevron-down', 'xs') + '</span>' : '') + '</button>' +
          (x.open && has ? '<div class="out">' + x.out.map((l) => '<div class="' + (/^✗|Error|failed/.test(l) ? 'e' : /^✓|passed/.test(l) ? 'o' : '') + '">' + esc(l) + '</div>').join('') + '</div>' : '') + '</div>';
      }
      if (x.k === 'ext') {
        const open = x.state !== 'done' || !!x.open;
        return '<div class="tool ext"><button class="row" data-tog="' + x._k + '" aria-expanded="' + open + '"><span class="d ' + (x.state === 'error' ? 'error' : x.state === 'running' ? 'running' : '') + '"></span><span class="lb">' + esc(x.ext) + ' · model</span><span class="cmd">' + esc(x.prompt) + '</span><span class="mt' + (x.state === 'error' ? ' err' : '') + '">' + esc((x.tok || '') + ' · ' + ({ running: 'running', done: 'done', error: 'failed' }[x.state])) + '</span><span class="ch">' + ICO('chevron-down', 'xs') + '</span></button>' +
          (open ? '<div class="out"><div class="' + (x.state === 'error' ? 'e' : '') + '">' + esc(x.state === 'error' ? x.error : x.answer) + (x.state === 'running' ? ' …' : '') + '</div>' + (x.state === 'done' && x.usage ? '<div class="u">' + esc(x.usage) + '</div>' : '') + '</div>' : '') + '</div>';
      }
      if (x.k === 'edits') {
        const fs = OrrSessions.files(a.id); const add = fs.reduce((n, f) => n + f.add, 0), del = fs.reduce((n, f) => n + f.del, 0);
        if (!fs.length) return '<div class="ev"><span class="i">⟡</span><span>no file changes yet</span></div>';
        return '<div class="card"><div class="hd">' + ICO('git-commit', 'sm') + '<span class="t">edited ' + fs.length + (fs.length === 1 ? ' file' : ' files') + '</span><span class="mono add">+' + add + '</span><span class="mono del">−' + del + '</span><span class="r"><button class="lnk" data-open="">open changes →</button></span></div>' +
          '<div class="bd"><div class="chips">' + fs.slice(0, 4).map((f) => '<button class="fchip" data-open="' + esc(f.path) + '" title="' + esc(f.path) + '">' + esc(f.name) + ' <span class="add">+' + f.add + '</span>' + (f.del ? '<span class="del">−' + f.del + '</span>' : '') + '</button>').join('') + (fs.length > 4 ? '<button class="fchip" data-open="">show all ' + fs.length + '</button>' : '') + '</div></div></div>';
      }
      if (x.k === 'consent') {
        return '<section class="card consent" aria-label="Permission request"><div class="hd">' + ICO('zap', 'sm') + '<span class="t">' + esc(x.title) + '</span><span class="r">' + esc(x.time || 'now') + '</span></div><div class="bd"><div class="cmdbox">$ ' + esc(x.cmd) + '</div>' +
          '<div class="btns"><button class="o-btn o-btn--sm" data-ans="once">Allow once<span class="o-kbd"><kbd class="o-kbd__key">Y</kbd></span></button><button class="o-btn o-btn--outline o-btn--sm" data-ans="always">Always<span class="o-kbd"><kbd class="o-kbd__key">A</kbd></span></button><button class="o-btn o-btn--ghost o-btn--sm" data-ans="deny">Deny<span class="o-kbd"><kbd class="o-kbd__key">N</kbd></span></button></div></div></section>';
      }
      if (x.k === 'ask') return this.askHtml(x);
      return '';
    }
    askHtml(x) {
      const k = x._k; let body = '';
      if (x.kind === 'choose') {
        const sel = x.sel || (x.many ? [] : '');
        body += '<div class="opts" role="' + (x.many ? 'group' : 'radiogroup') + '">' + (x.choices || []).map((c) => { const on = x.many ? sel.indexOf(c) >= 0 : sel === c; return '<button class="opt" data-pick="' + esc(c) + '" data-ak="' + k + '" aria-pressed="' + on + '">' + (x.many ? (on ? '☑' : '☐') + ' ' : '') + esc(c) + (c === x.dflt ? '<span class="sub">default</span>' : '') + '</button>'; }).join('') + '</div>';
      } else if (x.kind === 'text') {
        body += x.multiline ? '<textarea class="inp' + (x.err ? ' bad' : '') + '" data-val="' + k + '" placeholder="' + esc(x.placeholder || '') + '">' + esc(x.val || '') + '</textarea>' : '<input class="inp' + (x.err ? ' bad' : '') + '" data-val="' + k + '" placeholder="' + esc(x.placeholder || '') + '" value="' + esc(x.val || '') + '">';
      } else if (x.kind === 'form') {
        body += '<div class="grid2">' + (x.fields || []).map((f) => { const e = (x.errs || {})[f.name]; return '<div class="fld"><label>' + esc(f.label + (f.required ? ' *' : '')) + '</label><input class="inp' + (e ? ' bad' : '') + '" data-fval="' + k + '" data-f="' + esc(f.name) + '" placeholder="' + esc(f.placeholder || '') + '" value="' + esc((x.vals || {})[f.name] || '') + '">' + (e ? '<div class="err">' + esc(e) + '</div>' : '') + '</div>'; }).join('') + '</div>';
      }
      if (x.err) body += '<div class="err">' + esc(x.err) + '</div>';
      const btns = x.kind === 'confirm'
        ? '<button class="o-btn o-btn--sm" data-yes="' + k + '">Yes<span class="o-kbd"><kbd class="o-kbd__key">Y</kbd></span></button><button class="o-btn o-btn--outline o-btn--sm" data-no="' + k + '">No<span class="o-kbd"><kbd class="o-kbd__key">N</kbd></span></button>'
        : '<button class="o-btn o-btn--sm" data-submit="' + k + '">' + (x.kind === 'form' ? 'Submit' : 'Answer') + '</button><button class="o-btn o-btn--ghost o-btn--sm" data-skip="' + k + '">Skip</button>' + (x.kind === 'text' && x.multiline ? '<span class="hint">↵ answers · ⇧↵ new line</span>' : '');
      return '<section class="card ask" aria-label="' + esc(x.ext) + ' asks"><div class="hd">' + ICO('help', 'sm') + '<span class="t">' + esc(x.ext) + ' asks</span><span class="r">' + esc(x.time || 'now') + '</span></div><div class="bd"><div class="q">' + md(x.q) + '</div>' + (x.detail ? '<div class="det">' + esc(x.detail) + '</div>' : '') + body + '<div class="btns">' + btns + '</div></div></section>';
    }
    onThreadClick(e) {
      const id = this.sid; const t = e.target.closest('button'); if (!t) return;
      const d = t.dataset;
      if (d.tog) { const x = OrrSessions.items(id).find((y) => y._k === d.tog); if (x && (x.k !== 'tool' || (x.out && x.out.length))) OrrSessions.patch(id, d.tog, { open: !(x.k === 'ext' ? (x.state !== 'done' || x.open) : x.open) }); return; }
      if (d.open !== undefined) { emit(this, 'orr-open-changes', { sid: id, path: d.open || '' }); return; }
      if (d.ans) { OrrSessions.answer(id, d.ans); return; }
      if (d.sugg) { this.$('.ta').value = d.sugg; this.grow(); this.$('.ta').focus(); this.paintBar(); return; }
      if (d.pick) { const x = OrrSessions.items(id).find((y) => y._k === d.ak); if (!x) return; const sel = x.sel || (x.many ? [] : ''); OrrSessions.patch(id, x._k, { err: '', sel: x.many ? (sel.indexOf(d.pick) >= 0 ? sel.filter((q) => q !== d.pick) : sel.concat([d.pick])) : d.pick }); return; }
      if (d.submit) { OrrSessions.askSubmit(id, d.submit); return; }
      if (d.skip) { OrrSessions.askDone(id, d.skip, null); return; }
      if (d.yes) { OrrSessions.askDone(id, d.yes, 'Yes'); return; }
      if (d.no) { OrrSessions.askDone(id, d.no, 'No'); return; }
      if (d.act) {
        const x = OrrSessions.items(id).find((y) => y._k === d.k); if (!x) return;
        if (d.act === 'copy') { try { navigator.clipboard.writeText(x.text); } catch (er) {} t.innerHTML = ICO('check', 'xs'); setTimeout(() => { t.innerHTML = ICO('copy', 'xs'); }, 1200); }
        if (d.act === 'edit') { this.$('.ta').value = x.text; this.grow(); this.$('.ta').focus(); this.paintBar(); }
        if (d.act === 'retry' && OrrSessions.state(id) !== 'running') OrrSessions.restream(id, x._k);
      }
    }
    onThreadInput(e) {
      const id = this.sid; const t = e.target; const d = t.dataset;
      if (d.val) { const x = OrrSessions.items(id).find((y) => y._k === d.val); if (x) { x.val = t.value; if (x.err) { x.err = ''; t.classList.remove('bad'); } } }
      if (d.fval) { const x = OrrSessions.items(id).find((y) => y._k === d.fval); if (x) { x.vals = Object.assign({}, x.vals); x.vals[d.f] = t.value; } }
    }
    onThreadKey(e) {
      const t = e.target; const id = this.sid;
      if (t.dataset && t.dataset.val && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); OrrSessions.askSubmit(id, t.dataset.val); return; }
      if (t.dataset && t.dataset.fval && e.key === 'Enter') { e.preventDefault(); OrrSessions.askSubmit(id, t.dataset.fval); return; }
      if (/^(INPUT|TEXTAREA)$/.test(t.tagName) || e.ctrlKey || e.metaKey || e.altKey) return;
      const k = e.key.toLowerCase(); const tx = OrrSessions.items(id);
      if (tx.some((x) => x.k === 'consent') && ['y', 'a', 'n'].indexOf(k) >= 0) { e.preventDefault(); OrrSessions.answer(id, { y: 'once', a: 'always', n: 'deny' }[k]); return; }
      const cf = tx.find((x) => x.k === 'ask' && x.kind === 'confirm');
      if (cf && (k === 'y' || k === 'n')) { e.preventDefault(); OrrSessions.askDone(id, cf._k, k === 'y' ? 'Yes' : 'No'); }
    }

    // ── composer ──
    paintBar() {
      const bar = this.$('.bar'); if (!bar) return;
      const id = this.sid; const a = OrrSessions.agent(id); if (!a) return;
      const H = OrrSessions.HARNESS[a.prov] || OrrSessions.HARNESS.claude; const busy = OrrSessions.state(id) === 'running'; const ro = this.has('readonly');
      const ta = this.$('.ta'); const has = !!ta.value.trim();
      ta.disabled = ro; ta.placeholder = ro ? this.a('ro-text', 'read-only') : 'Message ' + id + ' · @ file · / command · ↵ send · ⇧↵ newline';
      this.$('.cmp').classList.toggle('busy', busy); this.$('.cmp').classList.toggle('ro', ro);
      const html = '<button class="ib" data-bar="attach" title="Attach a file · @ also works" aria-label="Attach"' + (ro ? ' disabled' : '') + '>' + ICO('paperclip', 'sm') + '</button>' +
        '<button class="chip" data-bar="harness" aria-haspopup="listbox" aria-expanded="' + (this.menu && this.menu.kind === 'harness') + '" title="Harness · the agent loop that runs this session"' + (ro ? ' disabled' : '') + '>' + harnessChip(H) + esc(H.name) + ICO('chevron-down', 'xs') + '</button>' +
        '<button class="chip" data-bar="model" aria-haspopup="listbox" aria-expanded="' + (this.menu && this.menu.kind === 'model') + '" title="Model · ' + esc(OrrSessions.provOf(a.model)) + '"' + (ro ? ' disabled' : '') + '>' + ICO('sparkle', 'xs') + '<span class="m">' + esc(a.model) + '</span>' + ICO('chevron-down', 'xs') + '</button>' +
        '<span class="use" title="this session">' + esc(a.tok + ' tok · ' + a.cost + ' · ctx ' + a.ctx) + '</span><span class="sp"></span>' +
        '<button class="o-btn o-btn--outline o-btn--sm" data-bar="stop"' + (busy ? '' : ' disabled') + ' title="Stop the turn · Esc">' + ICO('stop', 'xs') + 'Stop</button>' +
        '<button class="o-btn o-btn--sm send" data-bar="send"' + (has && !ro ? '' : ' disabled') + ' title="' + (busy ? 'Queue · runs after this turn' : 'Send · ↵') + '">' + ICO('send', 'xs') + (busy && has ? 'Queue' : 'Send') + '</button>';
      if (bar._h !== html) { bar.innerHTML = html; bar._h = html; }
    }
    onBar(e) {
      const b = e.target.closest('[data-bar]'); if (!b || b.disabled) return;
      const k = b.dataset.bar; const ta = this.$('.ta');
      if (k === 'send') this.submit();
      else if (k === 'stop') OrrSessions.stop(this.sid);
      else if (k === 'attach') { const v = ta.value; ta.value = v + (v && !/\s$/.test(v) ? ' ' : '') + '@'; ta.focus(); this.grow(); this.updatePop(); }
      else if (k === 'harness' || k === 'model') { if (this.menu && this.menu.kind === k) this.closePop(); else this.openMenu(k); }
    }
    submit() {
      const ta = this.$('.ta'); const v = ta.value.trim(); if (!v || this.has('readonly')) return;
      const id = this.sid;
      if (v[0] === '/') {
        const name = v.split(/\s+/)[0];
        if (name === '/model') { ta.value = ''; this.grow(); this.openMenu('model'); return; }
        if (name === '/review') { ta.value = ''; this.grow(); emit(this, 'orr-open-changes', { sid: id, path: '' }); this.paintBar(); return; }
        if (OrrSessions.command(id, v)) { ta.value = ''; OrrSessions.setDraft(id, ''); this.grow(); this.closePop(); this.paintBar(); return; }
      }
      if (!emit(this, 'orr-session-send', { sid: id, text: v })) return;
      OrrSessions.send(id, v); ta.value = ''; OrrSessions.setDraft(id, ''); this.grow(); this.closePop(); this.stick = true; this.paint();
    }
    onKey(e) {
      const m = this.menu;
      if (m && m.items && m.items.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); m.sel = (m.sel + (e.key === 'ArrowDown' ? 1 : m.items.length - 1)) % m.items.length; this.drawPop(); return; }
      if (m && m.items && m.items.length && (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey && m.auto))) { e.preventDefault(); this.choose(m.items[m.sel]); return; }
      if (m && m.items && m.items.length && e.key === 'Enter' && !e.shiftKey && !m.auto) { e.preventDefault(); this.choose(m.items[m.sel]); return; }
      if (e.key === 'Escape') { if (m) { e.preventDefault(); this.closePop(); return; } if (OrrSessions.state(this.sid) === 'running') { e.preventDefault(); OrrSessions.stop(this.sid); } return; }
      if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); this.submit(); }
    }
    // pop-ups: / commands and @ files open while typing; harness and model open from the chips
    updatePop() {
      const ta = this.$('.ta'); const before = ta.value.slice(0, ta.selectionStart);
      const at = /(^|\s)@([^\s@]*)$/.exec(before); const sl = /^\/(\S*)$/.exec(before);
      if (sl) { const q = '/' + sl[1]; const items = CMDS.filter((c) => c[0].startsWith(q)).map((c) => ({ t: 'cmd', v: c[0], sub: c[1] })); this.menu = items.length ? { kind: 'cmd', auto: true, items: items, sel: 0 } : null; }
      else if (at) {
        const q = at[2].toLowerCase(); const fs = OrrSessions.files(this.sid).map((f) => f.path);
        const items = fs.concat(['README.md', 'package.json']).filter((p, i, arr) => arr.indexOf(p) === i && p.toLowerCase().indexOf(q) >= 0).slice(0, 8).map((p) => ({ t: 'file', v: p, sub: fs.indexOf(p) >= 0 ? 'changed' : '' }));
        this.menu = items.length ? { kind: 'file', auto: true, items: items, sel: 0, q: at[2] } : null;
      } else if (this.menu && this.menu.auto) this.menu = null;
      this.drawPop();
    }
    openMenu(kind) {
      const a = OrrSessions.agent(this.sid); const items = [];
      if (kind === 'harness') Object.keys(OrrSessions.HARNESS).forEach((h) => items.push({ t: 'harness', v: h }));
      else {
        const H = OrrSessions.HARNESS[a.prov];
        OrrSessions.PROVIDERS.forEach((p) => p.models.forEach((m) => items.push({ t: 'model', v: m[0], prov: p.id, ok: H.provs.indexOf(p.id) >= 0, sub: m[1] })));
      }
      const sel = Math.max(0, items.findIndex((x) => (kind === 'harness' ? x.v === a.prov : x.v === a.model)));
      this.menu = { kind: kind, items: items.filter((x) => x.ok !== false), all: items, sel: 0, auto: false };
      this.menu.sel = Math.max(0, this.menu.items.findIndex((x) => x === items[sel]));
      this.drawPop(); this.paintBar(); this.$('.ta').focus();
    }
    drawPop() {
      const pop = this.$('.pop'); const m = this.menu;
      if (!m) { pop.hidden = true; pop.innerHTML = ''; return; }
      const a = OrrSessions.agent(this.sid); let h = ''; let i = 0;
      const row = (x, inner, extra) => '<button class="mi" role="option" data-i="' + (i++) + '" aria-selected="' + (m.items[m.sel] === x) + '"' + (extra || '') + '>' + inner + '</button>';
      if (m.kind === 'cmd') h = '<div class="gh">Commands</div>' + m.items.map((x) => row(x, '<span class="k">' + esc(x.v) + '</span><span class="sub">' + esc(x.sub) + '</span>')).join('');
      if (m.kind === 'file') h = '<div class="gh">Files<span>Tab adds</span></div>' + m.items.map((x) => row(x, ICO('file', 'xs') + '<span class="k">' + esc(x.v) + '</span><span class="sub">' + esc(x.sub) + '</span>')).join('');
      if (m.kind === 'harness') h = '<div class="gh">Harness<span>the loop that runs the agent</span></div>' + m.items.map((x) => { const H = OrrSessions.HARNESS[x.v]; return row(x, '<span class="ck">' + (a.prov === x.v ? '✓' : '') + '</span>' + harnessChip(H) + esc(H.name) + '<span class="sub">' + esc(H.provs.join(' · ')) + '</span>'); }).join('');
      if (m.kind === 'model') {
        const H = OrrSessions.HARNESS[a.prov];
        OrrSessions.PROVIDERS.forEach((p) => {
          const ok = H.provs.indexOf(p.id) >= 0; const rows = m.items.filter((x) => x.prov === p.id);
          h += '<div class="gh">' + esc(p.name) + '<span>' + esc(ok ? p.auth : 'not with ' + H.name) + '</span></div>';
          if (!ok) h += '<button class="mi" disabled><span class="ck"></span><span class="k">' + esc(p.models.map((x) => x[0]).join(' · ')) + '</span></button>';
          rows.forEach((x) => { h += row(x, '<span class="ck">' + (a.model === x.v ? '✓' : '') + '</span><span class="k">' + esc(x.v) + '</span><span class="sub">' + esc(x.sub) + '</span>'); });
        });
        h += '<div class="hr"></div><div class="gh">Effort</div><div class="seg">' + ['low', 'medium', 'high'].map((e) => '<button data-effort="' + e + '" aria-pressed="' + (a.effort === e) + '">' + e + '</button>').join('') + '</div>';
      }
      pop.innerHTML = h; pop.hidden = false;
      const cur = pop.querySelector('[aria-selected="true"]'); if (cur) cur.scrollIntoView({ block: 'nearest' });
    }
    onPop(e) {
      const ef = e.target.closest('[data-effort]');
      if (ef) { const a = OrrSessions.agent(this.sid); a.effort = ef.dataset.effort; OrrSessions.push(this.sid, { k: 'event', text: 'effort → ' + a.effort + ' · from the next turn' }); this.drawPop(); return; }
      const b = e.target.closest('.mi[data-i]'); if (!b || !this.menu) return;
      this.choose(this.menu.items[+b.dataset.i]);
    }
    choose(x) {
      const ta = this.$('.ta'); const id = this.sid; const a = OrrSessions.agent(id);
      if (x.t === 'cmd') { ta.value = x.v; this.closePop(); this.submit(); return; }
      if (x.t === 'file') { const pos = ta.selectionStart; const before = ta.value.slice(0, pos).replace(/@[^\s@]*$/, '@' + x.v + ' '); ta.value = before + ta.value.slice(pos); ta.setSelectionRange(before.length, before.length); this.closePop(); this.grow(); this.paintBar(); ta.focus(); return; }
      if (x.t === 'harness') { const H = OrrSessions.HARNESS[x.v]; const keep = H.provs.indexOf(OrrSessions.provOf(a.model)) >= 0; const p = OrrSessions.PROVIDERS.find((q) => q.id === H.provs[0]); const def0 = p.models.find((m) => /default/.test(m[1])) || p.models[0]; if (x.v !== a.prov) OrrSessions.setModel(id, x.v, keep ? a.model : def0[0]); this.openMenu('model'); return; }
      if (x.t === 'model') { if (x.v !== a.model) OrrSessions.setModel(id, a.prov, x.v); this.closePop(); ta.focus(); }
    }
    closePop() { this.menu = null; this.drawPop(); this.paintBar(); }
  });
  };
  const go = (n) => {
    const K = (window.OrrerySystem || {}).kit;
    if (K) { if (!window.OrrSessions) boot(K); try { window.dispatchEvent(new Event('orr-sessions-ready')); } catch (e) {} return; }
    if (n < 500) setTimeout(() => go(n + 1), 20); else console.warn('[orr-session] system/components.js never loaded');
  };
  go(0);
})();
