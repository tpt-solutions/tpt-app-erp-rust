// Static host for the table scroll check (docs/manual-checks.md). Serves the built app and a fake
// /api/gl/accounts with one long unbroken account name, so no erp-server or seed data is needed.
// Usage: node scripts/scroll-check-server.mjs <dist dir> [port, default 8099]
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
const dist = process.argv[2];
const port = Number(process.argv[3] ?? 8099);
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
const accounts = {
  accounts: [
    { id: '11111111-1111-1111-1111-111111111111', code: '1000', name: 'Cash', type: 'asset' },
    { id: '22222222-2222-2222-2222-222222222222', code: '1100', name: 'IntercompanyReceivableFromSubsidiaryAcrossAllRegionsIncludingTaxAndFxAdjustmentsLedger', type: 'asset' },
    { id: '33333333-3333-3333-3333-333333333333', code: '2000', name: 'Accounts payable', type: 'liability' },
  ],
};
createServer(async (req, res) => {
  const url = new URL(req.url, 'http://x');
  if (url.pathname === '/api/gl/accounts') {
    res.writeHead(200, { 'content-type': 'application/json' });
    return res.end(JSON.stringify(accounts));
  }
  if (url.pathname.startsWith('/api/')) {
    res.writeHead(404, { 'content-type': 'application/json' });
    return res.end(JSON.stringify({ error: 'not in the scroll check' }));
  }
  let file = normalize(join(dist, url.pathname === '/' ? 'index.html' : url.pathname));
  try {
    const body = await readFile(file);
    res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' });
    res.end(body);
  } catch {
    res.writeHead(200, { 'content-type': 'text/html' });
    res.end(await readFile(join(dist, 'index.html')));
  }
}).listen(port, '127.0.0.1', () => console.log(`serving ${dist} on ${port}`));
