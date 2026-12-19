// Only a dashboard launched on the Mac receives this fragment. Strip it before
// navigation records any history and keep the credential scoped to this tab.
const sessionKey = 'mactions.storage.access';
let access: string | undefined;

export function startStorageAccess() {
  const fragment = '#storage-access=';
  const launch = location.hash.startsWith(fragment);
  const key = location.hash.slice(fragment.length);
  if (launch) history.replaceState(history.state, '', location.pathname + location.search);
  access = undefined;
  if (location.hostname !== '127.0.0.1' && location.hostname !== 'localhost') return;
  try {
    if (launch && /^[A-Za-z0-9_-]{43}$/.test(key)) {
      access = key;
      sessionStorage.setItem(sessionKey, key);
    } else {
      access = sessionStorage.getItem(sessionKey) ?? undefined;
    }
  } catch {
    // The launch key remains usable in memory when session storage is disabled.
  }
}

export function storageAccess() {
  return access;
}
