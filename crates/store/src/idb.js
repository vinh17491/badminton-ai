// Kho khoá → giá trị trong IndexedDB. Các lệnh ghi chạy nền nhưng giữ đúng thứ tự gọi.
let db = null;
let lastError;

const wrap = (r) => new Promise((ok, bad) => { r.onsuccess = () => ok(r.result); r.onerror = () => bad(r.error); });

export async function bm_open() {
  const req = indexedDB.open("badminton-ai", 1);
  req.onupgradeneeded = () => req.result.createObjectStore("kv");
  db = await wrap(req);
  try { await navigator.storage?.persist?.(); } catch (_) {}
  const os = db.transaction("kv").objectStore("kv");
  const [k, v] = await Promise.all([wrap(os.getAllKeys()), wrap(os.getAll())]);
  return k.map((key, i) => [key, v[i]]);
}

// Gộp mọi lệnh ghi của một thao tác vào MỘT giao dịch: được ghi đủ hoặc không gì cả, và nhanh
// (tắt app ngay sau khi bấm không để lại dữ liệu dở dang).
let queue = [];
function flush() {
  const ops = queue;
  queue = [];
  try {
    const tx = db.transaction("kv", "readwrite", { durability: "strict" });
    const os = tx.objectStore("kv");
    for (const f of ops) f(os);
    tx.onabort = tx.onerror = () => { lastError = String(tx.error || "ghi thất bại"); };
    tx.commit?.();
  } catch (e) { lastError = String(e); }
}
function write(f) {
  if (!queue.length) queueMicrotask(flush);
  queue.push(f);
}
export const bm_put = (k, v) => write((s) => s.put(v, k));
export const bm_del = (k) => write((s) => s.delete(k));
export const bm_error = () => lastError;
