// Chuông thông báo lỗi: gom mọi lỗi vào một chỗ, gắn nhãn menu + loại lỗi, thay cho thông báo đỏ nhảy thẳng lên giao diện.
// Lưu trong sessionStorage: giữ qua lần tải lại giao diện, mở lại app thì sạch.
(() => {
  "use strict";
  const { t } = window.I18N;
  const KEY = "notify.v1";
  const MAX = 100;
  const PAGES = { accounts: "Tài khoản", hosts: "SSH host", deploy: "Deployment", backup: "Kho lưu trữ", stats: "Hiệu năng", settings: "Cài đặt", about: "Giới thiệu" };
  // [mẫu nhận dạng, tên loại lỗi, gợi ý xử lý]
  const KINDS = [
    [/\b403\b|không có quyền|forbidden/i, "Không có quyền", "Tài khoản hoặc token chưa đủ quyền cho thao tác này. Kiểm tra lại quyền của token."],
    [/permission denied|authentication failed|\b401\b|token sai|hết hạn|sai mật khẩu|access denied|bad credentials/i, "Sai thông tin đăng nhập", "Kiểm tra lại tên đăng nhập, mật khẩu/token hoặc SSH key của tài khoản."],
    [/\b429\b|giới hạn số lần|rate limit/i, "Bị giới hạn số lần gọi", "Chờ vài phút rồi thử lại."],
    [/network is unreachable|no route to host|could not resolve|name or service not known|connection (refused|timed out|reset|closed)|timed out|không kết nối được/i, "Không kết nối được", "Kiểm tra mạng/VPN, địa chỉ và cổng SSH của server."],
    [/host key|fingerprint|remote host identification/i, "Khoá máy chủ thay đổi", "Khoá SSH của server khác lần trước. Chỉ tiếp tục nếu bạn chắc server không bị thay thế."],
    [/không tìm thấy lệnh|command not found|no such file/i, "Thiếu công cụ hoặc file", "Cài công cụ được nhắc trong thông báo (git, ssh, kubectl…) hoặc kiểm tra lại đường dẫn."],
  ];
  const BELL = '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>';
  const XIC = '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>';
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  let items = [];
  try { items = JSON.parse(sessionStorage.getItem(KEY) || "[]"); } catch { items = []; }
  if (!Array.isArray(items)) items = [];
  const save = () => { try { sessionStorage.setItem(KEY, JSON.stringify(items.slice(0, MAX))); } catch { /* bỏ qua */ } };

  const classify = (msg) => KINDS.find(([re]) => re.test(msg)) || [null, "Lỗi", "Mở chi tiết để xem nguyên văn thông báo lỗi."];

  const bell = document.getElementById("bellBtn");
  const panel = document.createElement("div");
  panel.id = "bellPanel";
  panel.hidden = true;
  document.body.appendChild(panel);
  bell.innerHTML = BELL + '<b id="bellCount" hidden></b>';
  const countEl = bell.querySelector("#bellCount");

  function updateBadges() {
    const unread = items.filter((i) => !i.read).length;
    countEl.hidden = unread === 0;
    countEl.textContent = unread > 99 ? "99+" : String(unread);
    bell.classList.toggle("has", unread > 0);
    document.querySelectorAll(".nav-item[data-page]").forEach((el) => {
      el.querySelectorAll(".nav-err").forEach((x) => x.remove());
      const n = items.filter((i) => i.page === el.dataset.page).length;
      if (!n) return;
      const b = document.createElement("b");
      b.className = "nav-err";
      b.textContent = String(n);
      b.title = t("{n} lỗi chưa xoá", { n });
      const chev = el.querySelector(".chev");
      chev ? el.insertBefore(b, chev) : el.appendChild(b);
    });
  }

  function renderPanel() {
    const time = (ts) => new Date(ts).toLocaleTimeString(window.I18N.lang === "vi" ? "vi-VN" : "en-US", { hour: "2-digit", minute: "2-digit" });
    const list = items.map((i) => {
      const [, kind, hint] = classify(i.msg);
      const first = i.msg.split("\n")[0];
      const short = first.length > 160 ? first.slice(0, 157) + "…" : first;
      const long = i.msg.length > short.length;
      const where = t(PAGES[i.page] || "Lỗi") + (i.label ? " · " + i.label : "");
      return `<article class="bp-it${i.fresh ? " new" : ""}" data-id="${esc(i.id)}">
        <div class="bp-tags">
          <button type="button" class="bp-tag page" data-go="${esc(i.page)}" title="${esc(t("Mở menu này"))}">${esc(where)}</button>
          <span class="bp-tag kind">${esc(t(kind))}</span>
          ${i.count > 1 ? `<span class="bp-x2">×${i.count}</span>` : ""}
          <time>${esc(time(i.ts))}</time>
          <button type="button" class="bp-del" data-del="${esc(i.id)}" aria-label="${esc(t("Bỏ thông báo này"))}" title="${esc(t("Bỏ thông báo này"))}">${XIC}</button>
        </div>
        <p class="bp-msg">${esc(short)}</p>
        <p class="bp-hint">${esc(t(hint))}</p>
        ${long ? `<details><summary>${esc(t("Chi tiết"))}</summary><pre>${esc(i.msg)}</pre></details>` : ""}
      </article>`;
    });
    panel.innerHTML = `<div class="bp-head"><b>${esc(t("Thông báo lỗi"))}</b>${items.length ? `<span class="bp-n">${items.length}</span>` : ""}
        ${items.length ? `<button type="button" class="bp-clear" data-clear>${esc(t("Xoá tất cả"))}</button>` : ""}</div>
      <div class="bp-list">${list.length ? list.join("") : `<div class="bp-empty">${esc(t("Chưa có lỗi nào. Mọi thứ đang ổn."))}</div>`}</div>`;
  }

  function place() {
    const r = bell.getBoundingClientRect();
    panel.style.top = Math.round(r.bottom + 8) + "px";
    panel.style.right = Math.max(12, Math.round(window.innerWidth - r.right)) + "px";
  }
  function open() {
    renderPanel();
    place();
    panel.hidden = false;
    bell.setAttribute("aria-expanded", "true");
    items.forEach((i) => { i.read = true; i.fresh = false; }); // đã mở xem thì coi như đã đọc (vẫn giữ đến khi xoá)
    save();
    updateBadges();
  }
  function close() {
    panel.hidden = true;
    bell.setAttribute("aria-expanded", "false");
  }

  function add({ page, label = "", msg }) {
    const text = String(msg ?? "").trim();
    if (!text) return;
    const p = PAGES[page] ? page : "accounts";
    const last = items[0];
    if (last && last.page === p && last.msg === text && Date.now() - last.ts < 30000) {
      last.count = (last.count || 1) + 1;
      last.ts = Date.now();
      last.read = false;
      last.fresh = true;
    } else {
      items.unshift({ id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6), ts: Date.now(), page: p, label, msg: text, count: 1, read: false, fresh: true });
      if (items.length > MAX) items.length = MAX;
    }
    save();
    updateBadges();
    if (!panel.hidden) renderPanel();
    bell.classList.remove("ring");
    void bell.offsetWidth;
    bell.classList.add("ring");
  }

  bell.addEventListener("click", (e) => { e.stopPropagation(); panel.hidden ? open() : close(); });
  panel.addEventListener("click", (e) => {
    e.stopPropagation();
    const del = e.target.closest("[data-del]");
    const go = e.target.closest("[data-go]");
    if (del) {
      items = items.filter((i) => i.id !== del.dataset.del);
      save(); updateBadges(); renderPanel();
    } else if (e.target.closest("[data-clear]")) {
      items = []; save(); updateBadges(); renderPanel();
    } else if (go) {
      close();
      if (window.NOTIFY.onGo) window.NOTIFY.onGo(go.dataset.go);
    }
  });
  document.addEventListener("click", () => { if (!panel.hidden) close(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !panel.hidden) close(); });
  window.addEventListener("resize", () => { if (!panel.hidden) place(); });

  window.NOTIFY = { add, onGo: null, render: () => { updateBadges(); if (!panel.hidden) renderPanel(); } };
  items.forEach((i) => { i.fresh = false; });
  updateBadges();
})();
