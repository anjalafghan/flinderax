// joy on a weak or missing signal. The app itself (index.html, scripts, styles, fonts) is kept on the
// phone, so it opens without waiting for the network; a few read-only screens are kept per user for 7
// days, so the last numbers still show. When the network is slow the saved copy is shown, marked as
// one, and the live answer replaces it when it lands: it is never thrown away. Nothing is written or
// queued here: the page does that (src/offline.ts).
// Copies are named by a hash of the login token, so one person's copy is never shown to another,
// and logout deletes them all.

const SHELL = "joy-shell-v2";
const DATA_PREFIX = "joy-data-";
const DAY_MS = 24 * 60 * 60 * 1000;
const MAX_AGE_MS = 7 * DAY_MS;
// How long a saved copy waits for the live answer before it is shown.
const NETWORK_TIMEOUT_MS = 2000;
const PAGE_TIMEOUT_MS = 1500;
// Once the line has been that slow, the next saved copies are shown almost at once for a minute.
const SLOW_LINE_TIMEOUT_MS = 300;
const SLOW_LINE_MS = 60 * 1000;
// A live answer that came late waits this long for the page to ask again.
const LATE_MS = 15000;
// Built files (scripts, styles) of older releases are dropped after this.
const BUILT_MAX_AGE_MS = 30 * DAY_MS;
// Read-only API answers worth keeping. src/services/saved.ts names the query each one feeds.
const KEEP = [
  /^\/api\/dashboard\/summary$/,
  /^\/api\/today$/,
  /^\/api\/bills\/soon$/,
  /^\/api\/goals$/,
  /^\/api\/ingest\/transactions$/,
  /^\/api\/dates\/(jar|slips|kept|regulars|year(\/\d+){0,2})$/,
  /^\/api\/joy\/summary$/,
];

/** A file whose name changes whenever its bytes do, so a kept copy is always right (http/headers.rs). */
const isBuilt = (path) =>
  /^\/(joy-)?fonts\//.test(path) ||
  /-[0-9a-z]{8}\.(js|css|svg|png|woff2?)$/.test(path);

