// A loopback server that stands in for the GitHub REST API. The release binary sends its
// requests here when MACTIONS_TEST_GITHUB_PORT names this port, and then refuses to send any
// sign-in other than the fixture one.
import assert from 'node:assert/strict';
import { once } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';

import type { FixtureState } from './fixtures.ts';

const signIn = 'token fixture-token';
const release = '/repos/actions/runner/releases/latest';
const runners = '/repos/example/fixture/actions/runners';

export interface GitHubCall {
  method: string;
  path: string;
  signedIn: boolean;
}
interface Answer {
  status: number;
  body?: unknown;
}

function answer(statePath: string, call: GitHubCall, payload: string): Answer {
  const state: FixtureState = JSON.parse(fs.readFileSync(statePath, 'utf8'));
  const route = `${call.method} ${call.path}`;
  // As on GitHub, release metadata is public and everything else needs a sign-in.
  if (route === `GET ${release}`) return { status: 200, body: state.release };
  if (!call.signedIn) return { status: 401, body: { message: 'Requires authentication' } };
  switch (route) {
    case 'GET /user':
      return { status: 200, body: { login: 'fixture' } };
    case `GET ${runners}?per_page=100&page=1`:
      return { status: 200, body: { total_count: state.runners.length, runners: state.runners } };
    case `POST ${runners}/registration-token`:
      return { status: 201, body: { token: 'fixture-registration-token' } };
    case `PUT ${runners}/42/labels`: {
      const { labels }: { labels: string[] } = JSON.parse(payload);
      const [runner] = state.runners;
      // Replacing custom labels keeps the ones GitHub assigns.
      runner.labels = [
        ...labels.map((name) => ({ name, type: 'custom' })),
        ...runner.labels.filter(({ type }) => type === 'read-only'),
      ];
      fs.writeFileSync(statePath, JSON.stringify(state));
      return { status: 200, body: { total_count: runner.labels.length, labels: runner.labels } };
    }
    case `DELETE ${runners}/42`:
      state.runners = [];
      fs.writeFileSync(statePath, JSON.stringify(state));
      return { status: 204 };
    default:
      return { status: 404, body: { message: 'Not Found' } };
  }
}

export async function startGitHubApi(statePath: string) {
  const calls: GitHubCall[] = [];
  // Requests GitHub would refuse, and ones this fixture failed to answer.
  const unexpected: string[] = [];
  const server = http.createServer((request, response) => {
    const chunks: Buffer[] = [];
    request.on('data', (chunk: Buffer) => chunks.push(chunk));
    request.on('end', () => {
      const { authorization } = request.headers;
      const call = {
        method: request.method ?? '',
        path: request.url ?? '',
        signedIn: authorization === signIn,
      };
      calls.push(call);
      let reply: Answer = { status: 401, body: { message: 'Bad credentials' } };
      if (call.signedIn || authorization === undefined) {
        try {
          reply = answer(statePath, call, Buffer.concat(chunks).toString('utf8'));
        } catch (error) {
          reply = { status: 500, body: { message: String(error) } };
        }
      }
      if (reply.status >= 400) unexpected.push(`${call.method} ${call.path}: ${reply.status}`);
      let text = '';
      if (reply.body !== undefined) text = JSON.stringify(reply.body);
      response.writeHead(reply.status, { 'Content-Type': 'application/json' });
      response.end(text);
    });
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const address = server.address();
  assert(address && typeof address === 'object', 'The GitHub stand-in has no port');
  return {
    port: address.port,
    calls,
    unexpected,
    async close() {
      const closed = once(server, 'close');
      server.close();
      // The manager keeps connections alive; do not wait for them to idle out.
      server.closeAllConnections();
      await closed;
    },
  };
}
