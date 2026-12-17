#!/usr/bin/env node
// Mints a development sign-in token for the Docker stack (docker-compose.yml).
//
// It signs the same claims the one-click launcher uses, HS256 with TPT_JWT_SECRET, which must be
// the secret the server was started with. Usage:
//   TPT_JWT_SECRET=<secret> node scripts/mint-token.mjs [--roles admin,accounts] [--hours 8]
//     [--issuer <url>] [--audience <id>]
// Or put TPT_JWT_SECRET in .env and run:  node --env-file=.env scripts/mint-token.mjs
//
// When the server runs with TPT_OIDC_ISSUER, it refuses a token without the matching `iss` and `aud`.
// Pass --issuer and --audience (or set TPT_OIDC_ISSUER and TPT_OIDC_AUDIENCE, which are read when the
// flags are absent). Both must be given together. Without them the token has no iss or aud.

import { createHmac } from 'node:crypto';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] !== undefined ? args[i + 1] : fallback;
};
const roles = option('--roles', 'admin,accountant,project_manager,foreman,accounts,dockmaster');
const hours = Number(option('--hours', '8'));
const issuer = option('--issuer', process.env.TPT_OIDC_ISSUER || '');
const audience = option('--audience', process.env.TPT_OIDC_AUDIENCE || '');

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
if (Boolean(issuer) !== Boolean(audience)) {
  console.error('Give --issuer and --audience together (or TPT_OIDC_ISSUER and TPT_OIDC_AUDIENCE).');
  process.exit(1);
}
const claims = { sub: 'local', tenant: 'acme', roles: roleList, exp };
if (issuer) {
  claims.iss = issuer;
  claims.aud = audience;
}
const payload = base64url(JSON.stringify(claims));
const signature = createHmac('sha256', secret).update(`${header}.${payload}`).digest('base64url');

console.log(`${header}.${payload}.${signature}`);
