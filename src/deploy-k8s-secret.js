// Form thêm / sửa secret Kubernetes (chỉ dựng HTML và kiểm tra dữ liệu; gọi server nằm ở deploy-k8s-cfg.js).
(function () {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const t = (s) => window.I18N.t(s);
  const b64 = (str) => {
    const bytes = new TextEncoder().encode(str);
    let bin = "";
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
  };
  // Bảng secret: cột khoá (chip nếu ≤ 2 khoá, ô chọn nhiều nếu nhiều hơn), giá trị mở ngay dưới dòng đang xem.
  const CH = '<svg class="sel-ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>';
  const keysOf = (str) => (str || "").trim().split(" ").filter(Boolean);
  const label = (sel, total) => (sel.length === total ? t("Tất cả khoá") + " (" + total + ")" : sel.length + "/" + total + " " + t("khoá"));
  function revPanel(id, r) {
    return `<tr class="kc-revrow"><td colspan="5"><div class="kc-reveal"><p class="kc-warn">${esc(t("Giá trị nhạy cảm: không được lưu, chỉ hiện trong cửa sổ này."))}</p>` +
      (r.items.length ? r.items.map((it, i) => `<div class="kc-kv"><span>${esc(it.k)}</span><pre class="di-pre">${esc(it.v)}</pre><button type="button" class="btn ghost kc-sm" data-copy="${esc(id)}|${i}">${esc(t("Sao chép"))}</button></div>`).join("") : `<p class="di-sum">${esc(t("(trống)"))}</p>`) +
      `</div></td></tr>`;
  }
  function rows(list, st) {
    return list.map(([n, s, ty, ks]) => {
      const id = n + "|" + s, keys = keysOf(ks), many = keys.length > 2, sel = st.ksel[id] || keys;
      const cell = many ? `<button type="button" class="sel kc-sel kc-keysel" data-ksel="${esc(id)}"><span class="sel-v">${esc(label(sel, keys.length))}</span>${CH}</button>` : keys.map((k) => `<span class="kc-chip">${esc(k)}</span>`).join("");
      const view = st.rev[id] ? `<button type="button" class="btn ghost kc-sm" data-hide="${esc(id)}">${esc(t("Ẩn"))}</button>` : `<button type="button" class="btn ghost kc-sm" data-sec="${esc(id)}">${esc(t("Xem"))}</button>`;
      return `<tr><td>${esc(n)}</td><td>${esc(s)}</td><td>${esc(ty)}</td><td class="kc-keys">${cell}</td><td>${view} <button type="button" class="btn ghost kc-sm" data-esec="${esc(id)}">${esc(t("Sửa"))}</button></td></tr>` + (st.rev[id] ? revPanel(id, st.rev[id]) : "");
    });
  }
  window.K8sSecretEd = {
    rows, label, keysOf,
    blank: (ns) => ({ mode: "new", ns, name: "", rows: [{ k: "", v: "" }], orig: [] }),
    fromItems: (ns, name, items) => ({ mode: "edit", ns, name, rows: items.map((i) => ({ k: i.k, v: i.v })), orig: items.map((i) => i.k) }),
    html(ed) {
      const isNew = ed.mode === "new";
      const rows = ed.rows.map((r, i) =>
        `<div class="kc-edit-kv"><input data-ek="${i}" value="${esc(r.k)}" placeholder="${esc(t("TÊN_KHOÁ"))}" autocomplete="off" spellcheck="false" />` +
        `<textarea data-ev="${i}" rows="2" placeholder="${esc(t("Giá trị"))}" spellcheck="false">${esc(r.v)}</textarea>` +
        `<button type="button" class="btn ghost kc-sm kc-del" data-erm="${i}">${esc(t("Xoá"))}</button></div>`).join("");
      return `<div class="kc-edit"><div class="kc-edit-h"><b>${esc(t(isNew ? "Thêm secret" : "Sửa secret"))}</b></div>` +
        `<div class="kc-edit-meta"><div><span class="kc-lbl">Namespace</span>` +
        (isNew ? `<button type="button" class="sel kc-sel" id="kcEdNs"><span class="sel-v">${esc(ed.ns)}</span><svg class="sel-ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg></button>` : `<div class="kc-fixed">${esc(ed.ns)}</div>`) +
        `</div><div><span class="kc-lbl">${esc(t("Tên"))}</span>` +
        (isNew ? `<input id="kcEdName" value="${esc(ed.name)}" placeholder="ten-secret" autocomplete="off" spellcheck="false" />` : `<div class="kc-fixed">${esc(ed.name)}</div>`) +
        `</div></div>${rows}` +
        `<div class="kc-edit-act"><button type="button" class="btn ghost kc-sm" data-eadd="1">${esc(t("+ Thêm khoá"))}</button><span class="kc-grow"></span>` +
        `<button type="button" class="btn ghost kc-sm" data-ecancel="1">${esc(t("Huỷ"))}</button><button type="button" class="btn dark kc-sm" data-esave="1">${esc(t("Lưu secret"))}</button></div>` +
        `<p class="kc-warn">${esc(t("Giá trị được gửi qua kết nối SSH, không lưu trên máy này. Khoá bị xoá khỏi form sẽ bị xoá khỏi secret."))}</p></div>`;
    },
    // Trả về {args} (gửi cho server) hoặc {error}
    collect(ed) {
      const name = ed.name.trim();
      if (ed.mode === "new" && !/^[a-z0-9]([-a-z0-9.]{0,251}[a-z0-9])?$/.test(name)) return { error: t("Tên secret không hợp lệ (a-z, 0-9, '-', '.')") };
      const rows = ed.rows.map((r) => ({ k: r.k.trim(), v: r.v })).filter((r) => r.k || r.v);
      if (!rows.length) return { error: t("Cần ít nhất một khoá") };
      const seen = new Set();
      for (const r of rows) {
        if (!/^[A-Za-z0-9._-]{1,253}$/.test(r.k) || r.k === "." || r.k === "..") return { error: t("Tên khoá không hợp lệ") + ": " + (r.k || "(trống)") };
        if (seen.has(r.k)) return { error: t("Trùng khoá") + ": " + r.k };
        seen.add(r.k);
      }
      const args = [ed.ns, name];
      rows.forEach((r) => args.push(r.k, b64(r.v)));
      ed.orig.filter((k) => !seen.has(k)).forEach((k) => args.push(k, "-"));
      return { args, name };
    },
  };
})();
