// WebRTC nối thẳng hai máy cùng WiFi. Không STUN/TURN, không server báo hiệu: "mã mời" và
// "mã trả lời" được chuyển bằng QR (hoặc dán). Mã chỉ chứa phần tối thiểu của SDP cho gọn.

const b64 = (hex) => btoa(String.fromCharCode(...hex.split(":").map((h) => parseInt(h, 16))));
const unb64 = (s) => [...atob(s)].map((c) => c.charCodeAt(0).toString(16).padStart(2, "0").toUpperCase()).join(":");

function pack(kind, sdp) {
  const get = (re) => (sdp.match(re) || [])[1] || "";
  const cands = [...sdp.matchAll(/^a=candidate:\S+ 1 udp \d+ (\S+) (\d+) typ host/gim)].map((m) => m[1] + "," + m[2]);
  // Mã càng ngắn càng dễ quét: ưu tiên địa chỉ IPv4 trong nhà, rồi tên .local, bỏ bớt phần thừa.
  const rank = (c) => /^(192\.168|10|172\.(1[6-9]|2\d|3[01]))\./.test(c) ? 0 : /\.local,/.test(c) ? 1 : 2;
  cands.sort((a, b) => rank(a) - rank(b));
  if (!cands.length) throw new Error("Không thấy mạng WiFi. Hãy nối WiFi rồi thử lại.");
  return ["BM1" + kind, get(/^a=ice-ufrag:(.*?)\r?$/m), get(/^a=ice-pwd:(.*?)\r?$/m),
    b64(get(/^a=fingerprint:sha-256 (.*?)\r?$/im)), [...new Set(cands)].slice(0, 3).join(";")].join("|");
}

function unpack(kind, code) {
  const [tag, ufrag, pwd, fp, cands] = code.trim().split("|");
  if (tag !== "BM1" + kind || !cands) {
    throw new Error(tag === "BM1O" ? "Đây là mã mời, cần quét mã trả lời trên máy kia."
      : tag === "BM1A" ? "Đây là mã trả lời, cần quét mã mời trên máy kia." : "Không phải mã kết nối Badminton AI.");
  }
  if (!/^[\w+/=-]+$/.test(ufrag + pwd + fp) || !/^[\w.:,;-]+$/.test(cands)) throw new Error("Mã kết nối bị hỏng.");
  return ["v=0", "o=- 1 2 IN IP4 127.0.0.1", "s=-", "t=0 0", "a=group:BUNDLE 0",
    "m=application 9 UDP/DTLS/SCTP webrtc-datachannel", "c=IN IP4 0.0.0.0", "a=ice-ufrag:" + ufrag, "a=ice-pwd:" + pwd,
    "a=fingerprint:sha-256 " + unb64(fp), "a=setup:" + (kind === "O" ? "actpass" : "active"), "a=mid:0",
    "a=sctp-port:5000", "a=max-message-size:262144",
    ...cands.split(";").map((c, i) => { const [ip, port] = c.split(","); return `a=candidate:${i + 1} 1 udp ${2122260223 - i} ${ip} ${port} typ host`; }),
    ""].join("\r\n");
}

