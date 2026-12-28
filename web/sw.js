// Mở được cả khi không có mạng. FILES (đường dẫn → mã băm) và VERSION do web/build.sh điền vào.
const VERSION = "bm-__VERSION__";
const FILES = __FILES__;
const SCOPE = new URL(self.registration.scope).pathname;
// Ảnh nền và ảnh động nặng gần gấp ba phần lõi mà thiếu vẫn dùng được app: tải sau, khi app đã mở.
const later = (p) => /^(photo|art|clip)\//.test(p);
// Hai file phải cùng một bản: đúng địa chỉ trang đã tải để lấy lại từ bộ nhớ đệm, khỏi tải hai lần.
const addr = (p) => (/^app(_bg)?\.\w+$/.test(p) ? `${p}?v=${VERSION.slice(3)}` : p);
// Tên miền github.io dùng chung với trang khác: chỉ đụng vào bộ nhớ của app này (bản cũ đặt tên 16 chữ số).
const legacy = (k) => /^[0-9a-f]{16}$/.test(k);
const others = async () => (await caches.keys()).filter((k) => k !== VERSION && (legacy(k) || k.startsWith("bm-")));

async function same(res, p) {
  const h = new Uint8Array(await crypto.subtle.digest("SHA-256", await res.clone().arrayBuffer()));
  return [...h.slice(0, 8)].map((x) => x.toString(16).padStart(2, "0")).join("") === FILES[p];
}
/** Chép file từ bản cũ khi nội dung không đổi. */
async function reuse(c, p) {
  for (const k of await others()) {
    const r = await (await caches.open(k)).match(p, { ignoreSearch: true });
    if (r && (await same(r, p))) return await c.put(p, r), true;
  }
}
/** Tải và chỉ cất khi đúng mã băm, nên không bao giờ trộn file của hai bản. */
async function load(c, p) {
  for (const cache of ["force-cache", "reload"]) {
    const r = await fetch(addr(p), { cache });
    if (r.ok && (await same(r, p))) return await c.put(p, r.clone()), r;
  }
  throw new Error("chưa có đúng bản của " + p);
}

self.addEventListener("install", (e) => {
  e.waitUntil((async () => {
    const c = await caches.open(VERSION), old = await others();
    await Promise.all(Object.keys(FILES).map(async (p) => (await reuse(c, p)) || later(p) || (await load(c, p))));
    // Bản mới đợi trang gọi mới lên thay (xem index.html). Trang đời cũ không biết gọi nên lên luôn.
    if (old.some(legacy)) await self.skipWaiting();
  })());
});
self.addEventListener("activate", (e) => {
  e.waitUntil((async () => {
    for (const k of await others()) await caches.delete(k);
    await self.clients.claim();
  })());
});

const busy = new Map(); // ảnh đang tải, để trang và phần nạp sẵn không tải trùng
function get(c, p) {
  if (!busy.has(p)) busy.set(p, load(c, p).finally(() => busy.delete(p)));
  return busy.get(p).then((r) => r.clone());
}
self.addEventListener("message", (e) => {
  if (e.data === "skip") self.skipWaiting();
  // "fill": nạp nốt ảnh, lần lượt từng cái. "fill-light" (máy bật tiết kiệm dữ liệu): bỏ ảnh động.
  if (/^fill/.test(e.data)) e.waitUntil((async () => {
    const c = await caches.open(VERSION);
    for (const p of Object.keys(FILES).filter(later).sort().reverse()) {
      if (p.startsWith("clip/")) continue; // clip nặng: chỉ cất cái nào đã xem
      if (e.data === "fill-light" && p.startsWith("art/")) continue;
      if (!(await c.match(p))) try { await get(c, p); } catch { return; }
    }
  })());
});
self.addEventListener("fetch", (e) => {
  const u = new URL(e.request.url);
  if (e.request.method !== "GET" || u.origin !== location.origin || !u.pathname.startsWith(SCOPE)) return;
  const p = u.pathname.slice(SCOPE.length) || "index.html";
  if (!(p in FILES)) return;
  e.respondWith((async () => {
    const c = await caches.open(VERSION), hit = await c.match(p);
    if (hit) return hit;
    if (later(p)) try { return await get(c, p); } catch {}
    return fetch(e.request);
  })());
});
