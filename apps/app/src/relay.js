// Giữ kết nối tới các trạm chuyển tin. Chỉ chuyển khung chữ qua lại; mã hoá và luật nằm ở Rust (sync::relay).
// Cả nhóm hay chung một WiFi, trạm đếm theo địa chỉ mạng, nên không bao giờ nối dồn dập.
const list = await dioxus.recv(); // [địa chỉ, số giây còn phải nghỉ]
// Chỉ một bản được chạy: bản mới dừng bản cũ.
window.bmRelayStop?.();
const stop = new AbortController(), once = { signal: stop.signal };
const relays = list.map(([url, s]) => ({ url, rest: Date.now() + s * 1000, last: 0, fails: 0, sock: null, up: 0, timer: 0 }));
const emit = (r, what, data = "") => dioxus.send([relays.indexOf(r), what, data]);
// Hẹn nối: không sớm hơn giờ trạm bắt nghỉ, và cách lần nối trước ít nhất 3 giây.
function plan(r, ms) {
  clearTimeout(r.timer);
  if (stop.signal.aborted) return;
  r.timer = setTimeout(() => dial(r), Math.max(ms, r.rest - Date.now(), r.last + 3000 - Date.now()));
}
function drop(r) {
  clearTimeout(r.timer);
  const w = r.sock;
  r.sock = null;
  if (!w) return;
  try { w.close(); } catch {}
  emit(r, "close");
}
function dial(r) {
  drop(r);
  r.last = Date.now();
  let w;
  try { w = new WebSocket(r.url); } catch { return; }
  r.sock = w;
  r.up = 0;
  const mine = () => r.sock === w;
  w.onopen = () => { if (mine()) { r.up = Date.now(); emit(r, "open"); } };
  w.onmessage = e => { if (mine() && typeof e.data === "string") emit(r, "msg", e.data); };
  w.onclose = () => {
    if (!mine()) return;
    drop(r);
    // Thử lại thưa dần: 2, 4, 8… giây, lệch ngẫu nhiên. Trạm nhận rồi cắt ngay cũng tính là hỏng.
    // Còn trạm khác đang nối thì trạm này chờ được tới 5 phút.
    r.fails = r.up && Date.now() - r.up > 30000 ? 1 : r.fails + 1;
    const cap = relays.some(x => x.sock?.readyState === 1) ? 300 : 30;
    plan(r, Math.min(cap, 2 ** r.fails) * (500 + Math.random() * 1000));
  };
}
// Nối lần lượt, thứ tự ngẫu nhiên: 9 máy cùng có mạng lại thì không đổ vào một trạm cùng lúc.
function all() {
  relays.map(r => [Math.random(), r]).sort((a, b) => a[0] - b[0]).forEach(([x, r], k) => { drop(r); r.fails = 0; plan(r, (k + x) * 300); });
}
all();
// Điện thoại cắt mạng khi app ở nền mà không báo: mở lại app thì nối lại ngay.
let away = Date.now();
document.addEventListener("visibilitychange", () => {
  if (document.hidden) away = Date.now();
  else if (Date.now() - away > 20000) all();
  else relays.forEach(r => { if (r.sock?.readyState !== 1) plan(r, 0); });
}, once);
window.addEventListener("online", all, once);
const beat = setInterval(() => dioxus.send([0, "tick", ""]), 1000);
window.bmRelayStop = () => {
  stop.abort();
  clearInterval(beat);
  relays.forEach(r => { clearTimeout(r.timer); const w = r.sock; r.sock = null; try { w?.close(); } catch {} });
};
while (!stop.signal.aborted) {
  const [i, frame] = await dioxus.recv(), r = relays[i];
  // "!n": Rust thấy trạm cấm hoặc đường truyền chết, đóng lại và n giây sau mới nối.
  if (frame[0] === "!") { const s = +frame.slice(1); drop(r); r.rest = Date.now() + s * 1000; plan(r, 0); }
  else if (r.sock?.readyState === 1) r.sock.send(frame);
}
