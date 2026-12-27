// Giữ kết nối tới các trạm chuyển tin. Chỉ chuyển khung chữ qua lại; mã hoá và luật nằm ở Rust (sync::relay).
const urls = await dioxus.recv();
// Chỉ một bản được chạy: bản mới dừng bản cũ.
window.bmRelayStop?.();
const stop = new AbortController(), once = { signal: stop.signal };
const socks = [], wait = [];
function dial(i) {
  clearTimeout(wait[i]?.t);
  if (stop.signal.aborted) return;
  const old = socks[i];
  socks[i] = null;
  try { old?.close(); } catch {}
  let w;
  try { w = new WebSocket(urls[i]); } catch { return; }
  socks[i] = w;
  const mine = () => socks[i] === w;
  w.onopen = () => { if (mine()) { wait[i] = { n: 0 }; dioxus.send([i, "open", ""]); } };
  w.onmessage = e => { if (mine() && typeof e.data === "string") dioxus.send([i, "msg", e.data]); };
  w.onclose = () => {
    if (!mine()) return;
    const n = (wait[i]?.n ?? 0) + 1;
    dioxus.send([i, "close", ""]);
    // Thử lại thưa dần: 2, 4, 8… tối đa 60 giây.
    wait[i] = { n, t: setTimeout(() => dial(i), Math.min(60, 2 ** n) * 1000) };
  };
}
const all = () => urls.forEach((_, i) => dial(i));
all();
// Điện thoại cắt mạng khi app ở nền mà không báo: mở lại app thì nối lại ngay.
let away = Date.now();
document.addEventListener("visibilitychange", () => {
  if (document.hidden) away = Date.now();
  else if (Date.now() - away > 20000) all();
  else urls.forEach((_, i) => { if (socks[i]?.readyState !== 1) dial(i); });
}, once);
window.addEventListener("online", all, once);
const beat = setInterval(() => dioxus.send([0, "tick", ""]), 1000);
window.bmRelayStop = () => {
  stop.abort();
  clearInterval(beat);
  urls.forEach((_, i) => { clearTimeout(wait[i]?.t); const w = socks[i]; socks[i] = null; try { w?.close(); } catch {} });
};
while (!stop.signal.aborted) {
  const [i, frame] = await dioxus.recv();
  if (socks[i]?.readyState === 1) socks[i].send(frame);
}
