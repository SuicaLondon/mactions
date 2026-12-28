import type assertModule from 'node:assert/strict';
import type * as fsModule from 'node:fs';

// These standalone functions are serialized after Node strips their types.
// Each fixture must use only its own locals and Node globals: no runtime imports or closures.
interface FixtureRunner {
  id: number;
  name: string;
  status: string;
  busy: boolean;
  labels: { name: string; type: string }[];
}
export interface FixtureState {
  runners: FixtureRunner[];
  release: unknown;
}

export function workerFixture() {
  process.on('SIGINT', () => process.exit(0));
  process.on('SIGTERM', () => process.exit(0));
  setInterval(() => {}, 1000);
}

export function configFixture() {
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- Serialized fixtures run independently as CommonJS.
  const assert: typeof assertModule = require('node:assert/strict');
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- Serialized fixtures run independently as CommonJS.
  const fs: typeof fsModule = require('node:fs');
  assert.equal(process.env.ACTIONS_RUNNER_INPUT_TOKEN, 'fixture-registration-token');
  assert.equal(process.env.GH_TOKEN, undefined);
  const statePath = process.env.FIXTURE_STATE;
  assert(statePath, 'Missing fixture state path');
  const args = process.argv.slice(2);
  const name = args[args.indexOf('--name') + 1];
  const url = args[args.indexOf('--url') + 1];
  let labels: string[] = [];
  if (args.includes('--labels')) labels = args[args.indexOf('--labels') + 1].split(',');
  fs.writeFileSync('.runner', JSON.stringify({ agentId: 42, agentName: name, gitHubUrl: url }));
  const data: FixtureState = JSON.parse(fs.readFileSync(statePath, 'utf8'));
  data.runners = [
    {
      id: 42,
      name,
      status: 'online',
      busy: false,
      labels: [
        ...labels.map((name) => ({ name, type: 'custom' })),
        { name: 'self-hosted', type: 'read-only' },
      ],
    },
  ];
  fs.writeFileSync(statePath, JSON.stringify(data));
}

// GitHub CLI holds the sign-in. The manager asks it for that and sends every request itself.
export function githubCliFixture() {
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- Serialized fixtures run independently as CommonJS.
  const assert: typeof assertModule = require('node:assert/strict');
  assert.deepEqual(process.argv.slice(2), ['auth', 'token', '--hostname', 'github.com']);
  let answer = 'fixture-token';
  // The manager takes only this answer for signed out. If gh failed instead, as a real one does
  // without a sign-in, the manager would send the stand-in nothing at all.
  if (process.env.FIXTURE_NO_AUTH === '1') answer = 'fixture-signed-out';
  console.log(answer);
}
