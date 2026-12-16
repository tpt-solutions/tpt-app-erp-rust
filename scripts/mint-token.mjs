#!/usr/bin/env node
// Mints a development sign-in token for the Docker stack (docker-compose.yml).
//
// It signs the same claims the one-click launcher uses, HS256 with TPT_JWT_SECRET, which must be
// the secret the server was started with. Usage:
//   TPT_JWT_SECRET=<secret> node scripts/mint-token.mjs [--roles admin,accounts] [--hours 8]
// Or put TPT_JWT_SECRET in .env and run:  node --env-file=.env scripts/mint-token.mjs

import { createHmac } from 'node:crypto';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] !== undefined ? args[i + 1] : fallback;
};
const roles = option('--roles', 'admin,accountant,project_manager,foreman,accounts,dockmaster');
const hours = Number(option('--hours', '8'));

const secret = process.env.TPT_JWT_SECRET;
if (!secret || Buffer.byteLength(secret) < 32) {
  console.error('Set TPT_JWT_SECRET to the secret the server runs with (at least 32 bytes).');
  process.exit(1);
}
const roleList = roles.split(',').map((r) => r.trim());
if (!roleList.every((r) => /^[A-Za-z0-9_]+$/.test(r))) {
  console.error('Roles must be comma-separated names like admin,accounts.');
  process.exit(1);
}

const base64url = (value) => Buffer.from(value).toString('base64url');
const header = base64url(JSON.stringify({ alg: 'HS256', typ: 'JWT' }));
const exp = Math.floor(Date.now() / 1000) + hours * 3600;
const payload = base64url(JSON.stringify({ sub: 'local', tenant: 'acme', roles: roleList, exp }));
const signature = createHmac('sha256', secret).update(`${header}.${payload}`).digest('base64url');

console.log(`${header}.${payload}.${signature}`);
