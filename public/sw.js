// OpenSuite Web-App: offline nutzbar. Beim Installieren werden alle Programmteile geladen
// (ausser dem grossen Video-Werkzeug ffmpeg, das bei Bedarf nachkommt und dann ebenfalls bleibt).
// Die Seite selbst kommt zuerst aus dem Netz (Updates), ohne Netz aus dem Speicher.
const VERSION = new URL(self.location.href).searchParams.get('v') || 'dev';
const CACHE = 'opensuite-' + VERSION;

self.addEventListener('install', (e) => {
  e.waitUntil((async () => {
    const c = await caches.open(CACHE);
    await c.addAll(['./', './index.html', './manifest.webmanifest', './icon.svg', './icon-192.png']);
    try {
      const list = await (await fetch('./precache.json', { cache: 'no-store' })).json();
      // einzeln, damit eine fehlende Datei nicht alles verhindert
      await Promise.all(list.map((f) => c.add('./' + f).catch(() => {})));
    } catch { /* ohne Liste: Teile werden beim ersten Öffnen gespeichert */ }
    await self.skipWaiting();
  })());
});

self.addEventListener('activate', (e) => {
  e.waitUntil((async () => {
    for (const k of await caches.keys()) if (k.startsWith('opensuite-') && k !== CACHE) await caches.delete(k);
    await self.clients.claim();
  })());
});

self.addEventListener('fetch', (e) => {
  const req = e.request;
  if (req.method !== 'GET' || new URL(req.url).origin !== self.location.origin) return;
  if (req.mode === 'navigate') {
    e.respondWith(fetch(req).then((res) => { const copy = res.clone(); if (res.ok) caches.open(CACHE).then((c) => c.put(req, copy)); return res; })
      .catch(async () => (await caches.match(req, { ignoreSearch: true, ignoreVary: true })) || caches.match('./index.html', { ignoreVary: true })));
    return;
  }
  e.respondWith(caches.match(req, { ignoreSearch: true, ignoreVary: true }).then((hit) => hit || fetch(req).then((res) => {
    if (res.ok && res.type === 'basic') { const copy = res.clone(); caches.open(CACHE).then((c) => c.put(req, copy)); }
    return res;
  })));
});
