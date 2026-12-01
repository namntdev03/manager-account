// Menu chọn dùng trong hộp thoại Cấu hình (một lựa chọn hoặc nhiều lựa chọn). Menu nằm trong dialog để không bị che.
(function () {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const t = (s) => window.I18N.t(s);
  const CH = '<svg class="sel-ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>';
  const CK = '<svg class="sel-ck" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>';
  let menu = null;
  function closeMenu() { if (menu) { menu.btn.classList.remove("open"); menu.el.remove(); menu = null; } }
  function openMenu(btn, options, cur, pickFn) {
    if (menu && menu.btn === btn) return closeMenu();
    closeMenu();
    const el = document.createElement("div");
    el.className = "sel-menu";
    el.setAttribute("role", "listbox");
    el.innerHTML = options.map((o) => `<div class="sel-item${o.v === cur ? " on" : ""}" role="option" data-v="${esc(o.v)}"><span class="sel-l">${esc(o.label)}</span>${o.v === cur ? CK : ""}</div>`).join("");
    document.getElementById("depInfoDlg").appendChild(el); // phải nằm trong dialog, nếu không sẽ bị che
    const r = btn.getBoundingClientRect();
    el.style.minWidth = r.width + "px";
    el.style.left = r.left + "px";
    const below = window.innerHeight - r.bottom;
    if (below < el.offsetHeight + 12 && r.top > below) el.style.bottom = window.innerHeight - r.top + 6 + "px";
    else el.style.top = r.bottom + 6 + "px";
    btn.classList.add("open");
    menu = { btn, el };
    el.addEventListener("click", (e) => { const it = e.target.closest(".sel-item"); if (!it) return; closeMenu(); pickFn(it.dataset.v); });
  }
  document.addEventListener("mousedown", (e) => { if (menu && !menu.el.contains(e.target) && !menu.btn.contains(e.target)) closeMenu(); });
  document.addEventListener("scroll", (e) => { if (menu && !menu.el.contains(e.target)) closeMenu(); }, true);
  window.addEventListener("resize", closeMenu);


  // Chọn nhiều: bấm để bật/tắt, menu giữ nguyên; onChange nhận mảng khoá đang chọn (theo thứ tự gốc).
  function openMulti(btn, keys, selected, onChange) {
    if (menu && menu.btn === btn) return closeMenu();
    closeMenu();
    const on = new Set(selected);
    const el = document.createElement("div");
    el.className = "sel-menu";
    el.setAttribute("role", "listbox");
    el.setAttribute("aria-multiselectable", "true");
    const paint = () => {
      const all = keys.every((k) => on.has(k));
      el.innerHTML = `<div class="sel-item${all ? " on" : ""}" data-all="1"><span class="sel-l">${esc(t("Tất cả khoá"))}</span>${all ? CK : ""}</div>` +
        keys.map((k) => `<div class="sel-item${on.has(k) ? " on" : ""}" role="option" data-v="${esc(k)}"><span class="sel-l">${esc(k)}</span>${on.has(k) ? CK : ""}</div>`).join("");
    };
    paint();
    document.getElementById("depInfoDlg").appendChild(el);
    const r = btn.getBoundingClientRect();
    el.style.minWidth = Math.max(r.width, 240) + "px";
    el.style.left = Math.min(r.left, window.innerWidth - el.offsetWidth - 12) + "px";
    const below = window.innerHeight - r.bottom;
    if (below < el.offsetHeight + 12 && r.top > below) el.style.bottom = window.innerHeight - r.top + 6 + "px";
    else el.style.top = r.bottom + 6 + "px";
    btn.classList.add("open");
    menu = { btn, el };
    el.addEventListener("click", (e) => {
      const it = e.target.closest(".sel-item");
      if (!it) return;
      if (it.dataset.all) { if (keys.every((k) => on.has(k))) on.clear(); else keys.forEach((k) => on.add(k)); }
      else if (on.has(it.dataset.v)) on.delete(it.dataset.v); else on.add(it.dataset.v);
      paint();
      onChange(keys.filter((k) => on.has(k)));
    });
  }
  window.K8sMenu = { CH, CK, openMenu, openMulti };
})();