self.addEventListener("install", (e) => {
  e.waitUntil(
    Promise.all([caches.open(SHELL), fetch("/index.html")])
      .then(([cache, res]) => {
        if (!res.ok) throw new Error("no page to keep");
        return keepPage(cache, res);
      })
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (e) => {
  e.waitUntil(
    caches
      .keys()
      // Older shells, and everything else: the old fx-* names and the old Joy app's joy-static-* caches.
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k !== SHELL && !k.startsWith(DATA_PREFIX))
            .map((k) => caches.delete(k)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

// The page posts {type: "logout"} so every saved copy goes with the login.
self.addEventListener("message", (e) => {
  if (e.data && e.data.type === "logout") {
    late.clear();
    e.waitUntil(
      caches
        .keys()
        .then((keys) =>
          Promise.all(
            keys
              .filter((k) => k.startsWith(DATA_PREFIX))
              .map((k) => caches.delete(k)),
          ),
        ),
    );
  }
});

async function cacheName(req) {
  // An older login sends a bearer token; a cookie login sends only a harmless session id (the cookie
  // itself is HttpOnly). Either one names this login's saved copies.
  const sid = req.headers.get("x-session-id");
  const auth = req.headers.get("authorization") || (sid ? "sid:" + sid : null);
  if (!auth) return null;
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(auth),
  );
  const hex = [...new Uint8Array(digest)]
    .slice(0, 8)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
  return DATA_PREFIX + hex;
}

async function userCache(req) {
  const name = await cacheName(req);
  return name && caches.open(name);
}

const TOO_SLOW = Symbol("too slow");
let slowAt = 0;
async function orTooSlow(p, ms) {
  const wait = Date.now() - slowAt < SLOW_LINE_MS ? SLOW_LINE_TIMEOUT_MS : ms;
  const res = await Promise.race([
    p,
    new Promise((done) => setTimeout(() => done(TOO_SLOW), Math.min(wait, ms))),
  ]);
  if (res === TOO_SLOW) slowAt = Date.now();
  return res;
}

// When this login last changed something. A copy asked for before that is out of date.
let wroteAt = 0;
// Live answers that landed after a saved copy was shown, for the page to collect once.
const late = new Map();

const savedAt = (res) => Number(res.headers.get("x-joy-saved-at"));

/** The saved copy as an answer the page can tell apart; `slow` when the live one is still coming. */
async function asSaved(saved, slow) {
  const headers = new Headers(saved.headers);
  headers.set("x-joy-offline", "1");
  if (slow) headers.set("x-joy-slow", "1");
  return new Response(await saved.blob(), { status: 200, headers });
}

async function live(req, name, cache, asked) {
  const res = await fetch(req);
  // The login is no longer valid: its saved copies go too.
  if (res.status === 401 && cache) await caches.delete(name);
  // A cache failure must not replace a successful live response with stale data.
  if (cache && res.ok) {
    try {
      const body = await res.clone().blob();
      const headers = new Headers(res.headers);
      // When it was asked for, not when it landed: a change made in between is not in it.
      headers.set("x-joy-saved-at", String(asked));
      await cache.put(req.url, new Response(body, { status: 200, headers }));
    } catch {
      /* the live response remains authoritative */
    }
  }
  return res;
}

async function keptApi(req, e) {
  const name = await cacheName(req);
  const cache = name && (await caches.open(name));
  const key = `${e.clientId} ${name} ${req.url}`;
  const landed = late.get(key);
  late.delete(key);
  if (landed && Date.now() - landed.at < LATE_MS && landed.asked > wroteAt)
    return landed.res;

  const asked = Date.now();
  const answer = live(req, name, cache, asked);
  // Looked up while the request runs. A cache that can't be read is no saved copy.
  let saved = null;
  try {
    saved = cache && (await cache.match(req.url));
  } catch {
    /* as above */
  }
  if (saved && asked - savedAt(saved) >= MAX_AGE_MS) saved = null;
  // Nothing to show meanwhile: a slow answer is still an answer.
  if (!saved) return answer;

  let res;
  try {
    // A copy from before the last change would show the old numbers: wait for the live ones.
    res =
      savedAt(saved) <= wroteAt
        ? await answer
        : await orTooSlow(answer, NETWORK_TIMEOUT_MS);
  } catch {
    return asSaved(saved, false);
  }
  if (res !== TOO_SLOW) return res;

  const tell = async (ok) => {
    const page = await self.clients.get(e.clientId);
    if (page) page.postMessage({ type: "late", url: req.url, ok });
  };
  e.waitUntil(
    answer.then(
      (r) => {
        const ok = r.ok || r.status === 401;
        if (ok) late.set(key, { res: r, asked, at: Date.now() });
        return tell(ok);
      },
      () => tell(false),
    ),
  );
  return asSaved(saved, true);
}

/** Keeps a new index.html, but only once the files it starts with are here too: they open together. */
async function keepPage(cache, res) {
  const copy = res.clone();
  const html = await res.text();
  const files = [...html.matchAll(/(?:src|href)="(\/[^"]+)"/g)]
    .map((m) => m[1])
    .filter(isBuilt);
  await Promise.all(
    files.map(async (f) => {
      if (!(await cache.match(f))) await fetchBuilt(cache, f);
    }),
  );
  await cache.put("/index.html", copy);
}

/** Drops built files kept from long-gone releases. */
async function dropOldBuilt(cache) {
  for (const req of await cache.keys()) {
    if (!isBuilt(new URL(req.url).pathname)) continue;
    const res = await cache.match(req);
    const at = Date.parse((res && res.headers.get("date")) || "");
    if (Date.now() - at > BUILT_MAX_AGE_MS) await cache.delete(req);
  }
}

async function fetchBuilt(cache, req) {
  const res = await fetch(req);
  // A file an older release had answers with the page itself: never keep that under a script's name.
  const page = (res.headers.get("content-type") || "").includes("text/html");
  if (res.ok && !page) await cache.put(req, res.clone()).catch(() => {});
  return res;
}

async function built(req) {
  const cache = await caches.open(SHELL);
  return (await cache.match(req)) || fetchBuilt(cache, req);
}

async function page(e) {
  const cache = await caches.open(SHELL);
  const saved = await cache.match("/index.html");
  const answer = fetch("/index.html");
  // The page kept for next time, whether or not this visit waited for it.
  const keep = answer.then((r) => (r.ok ? r.clone() : null));
  e.waitUntil(
    keep
      .then((r) => r && keepPage(cache, r).then(() => dropOldBuilt(cache)))
      .catch(() => {}),
  );
  if (!saved) return answer;
  const res = await orTooSlow(answer, PAGE_TIMEOUT_MS).catch(() => TOO_SLOW);
  return res !== TOO_SLOW && res.ok ? res : saved;
}

/** Icons, the manifest and the like: the network, or the copy kept from last time. */
async function other(req) {
  const cache = await caches.open(SHELL);
  try {
    const res = await fetch(req);
    if (res.ok) cache.put(req, res.clone()).catch(() => {});
    return res;
  } catch (err) {
    const saved = await cache.match(req);
    if (saved) return saved;
    throw err;
  }
}

self.addEventListener("fetch", (e) => {
  const req = e.request;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;
  if (req.method !== "GET") {
    if (url.pathname.startsWith("/api/")) wroteAt = Date.now();
    return;
  }
  if (url.pathname.startsWith("/api/")) {
    if (KEEP.some((r) => r.test(url.pathname))) e.respondWith(keptApi(req, e));
    return; // everything else on the API goes straight to the network
  }
  if (req.mode === "navigate") {
    e.respondWith(page(e));
    return;
  }
  e.respondWith(isBuilt(url.pathname) ? built(req) : other(req));
});

// Notifications: the server sends a count by kind ("Today: 2 bills."), never names or amounts, so a
// lock screen shows nothing private. Tapping one opens the app on the page it names.
self.addEventListener("push", (e) => {
  let m = {};
  try {
    m = e.data ? e.data.json() : {};
  } catch {
    m = {};
  }
  e.waitUntil(
    self.registration.showNotification(m.title || "joy", {
      body: m.body || "",
      icon: "/icon-192.png",
      badge: "/badge-96.png",
      data: { url: m.url || "/" },
    }),
  );
});

self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  const url = (e.notification.data && e.notification.data.url) || "/";
  e.waitUntil(
    self.clients
      .matchAll({ type: "window", includeUncontrolled: true })
      .then((open) => {
        for (const c of open) {
          if ("focus" in c) {
            if ("navigate" in c) c.navigate(url);
            return c.focus();
          }
        }
        return self.clients.openWindow(url);
      }),
  );
});
