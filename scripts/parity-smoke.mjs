// Wasm parity smoke test (TODO: per screen, run in CI with a headless browser).
//
// Opens the built app in headless Chrome, signs in with the development token form, and visits
// each header link the build shows. For each screen it checks that the wasm renders the expected
// heading and that the page throws no exception and logs no error. Then it signs out and checks
// the sign-in screen comes back.
//
// Needs a debug build (`trunk build`, not `--release`): release builds leave out the token form
// (app.rs DEV_SIGN_IN). The token is unsigned: the app reads its claims and does not check the
// signature, so no secret is needed.
//
// Usage: node scripts/parity-smoke.mjs <app-url>
// Env:   CHROME_BIN   path to Chrome or Chromium (optional; common install paths are tried)
//        SMOKE_ROLES  comma-separated roles the token carries (default: all roles the screens use)
//
// Exit 0 when every visited screen passes. Screens the build does not show are reported and skipped.

import { spawn } from 'node:child_process';
import { mkdtempSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const appUrl = process.argv[2];
if (!appUrl) {
  console.error('usage: node scripts/parity-smoke.mjs <app-url>');
  process.exit(2);
}

const roles = (process.env.SMOKE_ROLES ?? 'accountant,viewer,rate_admin,tax_admin,admin')
  .split(',')
  .map((r) => r.trim())
  .filter(Boolean);

// Each screen the smoke test expects: the header link's label, and the heading the screen shows.
const screens = [
  { link: 'Chart of accounts', heading: 'Chart of accounts' },
  { link: 'Post journal entry', heading: 'Post journal entry' },
  { link: 'Trial balance', heading: 'Trial balance' },
  { link: 'Income statement', heading: 'Income statement' },
  { link: 'Balance sheet', heading: 'Balance sheet' },
  { link: 'Periods', heading: 'Periods' },
  { link: 'Rate cards', heading: 'Rate cards' },
];

const chromeCandidates = [
  process.env.CHROME_BIN,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
].filter(Boolean);
const chrome = chromeCandidates.find((p) => existsSync(p));
if (!chrome) {
  console.error('no Chrome found: set CHROME_BIN');
  process.exit(2);
}

const port = 9400 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), 'parity-smoke-'));
const browser = spawn(
  chrome,
  [
    '--headless=new',
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--disable-gpu',
    'about:blank',
  ],
  { stdio: 'ignore' },
);

const failures = [];
const notes = [];
let ws;
let nextId = 1;
const pending = new Map();
const problems = [];

function fail(message) {
  failures.push(message);
  console.log(`  FAIL ${message}`);
}

async function until(check, timeoutMs, what) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    try {
      if (await check()) return true;
    } catch {
      // The page may be mid-render; keep polling until the deadline.
    }
    if (Date.now() > deadline) {
      fail(`timed out waiting for ${what}`);
      return false;
    }
    await new Promise((r) => setTimeout(r, 150));
  }
}

async function connect() {
  const deadline = Date.now() + 15000;
  let targets;
  while (Date.now() < deadline) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      if (targets.some((t) => t.type === 'page')) break;
    } catch {
      // Chrome is still starting.
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  const page = targets?.find((t) => t.type === 'page');
  if (!page) throw new Error('Chrome did not open a page');
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message);
      pending.delete(message.id);
      return;
    }
    if (message.method === 'Runtime.exceptionThrown') {
      const details = message.params.exceptionDetails;
      problems.push(`exception: ${details.exception?.description ?? details.text}`);
    }
    if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') {
      problems.push(`console error: ${message.params.args.map((a) => a.value ?? a.description).join(' ')}`);
    }
  };
  await send('Runtime.enable');
  await send('Page.enable');
}

function send(method, params = {}) {
  const id = nextId++;
  return new Promise((resolve) => {
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  });
}

async function evaluate(expression) {
  const reply = await send('Runtime.evaluate', {
    expression,
    returnByValue: true,
    awaitPromise: true,
  });
  if (reply.result.exceptionDetails) {
    throw new Error(reply.result.exceptionDetails.text);
  }
  return reply.result.result.value;
}

// Page helpers, run in the page.
const headingText = `document.querySelector('h2')?.textContent?.trim() ?? ''`;
const bodyText = `document.body.innerText`;
const clickButton = (label) =>
  `(() => { const b = [...document.querySelectorAll('button')].find(x => x.textContent.trim() === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`;
const hasButton = (label) =>
  `[...document.querySelectorAll('button')].some(x => x.textContent.trim() === ${JSON.stringify(label)})`;
const typeInto = (label, value) =>
  `(() => { const el = document.querySelector('input[aria-label=${JSON.stringify(label)}]'); if (!el) return false; const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(el, ${JSON.stringify(value)}); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`;

function unsignedToken(claims) {
  const enc = (value) => Buffer.from(JSON.stringify(value)).toString('base64url');
  return `${enc({ alg: 'HS256', typ: 'JWT' })}.${enc(claims)}.sig`;
}

async function main() {
  await connect();
  await send('Page.navigate', { url: appUrl });
  const formShown = await until(
    () => evaluate(`!!document.querySelector('input[aria-label="Access token"]')`),
    30000,
    'the sign-in form',
  );
  if (!formShown) {
    const page = await evaluate(`document.body ? document.body.innerHTML.slice(0, 400) : '(no body)'`).catch(() => '(unreadable)');
    console.log(`  page starts: ${page}`);
    for (const problem of problems) console.log(`  page ${problem}`);
    throw new Error('the sign-in form did not appear');
  }

  const token = unsignedToken({ sub: 'smoke', tenant: 'smoke', roles, exp: Math.floor(Date.now() / 1000) + 3600 });
  console.log(`signing in with roles: ${roles.join(', ')}`);
  await evaluate(typeInto('Access token', token));
  await evaluate(clickButton('Sign in'));
  await until(() => evaluate(`${bodyText}.includes('Signed in as')`), 15000, 'the signed-in header');

  for (const screen of screens) {
    problems.length = 0;
    if (!(await evaluate(hasButton(screen.link)))) {
      notes.push(`${screen.link}: not shown in this build or for these roles`);
      console.log(`  skip ${screen.link} (not in this build)`);
      continue;
    }
    console.log(`  screen ${screen.link}`);
    await evaluate(clickButton(screen.link));
    const shown = await until(
      () => evaluate(`${headingText} === ${JSON.stringify(screen.heading)}`),
      15000,
      `heading "${screen.heading}"`,
    );
    if (shown && problems.length === 0) {
      console.log(`    ok: heading "${screen.heading}", no errors`);
    }
    for (const problem of problems) fail(`${screen.link}: ${problem}`);
  }

  console.log('signing out');
  await evaluate(clickButton('Sign out'));
  await until(() => evaluate(`${headingText} === 'Sign in'`), 15000, 'the sign-in screen after sign-out');
}

try {
  await main();
} catch (error) {
  fail(`smoke test stopped: ${error.message}`);
} finally {
  ws?.close();
  browser.kill();
}

for (const note of notes) console.log(`note: ${note}`);
if (failures.length > 0) {
  console.log(`${failures.length} failure(s)`);
  process.exit(1);
}
console.log('parity smoke test passed');
