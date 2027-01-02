#!/usr/bin/env node
/**
 * Idempotently provisions or verifies a dedicated passwordless Firebase Auth test user
 * for deployed end-to-end testing (emailVerified=true, no password, isolated UID).
 *
 * Usage:
 *   node apps/e2e/scripts/ensure-firebase-test-user.mjs \
 *     --project <gcp-project-id> \
 *     --email e2e-tester@switchback.app \
 *     [--display-name "Switchback E2E Athlete"]
 */

import { execFileSync } from 'node:child_process';

const HTTP_TIMEOUT_MS = 15_000;

function parseArgs(argv) {
  const args = {
    project: '',
    email: 'e2e-tester@switchback.app',
    displayName: 'Switchback E2E Athlete',
  };

  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    const value = argv[i + 1];
    if (flag === '--project' && value) {
      args.project = value.trim();
      i += 1;
    } else if (flag === '--email' && value) {
      args.email = value.trim().toLowerCase();
      i += 1;
    } else if (flag === '--display-name' && value) {
      args.displayName = value.trim();
      i += 1;
    } else if (flag === '--help' || flag === '-h') {
      console.log(
        'Usage: node apps/e2e/scripts/ensure-firebase-test-user.mjs --project <project-id> [--email e2e-tester@switchback.app] [--display-name "Switchback E2E Athlete"]',
      );
      process.exit(0);
    }
  }

  if (!args.project) {
    throw new Error('Missing required --project <gcp-project-id> argument.');
  }
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(args.email)) {
    throw new Error(`Invalid --email value: "${args.email}"`);
  }
  return args;
}

function getAccessToken() {
  const fromEnv = process.env['E2E_GCP_ACCESS_TOKEN']?.trim();
  if (fromEnv) {
    return fromEnv;
  }
  return execFileSync('gcloud', ['auth', 'print-access-token'], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: HTTP_TIMEOUT_MS,
  }).trim();
}

async function callIdentityToolkit(project, accessToken, pathSuffix, body) {
  const url = `https://identitytoolkit.googleapis.com/v1/projects/${encodeURIComponent(project)}/${pathSuffix}`;
  const res = await fetch(url, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${accessToken}`,
      'x-goog-user-project': project,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(HTTP_TIMEOUT_MS),
  });

  const data = await res.json();
  if (!res.ok) {
    const msg = data?.error?.message ?? `HTTP ${res.status}`;
    throw new Error(`Identity Toolkit ${pathSuffix} failed: ${msg}`);
  }
  return data;
}

async function main() {
  const { project, email, displayName } = parseArgs(process.argv.slice(2));
  const accessToken = getAccessToken();

  const lookup = await callIdentityToolkit(project, accessToken, 'accounts:lookup', {
    email: [email],
  });

  const existing = Array.isArray(lookup.users) ? lookup.users[0] : undefined;
  let uid;

  if (existing?.localId) {
    uid = existing.localId;
    if (!existing.emailVerified || existing.disabled || existing.displayName !== displayName) {
      await callIdentityToolkit(project, accessToken, 'accounts:update', {
        localId: uid,
        emailVerified: true,
        displayName,
        disableUser: false,
      });
      console.log(`Updated existing Firebase E2E user: ${email} (uid=${uid})`);
    } else {
      console.log(`Verified existing Firebase E2E user: ${email} (uid=${uid})`);
    }
  } else {
    const created = await callIdentityToolkit(project, accessToken, 'accounts', {
      email,
      emailVerified: true,
      displayName,
      disabled: false,
    });
    uid = created.localId;
    console.log(`Created reusable Firebase E2E user: ${email} (uid=${uid})`);
  }

  console.log('\nNext steps:');
  console.log(`  1. Add "${email}" to allowed_emails in infra/terraform.tfvars and run terraform apply.`);
  console.log('  2. Configure apps/e2e/.env.e2e (git-ignored) with:');
  console.log(`       E2E_BASE_URL=https://${project}.web.app`);
  console.log(`       E2E_FIREBASE_PROJECT_ID=${project}`);
  console.log('       E2E_FIREBASE_API_KEY=<from terraform -chdir=infra output -json firebase_web_config>');
  console.log(`       E2E_FIREBASE_UID=${uid}`);
  console.log(`       E2E_FIREBASE_EMAIL=${email}`);
  console.log('  3. Run: pnpm --dir apps/e2e test:deployed');
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
