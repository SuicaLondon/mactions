import { afterEach, expect, it, vi } from 'vitest';

import { startStorageAccess, storageAccess } from './access';

const ticket = 't'.repeat(43);
const access = 'a'.repeat(43);

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  sessionStorage.clear();
});

it('removes the ticket before routing and keeps only the exchanged session in this tab', async () => {
  const redeem = vi.fn<typeof fetch>().mockResolvedValue(Response.json({ access }));
  vi.stubGlobal('fetch', redeem);
  history.replaceState(null, '', '#storage-launch=' + ticket);
  const ready = startStorageAccess();
  expect(location.hash).toBe('');
  expect(storageAccess()).toBeUndefined();
  await ready;
  expect(redeem).toHaveBeenCalledWith(
    '/api/storage/session',
    expect.objectContaining({
      method: 'POST',
      body: JSON.stringify({ ticket }),
      redirect: 'error',
    }),
  );
  expect(storageAccess()).toBe(access);
  history.replaceState(null, '', '#/storage');
  await startStorageAccess();
  expect(location.hash).toBe('#/storage');
  expect(storageAccess()).toBe(access);
  expect(redeem).toHaveBeenCalledTimes(1);
  expect(localStorage.length).toBe(0);
});

it('stays read-only after a rejected, malformed, or legacy launch even with a saved session', async () => {
  const redeem = vi.fn<typeof fetch>().mockResolvedValue(new Response('', { status: 400 }));
  vi.stubGlobal('fetch', redeem);
  for (const hash of [
    '#storage-launch=' + ticket,
    '#storage-launch=bad',
    '#storage-access=' + access,
  ]) {
    sessionStorage.setItem('mactions.storage.session', access);
    history.replaceState(null, '', hash);
    await startStorageAccess();
    expect(location.hash).toBe('');
    expect(storageAccess()).toBeUndefined();
    await startStorageAccess();
    expect(storageAccess()).toBeUndefined();
  }
  expect(redeem).toHaveBeenCalledTimes(1);
});

it('allows a fresh launch without persistent browser storage', async () => {
  vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('Disabled');
  });
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(Response.json({ access })));
  history.replaceState(null, '', '#storage-launch=' + ticket);
  await startStorageAccess();
  expect(storageAccess()).toBe(access);
});
