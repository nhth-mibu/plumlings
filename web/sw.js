// Lets the installed game start without a connection. It stores nothing itself: the page does that
// (web/index.html, "Offline play"), and only once it holds every file of one version.
const HOME = new URL('./', self.location).href;
const PATIENCE = 4000; // ms to wait for the newest page before the stored one will do

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', e => e.waitUntil(self.clients.claim()));

self.addEventListener('fetch', e => {
  if (e.request.method !== 'GET') return;
  const url = new URL(e.request.url);
  if (e.request.mode === 'navigate') {
    if (url.pathname === new URL(HOME).pathname || url.href.startsWith(HOME + 'index.html')) e.respondWith(page());
  } else if (url.href.startsWith(HOME) && url.searchParams.has('v')) {
    // The address names the contents, so a stored copy is never out of date.
    e.respondWith(stored(url.href).then(hit => hit || fetch(e.request)));
  }
});

async function stored(address) {
  try {
    return await (await caches.open('plumlings')).match(address, { ignoreVary: true });
  } catch (e) {
    return undefined; // storage is blocked: go by the network
  }
}

// The newest page whenever the network has it, so nobody is stuck on an old version.
async function page() {
  const kept = await stored(HOME);
  const fresh = fetch(HOME, { cache: 'no-cache' });
  if (!kept) return fresh;
  const late = new Promise(done => setTimeout(done, PATIENCE));
  const res = await Promise.race([fresh, late]).catch(() => null);
  return res && res.ok ? res : kept;
}
