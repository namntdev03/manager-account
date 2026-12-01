// Bảng cấu hình Kubernetes: xem node/namespace/service/deployment thật, tạo/xoá namespace, restart deployment.
(function () {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const t = (s) => window.I18N.t(s);
  const PROT = ["default", "kube-system", "kube-public", "kube-node-lease"];
  function parse(out) {
    const d = {}; let k = null;
    String(out || "").split("\n").forEach((l) => {
      if (l.startsWith("@@ ")) { k = l.slice(3).trim(); d[k] = []; }
      else if (k && l.trim()) d[k].push(l);
    });
    return d;
  }
  const tsv = (a) => (a || []).map((l) => l.split("\t"));
  const tbl = (head, rows) => rows.length
    ? `<table class="kc-tbl"><thead><tr>${head.map((h) => `<th>${esc(t(h))}</th>`).join("")}</tr></thead><tbody>${rows.join("")}</tbody></table>`
    : `<p class="di-sum">${esc(t("(trống)"))}</p>`;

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

  window.DEPLOY_CFG = window.DEPLOY_CFG || {};
  window.DEPLOY_CFG.k8s = async function (body, act, store) {
    let data = null, edit = null, nsList = [], reveal = null, filter = "", note = "", armed = "", useRoot = false, pw = "", remember = false, saved = "";
    const call = (a, args) => act(a, args, useRoot ? pw : "");
    const bar = () => `<div class="kc-root"><label><input type="checkbox" id="kcRoot"${useRoot ? " checked" : ""} /> ${esc(t("Dùng quyền root (sudo)"))}</label>` +
      (useRoot ? `<label class="kc-remember"><input type="checkbox" id="kcRem"${remember ? " checked" : ""} /> ${esc(t("Nhớ mật khẩu (lưu trong Keychain)"))}</label><input type="password" id="kcPw" value="${esc(pw)}" placeholder="${esc(t("Mật khẩu sudo (không được lưu)"))}" autocomplete="off" /><button type="button" class="btn dark kc-sm" id="kcApply">${esc(t("Áp dụng"))}</button>` : "") + `</div>`;
    async function persist() {
      if (!store) return;
      try {
        if (useRoot && remember && pw && pw !== saved) { await store.set(pw); saved = pw; }
        else if (!remember && saved) { await store.clear(); saved = ""; }
      } catch (_) {}
    }
    // silent=true: tải lại dữ liệu mà không xoá màn hình (giữ vị trí cuộn)
    async function load(silent) {
      if (!silent || !data) body.innerHTML = `<p class="di-sum">${esc(t("Đang đọc cấu hình từ máy đích…"))}</p>`;
      let out;
      try { out = await call("list", []); } catch (e) { body.innerHTML = bar() + `<p class="di-err">${esc(String(e && e.message ? e.message : e))}</p>`; return; }
      if (/^ERR /m.test(out)) {
        const fix = /không đọc được/.test(out) || /connection refused/.test(out) && /admin\.conf/.test(out);
        const cmd = "mkdir -p ~/.kube && sudo cp /etc/kubernetes/admin.conf ~/.kube/config && sudo chown $(id -u):$(id -g) ~/.kube/config";
        body.innerHTML = bar() + `<p class="di-err">${esc(out.replace(/^ERR /gm, "").trim())}</p>` + (fix ? `<section class="di-sec"><h4>${esc(t("Cách khắc phục (làm một lần)"))}</h4><p class="di-sum">${esc(t("User này chưa có kubeconfig. Chạy lệnh sau trong Terminal của server (cần nhập mật khẩu sudo), rồi bấm Làm mới:"))}</p><pre class="di-pre">${esc(cmd)}</pre></section>` : "");
        return;
      }
      data = parse(out);
      draw(data);
      persist();
    }
    // vẽ lại từ dữ liệu đã có, không gọi lại server
    const redraw = () => (data ? draw(data) : load());
    function draw(d) {
      const top = body.scrollTop;
      render(d);
      body.scrollTop = top;
    }
    function render(d) {
      const sec = tsv(d.secret), ns = tsv(d.ns), svc = tsv(d.svc), dep = tsv(d.deploy), pods = tsv(d.pods);
      const cnt = (rows, n) => rows.filter((r) => r[0] === n).length;
      const bad = pods.filter((r) => r[2] !== "Running" && r[2] !== "Succeeded");
      const nsRows = ns.map(([n, ph]) => {
        const p = PROT.includes(n);
        const del = p ? `<span class="kc-dim">${esc(t("hệ thống"))}</span>` : `<button type="button" class="btn ghost kc-sm kc-del${armed === n ? " armed" : ""}" data-del="${esc(n)}">${armed === n ? esc(t("Bấm lại để xoá")) : esc(t("Xoá"))}</button>`;
        return `<tr><td><a href="#" data-filter="${esc(n)}">${esc(n)}</a></td><td>${esc(ph)}</td><td>${cnt(pods, n)}</td><td>${cnt(svc, n)}</td><td>${del}</td></tr>`;
      });
      nsList = ns.map((r) => r[0]);
      const f = (r) => !filter || r[0] === filter;
      const svcRows = svc.filter(f).map(([n, s, ty, ip, ports]) => `<tr><td>${esc(n)}</td><td>${esc(s)}</td><td>${esc(ty)}</td><td>${esc(ip)}</td><td>${esc(ports)}</td></tr>`);
      const secRows = sec.filter(f).map(([n, s, ty, keys]) => `<tr><td>${esc(n)}</td><td>${esc(s)}</td><td>${esc(ty)}</td><td class="kc-keys">${(keys || "").trim().split(" ").filter(Boolean).map((k) => `<span class="kc-chip">${esc(k)}</span>`).join("")}</td><td><button type="button" class="btn ghost kc-sm" data-sec="${esc(n)}|${esc(s)}">${esc(t("Xem"))}</button> <button type="button" class="btn ghost kc-sm" data-esec="${esc(n)}|${esc(s)}">${esc(t("Sửa"))}</button></td></tr>`);
      const revealHtml = reveal ? `<div class="kc-reveal"><div class="kc-reveal-h"><b>${esc(reveal.ns)}/${esc(reveal.name)}</b><button type="button" class="btn ghost kc-sm" data-hide="1">${esc(t("Ẩn"))}</button></div><p class="kc-warn">${esc(t("Giá trị nhạy cảm: không được lưu, chỉ hiện trong cửa sổ này."))}</p>` + (reveal.items.length ? reveal.items.map((it, i) => `<div class="kc-kv"><span>${esc(it.k)}</span><pre class="di-pre">${esc(it.v)}</pre><button type="button" class="btn ghost kc-sm" data-copy="${i}">${esc(t("Sao chép"))}</button></div>`).join("") : `<p class="di-sum">${esc(t("(trống)"))}</p>`) + `</div>` : "";
      const depRows = dep.filter(f).map(([n, s, rd]) => `<tr><td>${esc(n)}</td><td>${esc(s)}</td><td>${esc(rd.startsWith("/") ? "0" + rd : rd)}</td><td><button type="button" class="btn ghost kc-sm" data-rs="${esc(n)}|${esc(s)}">${esc(t("Restart"))}</button></td></tr>`);
      body.innerHTML = bar() +
        (note ? `<p class="kc-note">${esc(note)}</p>` : "") +
        `<section class="di-sec"><h4>${esc(t("Node"))}</h4><pre class="di-pre">${esc((d.nodes || []).join("\n") || t("(trống)"))}</pre></section>` +
        `<section class="di-sec"><h4>${esc(t("Namespace"))}</h4>` +
        `<form class="kc-new"><input id="kcName" placeholder="${esc(t("tên-namespace"))}" autocomplete="off" spellcheck="false" /><button type="submit" class="btn dark kc-sm">${esc(t("Tạo namespace"))}</button></form>` +
        tbl(["Tên", "Trạng thái", "Pod", "Service", ""], nsRows) + `</section>` +
        (bad.length ? `<section class="di-sec"><h4>${esc(t("Pod chưa ở trạng thái Running"))}</h4><pre class="di-pre">${esc(bad.slice(0, 20).map((r) => r[0] + "/" + r[1] + "  " + r[2]).join("\n"))}</pre></section>` : "") +
        `<section class="di-sec"><h4>${esc(t("Lọc theo namespace"))}</h4><button type="button" class="sel kc-sel" id="kcFilterBtn" aria-haspopup="listbox"><span class="sel-v">${esc(filter || t("Tất cả namespace"))}</span>${CH}</button></section>` +
        `<section class="di-sec"><h4>Service</h4>${tbl(["Namespace", "Tên", "Loại", "Cluster IP", "Cổng"], svcRows)}</section>` +
        `<section class="di-sec"><h4>Deployment</h4>${tbl(["Namespace", "Tên", "Sẵn sàng", ""], depRows)}</section>` +
        `<section class="di-sec"><h4>Secret <button type="button" class="btn ghost kc-sm" data-enew="1">${esc(t("+ Thêm secret"))}</button></h4>${note ? `<p class="kc-note">${esc(note)}</p>` : ""}${edit ? window.K8sSecretEd.html(edit) : ""}${revealHtml}${tbl(["Namespace", "Tên", "Loại", "Khoá", ""], secRows).replace("kc-tbl", "kc-tbl kc-sec")}</section>`;
    }
    async function getItems(n, s) {
      const out = await call("secret_get", [n, s]);
      const e = /^ERR (.*)$/m.exec(out);
      if (e) throw new Error(e[1]);
      const items = []; let cur = null;
      out.replace(/^OK\n?/, "").split("\n").forEach((l) => { if (l.startsWith("@@KEY ")) { cur = { k: l.slice(6), v: "" }; items.push(cur); } else if (cur) cur.v += (cur.v ? "\n" : "") + l; });
      items.forEach((it) => { it.v = it.v.replace(/\n+$/, ""); });
      return items;
    }
    async function saveSecret() {
      const r = window.K8sSecretEd.collect(edit);
      if (r.error) { note = r.error; return redraw(); }
      note = t("Đang thực hiện…"); redraw();
      try {
        const out = await call("secret_set", r.args);
        const e = /^ERR (.*)$/m.exec(out);
        if (e) note = t("Lỗi") + ": " + e[1];
        else { note = t("Đã lưu secret") + " " + r.name; edit = null; reveal = null; }
      } catch (e) { note = t("Lỗi") + ": " + String(e && e.message ? e.message : e); }
      await load(true);
    }
    async function run(action, args, okMsg) {
      note = t("Đang thực hiện…"); armed = ""; redraw();
      try {
        const out = await call(action, args);
        const e = /^ERR (.*)$/m.exec(out);
        note = e ? t("Lỗi") + ": " + e[1] : okMsg;
      } catch (e) { note = t("Lỗi") + ": " + String(e && e.message ? e.message : e); }
      await load(true);
    }
    body.onclick = (ev) => {
      if (ev.target.id === "kcApply") return load();
      const fb = ev.target.closest("#kcFilterBtn");
      if (fb) return openMenu(fb, [{ v: "", label: t("Tất cả namespace") }].concat(nsList.map((n) => ({ v: n, label: n }))), filter, (v) => { filter = v; redraw(); });
      const nb = ev.target.closest("#kcEdNs");
      if (nb) return openMenu(nb, nsList.map((n) => ({ v: n, label: n })), edit.ns, (v) => { edit.ns = v; redraw(); });
      const a = ev.target.closest("[data-filter],[data-del],[data-rs],[data-sec],[data-hide],[data-copy],[data-enew],[data-esec],[data-esave],[data-ecancel],[data-eadd],[data-erm]");
      if (!a) return;
      ev.preventDefault();
      if (a.dataset.enew) { edit = window.K8sSecretEd.blank(filter && nsList.includes(filter) ? filter : nsList.includes("default") ? "default" : nsList[0] || "default"); note = ""; return redraw(); }
      if (a.dataset.ecancel) { edit = null; return redraw(); }
      if (a.dataset.eadd) { edit.rows.push({ k: "", v: "" }); return redraw(); }
      if (a.dataset.erm) { edit.rows.splice(+a.dataset.erm, 1); if (!edit.rows.length) edit.rows.push({ k: "", v: "" }); return redraw(); }
      if (a.dataset.esave) return saveSecret();
      if (a.dataset.esec) {
        const [n, s] = a.dataset.esec.split("|");
        a.disabled = true;
        return getItems(n, s).then((items) => { edit = window.K8sSecretEd.fromItems(n, s, items); reveal = null; note = ""; redraw(); })
          .catch((e) => { note = t("Lỗi") + ": " + String(e && e.message ? e.message : e); redraw(); });
      }
      if (a.dataset.hide) { reveal = null; return redraw(); }
      if (a.dataset.copy) { const it = reveal && reveal.items[+a.dataset.copy]; if (it) { try { navigator.clipboard.writeText(it.v); a.textContent = t("Đã chép"); } catch (_) {} } return; }
      if (a.dataset.sec) {
        const [n, s] = a.dataset.sec.split("|");
        a.disabled = true;
        return call("secret_get", [n, s]).then((out) => {
          const e = /^ERR (.*)$/m.exec(out);
          if (e) { note = t("Lỗi") + ": " + e[1]; reveal = null; return redraw(); }
          const items = []; let cur = null;
          out.replace(/^OK\n?/, "").split("\n").forEach((l) => { if (l.startsWith("@@KEY ")) { cur = { k: l.slice(6), v: "" }; items.push(cur); } else if (cur) cur.v += (cur.v ? "\n" : "") + l; });
          items.forEach((it) => { it.v = it.v.replace(/\n+$/, ""); });
          reveal = { ns: n, name: s, items }; note = ""; return redraw();
        }).catch((e) => { note = t("Lỗi") + ": " + String(e && e.message ? e.message : e); return redraw(); });
      }
      if (a.dataset.filter) { filter = a.dataset.filter; return redraw(); }
      if (a.dataset.rs) { const [n, s] = a.dataset.rs.split("|"); return run("deploy_restart", [n, s], t("Đã restart") + " " + s); }
      const n = a.dataset.del;
      if (armed !== n) { armed = n; a.textContent = t("Bấm lại để xoá"); return; }
      run("ns_delete", [n], t("Đã yêu cầu xoá namespace") + " " + n);
    };
    body.onchange = (ev) => {
      if (ev.target.id === "kcRoot") { useRoot = ev.target.checked; if (!useRoot) pw = ""; load(); }
      if (ev.target.id === "kcRem") { remember = ev.target.checked; if (!remember) persist(); }
    };
    body.oninput = (ev) => {
      const el = ev.target;
      if (el.id === "kcPw") pw = el.value;
      else if (edit && el.id === "kcEdName") edit.name = el.value;
      else if (edit && el.dataset.ek !== undefined) edit.rows[+el.dataset.ek].k = el.value;
      else if (edit && el.dataset.ev !== undefined) edit.rows[+el.dataset.ev].v = el.value;
    };
    body.onkeydown = (ev) => { if (ev.target.id === "kcPw" && ev.key === "Enter") { ev.preventDefault(); load(); } };
    body.onsubmit = (ev) => {
      ev.preventDefault();
      const n = body.querySelector("#kcName").value.trim();
      if (!/^[a-z0-9]([-a-z0-9]{0,61}[a-z0-9])?$/.test(n)) { note = t("Tên không hợp lệ: chỉ a-z, 0-9, dấu gạch ngang"); return redraw(); }
      run("ns_create", [n], t("Đã tạo namespace") + " " + n);
    };
    if (store) {
      try { const sp = await store.get(); if (sp) { saved = pw = sp; useRoot = remember = true; } } catch (_) {}
    }
    await load();
  };
})();
