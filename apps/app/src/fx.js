// Cầu nối nhỏ tới trình duyệt: âm thanh, rung, đọc điểm, vẽ thẻ khoe. Mọi tính toán nằm ở Rust (fun.rs).
// Âm thanh tổng hợp tại chỗ nên không cần file nhạc.
(() => {
  if (window.fx) return;
  const still = () => !!document.querySelector(".app.still");
  // Số đếm lên khi vừa hiện. Kết thúc luôn đọc lại data-n nên không lệch với dữ liệu.
  const count = (e) => {
    const end = +e.dataset.n, t = e.firstChild;
    if (still() || !end || !t || t.nodeType !== 3) return;
    const t0 = performance.now(), from = Math.round(end * 0.8);
    const step = (now) => {
      const k = Math.min(1, (now - t0) / 800), v = k === 1 ? e.dataset.n : Math.round(from + (+e.dataset.n - from) * (1 - (1 - k) ** 3));
      t.nodeValue = v;
      if (k < 1 && e.isConnected) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };
  const scan = (n) => { if (n.nodeType === 1) { if (n.dataset.n) count(n); n.querySelectorAll("[data-n]").forEach(count); } };
  new MutationObserver((l) => l.forEach((m) => m.addedNodes.forEach(scan))).observe(document.body, { childList: true, subtree: true });
  scan(document.body);
  // Hiệu ứng lặp nằm ngoài màn hình thì dừng.
  const eye = window.IntersectionObserver && new IntersectionObserver((l) => l.forEach((x) => x.target.toggleAttribute("data-off", !x.isIntersecting)));
  // Khối bấm được mà không phải nút: cho bàn phím và máy đọc màn hình dùng như nút.
  const dress = (n) => {
    if (n.nodeType !== 1) return;
    const all = (q, f) => { if (n.matches(q)) f(n); n.querySelectorAll(q).forEach(f); };
    all(".ledboard, .hero-photo, .tile.play, button.cta, button.big", (e) => eye?.observe(e));
    all("div.click, .gallery .ph", (e) => { if (!e.hasAttribute("tabindex")) { e.tabIndex = 0; e.setAttribute("role", "button"); } });
  };
  new MutationObserver((l) => l.forEach((m) => m.addedNodes.forEach(dress))).observe(document.body, { childList: true, subtree: true });
  dress(document.body);
  document.addEventListener("keydown", (ev) => {
    const e = ev.target, go = ev.key === "Enter" || ev.key === " ";
    if (go && e.matches('div[role="button"]')) { ev.preventDefault(); e.click(); }
    // Enter trong ô nhập một dòng: bấm luôn nút chính của ô đó (đăng nhập, gửi bình luận).
    if (ev.key === "Enter" && !ev.isComposing && e.matches("input:not([type=checkbox], [type=file], [type=range])")) e.closest(".signin, .row")?.querySelector("button.primary:not(:disabled)")?.click();
  });
  // Máy yếu: đo tốc độ vẽ, chậm hẳn thì chuyển sang chế độ nhẹ và nhớ 3 ngày.
  // Lấy khoảng cách khung hình ở giữa (trung vị): máy khựng vài nhịp vì đang nạp dữ liệu thì con số này không đổi,
  // chỉ khi khung nào cũng chậm nó mới cao. Phải chậm ba lần liền, bắt đầu đo khi app đã mở xong được một lúc.
  const root = document.documentElement;
  const mem = (v) => { try { return v ? localStorage.setItem("bmLite", v) : localStorage.getItem("bmLite"); } catch { return 0; } };
  if (Date.now() - mem() < 3 * 864e5) root.classList.add("lite");
  const probe = (left, slow) => setTimeout(() => {
    if (document.hidden || still()) return probe(left, slow);
    const gaps = [], t0 = performance.now();
    let last = 0;
    const f = (t) => {
      if (document.hidden) return probe(left, slow);
      if (last) gaps.push(t - last);
      last = t;
      if (performance.now() - t0 < 1500) return requestAnimationFrame(f);
      slow = (gaps.sort((a, b) => a - b)[gaps.length >> 1] ?? 99) > 38 ? slow + 1 : 0; // 38 ms = 26 hình/giây
      if (slow >= 3) { root.classList.add("lite"); mem(Date.now()); }
      else if (left > 1) probe(left - 1, slow);
    };
    requestAnimationFrame(f);
  }, left === 6 ? 5000 : 2500);
  if (!root.classList.contains("lite")) probe(6, 0);
  // Clip banner: ô nào đang hiện thì phát, ưu tiên ô to, giới hạn số clip chạy cùng lúc cho máy đỡ nóng.
  // Tải nguyên file rồi phát từ bộ nhớ: Safari không phát được video lấy qua service worker, và nhiều ô dùng chung một lần tải.
  {
  const files = new Map(), shown = new Map(), playing = new Map(), bad = new Map();
  const load = (u) => {
    if (!files.has(u)) files.set(u, fetch(u).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject())).then((b) => URL.createObjectURL(new Blob([b], { type: "video/mp4" }))).catch((e) => { files.delete(u); throw e; }));
    return files.get(u);
  };
  const halt = (e) => { const v = playing.get(e); if (v) { v.pause(); v.removeAttribute("src"); v.load(); v.remove(); playing.delete(e); } };
  const start = (e) => {
    const w = e.clientWidth, k = e.dataset.clip, u = "clip/" + k + (e.dataset.wide && w > 760 ? "-w" : w * Math.min(devicePixelRatio, 2) > (innerWidth >= 1000 ? 300 : 440) ? "" : "-s") + ".mp4";
    const old = playing.get(e);
    if (old?.u === u) { if (old.paused && old.src) old.play().catch(() => {}); return; }
    halt(e);
    if (Date.now() - (bad.get(u) || 0) < 15e3) return; // vừa hỏng thì nghỉ, không thử lại dồn dập
    const v = document.createElement("video");
    v.u = u; v.muted = v.loop = v.playsInline = true; v.setAttribute("playsinline", ""); v.setAttribute("muted", ""); v.disableRemotePlayback = true; v.tabIndex = -1; v.className = "clip";
    playing.set(e, v);
    load(u).then((src) => {
      if (playing.get(e) !== v) return;
      v.src = src; e.append(v);
      v.addEventListener("playing", () => v.classList.add("on"), { once: true });
      return v.play();
    }).catch(() => { if (playing.get(e) === v) { bad.set(u, Date.now()); halt(e); } }); // tiết kiệm pin hoặc mất mạng: còn ảnh nền
  };
  // Cuộn mà giật (dưới khoảng 30 hình/giây): chỉ giữ một clip và cho nó nghỉ lúc đang cuộn. Vẫn giật thì sang chế độ nhẹ.
  let ease = 0, roll = 0, before = 0, gaps = [], due;
  const pulse = (t) => {
    if (before) gaps.push(t - before);
    before = t;
    if (gaps.length >= 10) {
      const mid = gaps.sort((a, b) => a - b)[5];
      gaps = [];
      if (mid > 34 && !still() && !root.classList.contains("lite")) { if (++ease > 3) { root.classList.add("lite"); mem(Date.now()); } plan(); }
    }
    if (performance.now() - roll < 180) return requestAnimationFrame(pulse);
    roll = before = 0; if (gaps.length < 4) gaps = [];
    if (ease) plan();
  };
  addEventListener("scroll", () => {
    if (!roll && playing.size) requestAnimationFrame(pulse);
    if (playing.size) roll = performance.now();
    if (ease) for (const v of playing.values()) v.pause();
  }, { passive: true });
  const plan = () => { due ??= setTimeout(() => {
    due = null;
    for (const e of shown.keys()) if (!e.isConnected) shown.delete(e);
    const max = still() || root.classList.contains("lite") || navigator.connection?.saveData ? 0 : ease ? 1 : innerWidth >= 1000 ? 9 : 4;
    const want = [...shown].filter(([e, r]) => r > 0.12 && e.dataset.clip && e.clientHeight > 90).sort((a, b) => b[0].clientWidth * b[0].clientHeight * b[1] - a[0].clientWidth * a[0].clientHeight * a[1]).slice(0, max).map((x) => x[0]);
    for (const e of [...playing.keys()]) if (!want.includes(e)) halt(e);
    if (!(ease && roll)) want.forEach(start);
  }, 120); };
  const gate = window.IntersectionObserver && new IntersectionObserver((l) => { for (const x of l) x.isIntersecting ? shown.set(x.target, x.intersectionRatio) : shown.delete(x.target); plan(); }, { threshold: [0, 0.15, 0.5, 0.9] });
  if (gate) {
    const add = (n) => { if (n.nodeType !== 1) return; if (n.dataset.clip) gate.observe(n); n.querySelectorAll("[data-clip]").forEach((e) => gate.observe(e)); };
    new MutationObserver((l) => { for (const m of l) m.type === "attributes" ? (m.target.dataset.clip ? gate.observe(m.target) : 0) : m.addedNodes.forEach(add); plan(); }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-clip"] });
    add(document.body);
    new MutationObserver(plan).observe(root, { attributes: true, attributeFilter: ["class"] });
    document.addEventListener("click", () => setTimeout(plan, 200)); // nút Chuyển động
    document.addEventListener("visibilitychange", () => { if (!document.hidden) plan(); });
    addEventListener("resize", plan);
  }
  }
  // Thẻ nghiêng theo chuột, chỉ khi có chuột thật.
  if (matchMedia("(hover: hover)").matches) {
    let cur;
    const drop = () => { if (cur) for (const k of ["--rx", "--ry"]) cur.style.removeProperty(k); cur = null; };
    addEventListener("pointermove", (ev) => {
      const e = ev.target.closest?.(".tilt");
      if (e !== cur) drop();
      if (!e || still()) return;
      cur = e;
      const r = e.getBoundingClientRect(), x = (ev.clientX - r.left) / r.width, y = (ev.clientY - r.top) / r.height;
      for (const [k, v] of [["--rx", (0.5 - y) * 13 + "deg"], ["--ry", (x - 0.5) * 13 + "deg"], ["--mx", x * 100 + "%"], ["--my", y * 100 + "%"]]) e.style.setProperty(k, v);
    }, { passive: true });
    document.addEventListener("pointerleave", drop);
  }
  let ac, file, url;
  const audio = () => {
    ac ??= new (window.AudioContext || window.webkitAudioContext)();
    if (ac.state !== "running") ac.resume();
    return ac;
  };
  const tone = (f, t, d, v = 0.18, type = "triangle") => {
    const a = audio(), o = a.createOscillator(), g = a.createGain(), s = a.currentTime + t;
    o.type = type; o.frequency.value = f;
    g.gain.setValueAtTime(0.0001, s);
    g.gain.exponentialRampToValueAtTime(v, s + 0.012);
    g.gain.exponentialRampToValueAtTime(0.0001, s + d);
    o.connect(g).connect(a.destination); o.start(s); o.stop(s + d + 0.03);
  };
  // Tiếng vợt chạm cầu: tiếng nổ ngắn lọc dải cao.
  const hit = () => {
    const a = audio(), n = a.sampleRate * 0.07, b = a.createBuffer(1, n, a.sampleRate), d = b.getChannelData(0);
    for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * Math.exp(-i / (n * 0.16));
    const s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain();
    s.buffer = b; f.type = "bandpass"; f.frequency.value = 1900; f.Q.value = 1.1; g.gain.value = 0.9;
    s.connect(f).connect(g).connect(a.destination); s.start();
    tone(320, 0, 0.06, 0.22, "sine");
  };
  const tunes = {
    hit,
    undo: () => tone(240, 0, 0.12, 0.14, "sine"),
    game: () => [523, 659, 784].forEach((f, i) => tone(f, i * 0.11, 0.26)),
    win: () => [523, 659, 784, 1047, 784, 1047].forEach((f, i) => { tone(f, i * 0.13, i > 4 ? 0.8 : 0.24); tone(f / 2, i * 0.13, 0.24, 0.1); }),
    tier: () => [392, 523, 659, 784, 1047, 1319].forEach((f, i) => { tone(f, i * 0.1, 0.9, 0.12); tone(f * 1.5, i * 0.1 + 0.05, 0.6, 0.05, "sine"); }),
  };
  const shake = { hit: 25, game: [40, 60, 40], win: [60, 60, 60, 60, 160], tier: [40, 40, 200] };

  const voices = () => new Promise((ok) => {
    if (!window.speechSynthesis) return ok([]);
    const v = speechSynthesis.getVoices();
    if (v.length) return ok(v);
    speechSynthesis.onvoiceschanged = () => ok(speechSynthesis.getVoices());
    setTimeout(() => ok(speechSynthesis.getVoices()), 1200);
  });
  const viet = (v) => v.find((x) => x.lang.toLowerCase().startsWith("vi"));

  // ───── Vẽ thẻ ─────
  const W = 1080, H = 1350, INK = "#0d2230", GOLD = "#ffdc1f", MAT = "#077a4e";
  // Lấy ảnh qua đúng lớp CSS của app nên web (file) và bản cài (nhúng) chạy như nhau.
  const photo = async (key) => {
    const e = document.createElement("div");
    e.className = "ph-" + key; e.style.display = "none"; document.body.append(e);
    const s = getComputedStyle(e), src = s.backgroundImage.slice(4, -1).replace(/^["']|["']$/g, "");
    const [x, y] = s.backgroundPosition.split(" ").map(parseFloat); e.remove();
    const im = new Image(); im.src = src; await im.decode();
    return { im, x: x / 100, y: y / 100 };
  };
  const cover = (g, p, x, y, w, h) => {
    const k = Math.max(w / p.im.width, h / p.im.height), sw = w / k, sh = h / k;
    g.drawImage(p.im, (p.im.width - sw) * p.x, (p.im.height - sh) * p.y, sw, sh, x, y, w, h);
  };
  const text = (g, s, x, y, size, { color = "#fff", align = "left", max = 9999, weight = 800 } = {}) => {
    g.fillStyle = color; g.textAlign = align;
    do { g.font = `${weight} ${size}px Saira, sans-serif`; size -= 2; } while (g.measureText(s).width > max && size > 16);
    g.fillText(s, x, y);
    return g.measureText(s).width;
  };
  const fade = (g, x, y, w, h, color) => {
    const q = g.createLinearGradient(0, y, 0, y + h);
    q.addColorStop(0, color + "00"); q.addColorStop(1, color + "f2");
    g.fillStyle = q; g.fillRect(x, y, w, h);
  };
  const box = (g, x, y, w, h, r, color) => { g.fillStyle = color; g.beginPath(); g.roundRect(x, y, w, h, r); g.fill(); };
  const start = async () => {
    await Promise.all([600, 800].flatMap((w) => ["Aa1", "ạếđ"].map((t) => document.fonts.load(`${w} 40px Saira`, t))));
    const c = document.createElement("canvas"); c.width = W; c.height = H;
    const g = c.getContext("2d");
    cover(g, await photo("arena"), 0, 0, W, H);
    g.fillStyle = MAT + "d9"; g.fillRect(0, 0, W, H);
    const w = text(g, "Badminton", 48, 88, 54); text(g, "AI", 62 + w, 88, 54, { color: GOLD });
    return [c, g];
  };
  const finish = async (c, g, credit) => {
    // Ghi nguồn ảnh đầy đủ, xuống dòng khi dài (đánh đôi có tới 5 ảnh).
    g.font = "600 19px Saira, sans-serif";
    const lines = [""];
    for (const part of credit.split(", ")) {
      const last = lines[lines.length - 1], next = last ? last + ", " + part : part;
      if (last && g.measureText(next).width > W - 80) lines.push(part); else lines[lines.length - 1] = next;
    }
    lines.forEach((l, i) => text(g, l, W / 2, H - 16 - (lines.length - 1 - i) * 25, 19, { align: "center", max: W - 60, weight: 600, color: "#dff7ec" }));
    const blob = await new Promise((r) => c.toBlob(r, "image/jpeg", 0.9));
    file = new File([blob], "badminton-ai.jpg", { type: "image/jpeg" });
    if (url) URL.revokeObjectURL(url);
    return (url = URL.createObjectURL(blob));
  };

  window.fx = {
    play(n) {
      try { tunes[n](); } catch {}
      try { if (shake[n]) navigator.vibrate?.(shake[n]); } catch {}
    },
    async hasVoice() { return !!viet(await voices()); },
    async say(t) {
      const v = viet(await voices());
      if (!v) return;
      speechSynthesis.cancel();
      const u = new SpeechSynthesisUtterance(t);
      u.voice = v; u.lang = v.lang; u.rate = 1.05;
      speechSynthesis.speak(u);
    },
    async match(d) {
      const [c, g] = await start(), top = 130, h = 800, cut = 70;
      text(g, d.label, W - 48, 86, 34, { align: "right", weight: 600 });
      for (const [i, team] of d.teams.entries()) {
        g.save(); g.beginPath();
        if (!i) { g.moveTo(0, top); g.lineTo(W / 2 + cut - 7, top); g.lineTo(W / 2 - cut - 7, top + h); g.lineTo(0, top + h); }
        else { g.moveTo(W / 2 + cut + 7, top); g.lineTo(W, top); g.lineTo(W, top + h); g.lineTo(W / 2 - cut + 7, top + h); }
        g.clip();
        const x0 = i ? W / 2 - cut : 0, w = (W / 2 + cut) / team.p.length;
        for (const [j, p] of team.p.entries()) {
          const x = x0 + j * w;
          cover(g, await photo(p.ph), x, top, w, h);
          fade(g, x, top + h * 0.45, w, h * 0.55, i ? "#a80f45" : "#0c3aa0");
        }
        if (!team.win) { g.globalCompositeOperation = "saturation"; g.fillStyle = "#888"; g.fillRect(0, top, W, h); g.globalCompositeOperation = "source-over"; }
        // Tên nằm trong phần không bị đường chéo cắt.
        const nx = i ? W / 2 - cut + 34 : 24, nw = (W / 2 - (i ? 10 : cut) - 34) / team.p.length;
        for (const [j, p] of team.p.entries()) {
          const x = nx + (j + 0.5) * nw;
          text(g, p.n, x, top + h - 92, team.p.length > 1 ? 62 : 96, { align: "center", max: nw - 14 });
          if (p.d) text(g, p.d, x, top + h - 36, 42, { align: "center", weight: 600, max: nw });
        }
        g.restore();
      }
      box(g, W / 2 - 150, top + 270, 300, 170, 22, "#fff");
      text(g, d.sets, W / 2, top + 402, 140, { color: INK, align: "center" });
      g.fillStyle = GOLD; g.fillRect(0, top + h, W, 132);
      text(g, d.title, W / 2, top + h + 94, 80, { color: INK, align: "center", max: W - 80 });
      const n = d.games.length, w = 280, x = (W - n * w - (n - 1) * 24) / 2;
      d.games.forEach((s, i) => {
        box(g, x + i * (w + 24), 1096, w, 168, 18, "#fff");
        text(g, "Ván " + (i + 1), x + i * (w + 24) + w / 2, 1142, 30, { color: "#52666f", align: "center", weight: 600 });
        text(g, s, x + i * (w + 24) + w / 2, 1232, 84, { color: INK, align: "center", max: w - 30 });
      });
      return finish(c, g, d.credit);
    },
    async player(d) {
      const [c, g] = await start(), top = 130, h = 700;
      text(g, d.tier, W - 48, 86, 38, { align: "right" });
      g.save(); g.beginPath(); g.rect(0, top, W, h); g.clip();
      cover(g, await photo(d.ph), 0, top, W, h);
      fade(g, 0, top + h * 0.42, W, h * 0.58, "#0b1c28"); g.restore();
      text(g, d.name, 54, top + h - (d.motto ? 92 : 44), 170, { max: W - 110 });
      if (d.motto) text(g, d.motto, 56, top + h - 34, 40, { weight: 600, max: W - 110 });
      g.fillStyle = "#fff"; g.fillRect(0, top + h, W, 460);
      g.fillStyle = d.accent; g.fillRect(0, top + h, W, 12);
      text(g, d.elo, 54, 1000, 150, { color: INK, max: 380 });
      text(g, d.kind, 58, 1050, 36, { color: "#52666f", weight: 600 });
      d.stats.forEach(([v, k], i) => {
        text(g, v, 58 + i * 165, 1170, 66, { color: INK, max: 150 });
        text(g, k, 58 + i * 165, 1212, 28, { color: "#52666f", weight: 600, max: 155 });
      });
      const cx = 800, cy = 1056, R = 128, at = (i, r) => { const a = ((i * 60 - 90) * Math.PI) / 180; return [cx + Math.cos(a) * r, cy + Math.sin(a) * r]; };
      g.fillStyle = "#e6f3ed"; g.beginPath(); g.arc(cx, cy, R, 0, 7); g.fill();
      g.lineWidth = 2; g.strokeStyle = "#b5cfc3";
      for (let i = 0; i < 6; i++) { g.beginPath(); g.moveTo(cx, cy); g.lineTo(...at(i, R)); g.stroke(); }
      const pts = d.axes.map((v, i) => (v == null ? null : at(i, (R * v) / 100))).filter(Boolean);
      if (pts.length > 1) {
        g.beginPath(); pts.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p))); g.closePath();
        g.fillStyle = d.accent + "70"; g.fill(); g.lineWidth = 6; g.strokeStyle = d.accent; g.stroke();
      }
      g.lineWidth = 7; g.strokeStyle = d.accent; g.beginPath(); g.arc(cx, cy, R, 0, 7); g.stroke();
      d.labels.forEach((l, i) => {
        const [x, y] = at(i, R + 20), align = i % 3 === 0 ? "center" : i < 3 ? "left" : "right", dy = i === 0 ? -6 : i === 3 ? 28 : 10;
        text(g, `${l} ${d.axes[i] ?? "–"}`, x, y + dy, 28, { color: INK, align, weight: 600, max: 150 });
      });
      text(g, d.note, cx, 1272, 24, { color: "#52666f", align: "center", weight: 600 });
      return finish(c, g, d.credit);
    },
    save() {
      const a = document.createElement("a"); a.href = url; a.download = file.name; a.click();
    },
    // Trả về false nếu máy không có bảng chia sẻ (khi đó lưu ảnh).
    async send() {
      if (!navigator.canShare?.({ files: [file] })) { this.save(); return false; }
      try { await navigator.share({ files: [file] }); } catch (e) { if (e.name !== "AbortError") { this.save(); return false; } }
      return true;
    },
  };
})();