export class BmLink {
  constructor() {
    this.pc = new RTCPeerConnection({ iceServers: [] });
    this.inbox = []; this.waiting = null; this.dead = null;
    this.opened = new Promise((ok, bad) => { this.ok = ok; this.bad = bad; });
    this.opened.catch(() => {});
    this.pc.onconnectionstatechange = () => {
      if (this.pc.connectionState === "failed") this.fail("Không nối được hai máy. Hãy kiểm tra cả hai cùng một WiFi.");
    };
  }
  fail(msg) {
    if (this.dead) return;
    this.dead = new Error(msg);
    this.bad(this.dead);
    if (this.waiting) { this.waiting[1](this.dead); this.waiting = null; }
    this.pc.close();
  }
  use(dc) {
    this.dc = dc; dc.binaryType = "arraybuffer";
    dc.onopen = () => this.ok();
    dc.onclose = () => this.fail("Đã ngắt kết nối");
    dc.onmessage = (e) => {
      const d = new Uint8Array(e.data);
      if (this.waiting) { this.waiting[0](d); this.waiting = null; } else this.inbox.push(d);
    };
  }
  async gathered() {
    if (this.pc.iceGatheringState !== "complete") {
      await Promise.race([new Promise((ok) => { this.pc.onicegatheringstatechange = () => this.pc.iceGatheringState === "complete" && ok(); }),
        new Promise((ok) => setTimeout(ok, 3000))]);
    }
    return this.pc.localDescription.sdp;
  }
  async offer() {
    this.use(this.pc.createDataChannel("bm"));
    await this.pc.setLocalDescription(await this.pc.createOffer());
    return pack("O", await this.gathered());
  }
  async answer(code) {
    this.pc.ondatachannel = (e) => this.use(e.channel);
    await this.pc.setRemoteDescription({ type: "offer", sdp: unpack("O", code) });
    await this.pc.setLocalDescription(await this.pc.createAnswer());
    return pack("A", await this.gathered());
  }
  async finish(code) { await this.pc.setRemoteDescription({ type: "answer", sdp: unpack("A", code) }); }
  async ready() { await this.opened; }
  async send(data) {
    if (this.dead) throw this.dead;
    const copy = data.slice();
    while (this.dc.bufferedAmount > 1 << 20) {
      await new Promise((ok) => setTimeout(ok, 20));
      if (this.dead) throw this.dead;
    }
    this.dc.send(copy);
  }
  recv() {
    if (this.inbox.length) return Promise.resolve(this.inbox.shift());
    if (this.dead) return Promise.reject(this.dead);
    return new Promise((ok, bad) => { this.waiting = [ok, bad]; });
  }
  close() { this.fail("Đã ngắt kết nối"); }
}

let stream = null;
/** Xin camera. Cũng cần cho bên hiện mã: Safari chỉ cho biết địa chỉ WiFi thật khi đã có quyền camera. */
export async function bm_camera() {
  if (stream) return;
  stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment", width: { ideal: 1280 } }, audio: false });
}
export async function bm_show(id) {
  const v = document.getElementById(id);
  if (!v || !stream) return;
  if (v.srcObject !== stream) { v.srcObject = stream; await v.play().catch(() => {}); }
}
const canvas = document.createElement("canvas");
/** Một khung hình xám: [rộng, cao, dữ liệu] hoặc null khi camera chưa sẵn sàng. */
export function bm_frame(id) {
  const v = document.getElementById(id);
  if (!v || !v.videoWidth) return null;
  const k = Math.min(1, 1000 / Math.max(v.videoWidth, v.videoHeight));
  const w = canvas.width = Math.round(v.videoWidth * k), h = canvas.height = Math.round(v.videoHeight * k);
  const g = canvas.getContext("2d", { willReadFrequently: true });
  g.drawImage(v, 0, 0, w, h);
  const px = g.getImageData(0, 0, w, h).data, out = new Uint8Array(w * h);
  for (let i = 0; i < out.length; i++) out[i] = (px[4 * i] * 3 + px[4 * i + 1] * 6 + px[4 * i + 2]) / 10;
  return [w, h, out];
}
export function bm_camera_off() { stream?.getTracks().forEach((t) => t.stop()); stream = null; }
export async function bm_copy(t) { await navigator.clipboard.writeText(t); }
let awake = false;
/** Giữ màn hình sáng khi đang nối (tắt màn hình là mất kết nối). Máy cũ không hỗ trợ thì thôi. */
export function bm_awake() {
  if (awake || !navigator.wakeLock) return;
  awake = true;
  const ask = () => document.visibilityState === "visible" && navigator.wakeLock.request("screen").catch(() => {});
  document.addEventListener("visibilitychange", ask);
  ask();
}
/** iPhone đang mở trong tab Safari (chưa thêm vào màn hình chính). */
export function bm_needs_install() {
  const ios = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
  return ios && !navigator.standalone;
}
