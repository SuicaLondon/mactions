import { request } from '../../../shared/api/client';

const sessionKey = 'mactions.storage.session';
const keyPattern = /^[A-Za-z0-9_-]{43}$/;
let access: string | undefined;

// Remove credentials before navigation snapshots the URL, including old launch links.
export async function startStorageAccess() {
  const fragment = '#storage-launch=';
  const launch = location.hash.startsWith(fragment);
  const legacy = location.hash.startsWith('#storage-access=');
  const ticket = location.hash.slice(fragment.length);
  if (launch || legacy)
    history.replaceState(history.state, '', location.pathname + location.search);
  access = undefined;
  if (location.hostname !== '127.0.0.1' && location.hostname !== 'localhost') return;
  try {
    if (!launch && !legacy) {
      const saved = sessionStorage.getItem(sessionKey);
      if (saved && keyPattern.test(saved)) access = saved;
      return;
    }
    sessionStorage.removeItem(sessionKey);
  } catch {
    // A fresh launch still works in memory with browser storage disabled.
  }
  if (!launch || !keyPattern.test(ticket)) return;
  try {
    const result = await request<{ access: string }>(
      '/api/storage/session',
      { ticket },
      AbortSignal.timeout(5000),
    );
    if (typeof result.access !== 'string' || !keyPattern.test(result.access)) return;
    access = result.access;
    sessionStorage.setItem(sessionKey, access);
  } catch {
    // An unavailable or expired launch leaves Storage readable.
  }
}

export function storageAccess() {
  return access;
}
