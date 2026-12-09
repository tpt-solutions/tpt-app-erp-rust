// Table scroll check at 360 px (spec 8.5), run against scripts/scroll-check-server.mjs.
// Usage: node scripts/scroll-check.mjs <app url> [screenshot.png]
// Phase 1 checks the production styles. Phase 2 forces no-wrap cells in the browser only, to
// exercise the scroll path. Needs Chrome or Edge at the usual install path.
import { spawn } from 'node:child_process';
import { mkdtempSync, existsSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const appUrl = process.argv[2];
const shot = process.argv[3];
const chrome = ['C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const port = 9400 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), 'scroll-check-'));
const browser = spawn(chrome, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, '--no-first-run', '--disable-gpu', 'about:blank'], { stdio: 'ignore' });
const problems = [];
const results = [];
let ws; let nextId = 1; const pending = new Map();

function send(method, params = {}) {
  const id = nextId++;
  return new Promise((resolve) => { pending.set(id, resolve); ws.send(JSON.stringify({ id, method, params })); });
}
async function evaluate(expression) {
  const reply = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (reply.result.exceptionDetails) throw new Error(reply.result.exceptionDetails.text);
  return reply.result.result.value;
}
async function until(check, ms, what) {
  const end = Date.now() + ms;
  for (;;) {
    try { if (await check()) return true; } catch {}
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 150));
  }
}
function check(name, ok, detail = '') {
  results.push({ name, ok });
  console.log(`  ${ok ? 'ok  ' : 'FAIL'} ${name}${detail ? ` (${detail})` : ''}`);
}
const clickButton = (label) => `(() => { const b = [...document.querySelectorAll('button')].find(x => x.textContent.trim() === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`;
const typeInto = (label, value) => `(() => { const el = document.querySelector('input[aria-label=${JSON.stringify(label)}]'); if (!el) return false; const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(el, ${JSON.stringify(value)}); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`;
const headingText = `document.querySelector('h2')?.textContent?.trim() ?? ''`;

try {
  let targets;
  for (let i = 0; i < 60 && !targets?.some((t) => t.type === 'page'); i++) {
    try { targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json(); } catch {}
    if (!targets?.some((t) => t.type === 'page')) await new Promise((r) => setTimeout(r, 200));
  }
  const page = targets.find((t) => t.type === 'page');
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); return; }
    if (m.method === 'Runtime.exceptionThrown') problems.push(m.params.exceptionDetails.exception?.description ?? 'exception');
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') problems.push('console error');
  };
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: 360, height: 780, deviceScaleFactor: 1, mobile: true });
  await send('Page.navigate', { url: appUrl });
  await until(() => evaluate(`!!document.querySelector('input[aria-label="Access token"]')`), 30000, 'sign-in form');
  const claims = Buffer.from(JSON.stringify({ sub: 'scroll', tenant: 'scroll', roles: ['accountant', 'viewer', 'admin'], exp: Math.floor(Date.now() / 1000) + 3600 })).toString('base64url');
  const token = `${Buffer.from('{"alg":"HS256","typ":"JWT"}').toString('base64url')}.${claims}.sig`;
  await evaluate(typeInto('Access token', token));
  await evaluate(clickButton('Sign in'));
  await until(() => evaluate(clickButton('Chart of accounts')), 15000, 'header link');
  await until(() => evaluate(`${headingText} === 'Chart of accounts'`), 15000, 'chart heading');
  await until(() => evaluate(`document.querySelectorAll('.table-scroll table tbody tr').length >= 3`), 15000, 'account rows');

  const m = await evaluate(`(() => {
    const wrap = document.querySelector('.table-scroll');
    const table = wrap && wrap.querySelector('table');
    const ths = table ? [...table.querySelectorAll('thead th')] : [];
    const tr = wrap ? wrap.querySelector('tbody tr') : null;
    const cells = tr ? [...tr.querySelectorAll('td')].map(c => c.getBoundingClientRect()) : [];
    return {
      wrapper: !!wrap,
      overflowX: wrap ? getComputedStyle(wrap).overflowX : null,
      wrapClient: wrap ? wrap.clientWidth : 0,
      wrapScroll: wrap ? wrap.scrollWidth : 0,
      viewport: window.innerWidth,
      pageScroll: document.documentElement.scrollWidth,
      headers: ths.map(t => t.textContent.trim()),
      columnsDisplayed: ths.map(t => getComputedStyle(t).display !== 'none'),
      longCellWidth: cells.length ? Math.round(cells[1].width) : 0,
    };
  })()`);
  console.log('  measured', JSON.stringify(m));
  console.log('phase 1: production styles (cells wrap, overflow-wrap: anywhere)');
  check('the table sits in a .table-scroll wrapper', m.wrapper);
  check('the wrapper allows horizontal scroll (overflow-x auto)', m.overflowX === 'auto', m.overflowX);
  check('the production styles wrap the long name, so the table fits (no scroll needed)', m.wrapScroll <= m.wrapClient, `${m.wrapScroll} <= ${m.wrapClient}`);
  check('the page itself does not scroll sideways', m.pageScroll <= m.viewport, `${m.pageScroll} <= ${m.viewport}`);
  check('every column is kept (none hidden)', m.headers.length === 3 && m.columnsDisplayed.every(Boolean), m.headers.join(' | '));

  // Phase 2: force the cells to a single line in the browser only, so the table has to be wider
  // than the screen. This exercises the scroll path, which the production styles never reach.
  console.log('phase 2: cells forced to no-wrap (test only, not shipped)');
  await evaluate(`(() => { const s = document.createElement('style'); s.id = 'scroll-check-nowrap'; s.textContent = 'td, th { white-space: nowrap !important; }'; document.head.appendChild(s); return true; })()`);
  const wide = await evaluate(`(() => { const w = document.querySelector('.table-scroll'); return { client: w.clientWidth, scroll: w.scrollWidth, page: document.documentElement.scrollWidth, viewport: window.innerWidth, headers: [...w.querySelectorAll('thead th')].map(t => getComputedStyle(t).display !== 'none') }; })()`);
  console.log('  measured', JSON.stringify(wide));
  check('the table is wider than its box', wide.scroll > wide.client, `${wide.scroll} > ${wide.client}`);
  check('the page still does not scroll sideways', wide.page <= wide.viewport, `${wide.page} <= ${wide.viewport}`);
  check('no column is hidden when the table is wide', wide.headers.every(Boolean));
  await evaluate(`(() => { document.querySelector('.table-scroll').scrollLeft = 10000; return true; })()`);
  const moved = await evaluate(`document.querySelector('.table-scroll').scrollLeft`);
  check('the wrapper scrolls to reveal the far columns', moved > 0, `scrollLeft ${moved}`);

  const shotReply = await send('Page.captureScreenshot', { format: 'png' });
  const data = shotReply.result.data;
  if (shot) writeFileSync(shot, Buffer.from(data, 'base64'));
  if (shot) console.log(`  screenshot ${shot}`);
  check('no page exceptions or console errors', problems.length === 0, problems.join('; '));
} catch (error) {
  check(`check stopped: ${error.message}`, false);
} finally {
  ws?.close();
  browser.kill();
}
const failed = results.filter((r) => !r.ok).length;
console.log(failed ? `${failed} failure(s)` : 'table scroll check passed');
process.exit(failed ? 1 : 0);
