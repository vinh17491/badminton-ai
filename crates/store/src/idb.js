// Kho khoá → giá trị trong IndexedDB. Các lệnh ghi chạy nền nhưng giữ đúng thứ tự gọi.
// Ghi hỏng (hết chỗ, trình duyệt cắt kho khi app ở nền) thì GIỮ LẠI và thử tiếp, không bỏ.
let db = null;
let lastError;

const wrap = (r) => new Promise((ok, bad) => { r.onsuccess = () => ok(r.result); r.onerror = () => bad(r.error); });

async function connect() {
  const req = indexedDB.open("badminton-ai", 1);
  req.onupgradeneeded = () => req.result.createObjectStore("kv");
  const d = await wrap(req);
  // iPhone hay cắt kho khi app nằm nền: lần ghi sau sẽ tự mở lại.
  d.onclose = () => { if (db === d) db = null; };
  return d;
}

export async function bm_open() {
  db = await connect();
  try { await navigator.storage?.persist?.(); } catch (_) {}
  const os = db.transaction("kv").objectStore("kv");
  const [k, v] = await Promise.all([wrap(os.getAllKeys()), wrap(os.getAll())]);
  return k.map((key, i) => [key, v[i]]);
}

// Gộp mọi lệnh ghi của một thao tác vào MỘT giao dịch: được ghi đủ hoặc không gì cả, và nhanh
// (tắt app ngay sau khi bấm không để lại dữ liệu dở dang).
function commit(ops) {
  return new Promise((ok, bad) => {
    const tx = db.transaction("kv", "readwrite", { durability: "strict" });
    const os = tx.objectStore("kv");
    tx.oncomplete = ok;
    tx.onabort = tx.onerror = () => bad(tx.error || new Error("ghi thất bại"));
    for (const [k, v] of ops) v === undefined ? os.delete(k) : os.put(v, k);
    tx.commit?.();
  });
}

let queue = [], busy = false, timer = null;
async function flush() {
  if (busy) return;
  busy = true;
  clearTimeout(timer);
  while (queue.length) {
    // Cùng một khoá thì chỉ cần lệnh cuối.
    const ops = [...new Map(queue.map((o) => [o[0], o])).values()];
    queue = [];
    try {
      if (!db) db = await connect();
      await commit(ops);
      lastError = undefined;
    } catch (e) {
      // Kho bị cắt: mở lại rồi thử ngay một lần. Hết chỗ: thử từng lệnh nhỏ trước để trận đấu vẫn vào được.
      const left = [];
      let why = e;
      try { db?.close(); } catch (_) {}
      db = null;
      for (const op of ops.sort((a, b) => size(a) - size(b))) {
        try { db ??= await connect(); await commit([op]); } catch (x) { why = x; left.push(op); }
      }
      queue = [...left, ...queue];
      lastError = left.length ? String(why) : undefined;
      if (left.length) { timer = setTimeout(flush, 5000); break; }
    }
  }
  busy = false;
}
const size = ([, v]) => typeof v === "string" ? v.length : v?.byteLength ?? 0;
let soon = false;
function write(k, v) {
  queue.push([k, v]);
  if (soon) return;
  soon = true;
  queueMicrotask(() => { soon = false; flush(); });
}
export const bm_put = (k, v) => write(k, v);
export const bm_del = (k) => write(k, undefined);
export const bm_error = () => lastError;
