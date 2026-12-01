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

  window.DEPLOY_CFG = window.DEPLOY_CFG || {};
  window.DEPLOY_CFG.k8s = async function (body, act, store) {
    let filter = "", note = "", armed = "", useRoot = false, pw = "", remember = false, saved = "";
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
    async function load() {
      body.innerHTML = `<p class="di-sum">${esc(t("Đang đọc cấu hình từ máy đích…"))}</p>`;
      let out;
      try { out = await call("list", []); } catch (e) { body.innerHTML = bar() + `<p class="di-err">${esc(String(e && e.message ? e.message : e))}</p>`; return; }
      if (/^ERR /m.test(out)) {
        const fix = /không đọc được/.test(out) || /connection refused/.test(out) && /admin\.conf/.test(out);
        const cmd = "mkdir -p ~/.kube && sudo cp /etc/kubernetes/admin.conf ~/.kube/config && sudo chown $(id -u):$(id -g) ~/.kube/config";
        body.innerHTML = bar() + `<p class="di-err">${esc(out.replace(/^ERR /gm, "").trim())}</p>` + (fix ? `<section class="di-sec"><h4>${esc(t("Cách khắc phục (làm một lần)"))}</h4><p class="di-sum">${esc(t("User này chưa có kubeconfig. Chạy lệnh sau trong Terminal của server (cần nhập mật khẩu sudo), rồi bấm Làm mới:"))}</p><pre class="di-pre">${esc(cmd)}</pre></section>` : "");
        return;
      }
      draw(parse(out));
      persist();
    }
    function draw(d) {
      const ns = tsv(d.ns), svc = tsv(d.svc), dep = tsv(d.deploy), pods = tsv(d.pods);
      const cnt = (rows, n) => rows.filter((r) => r[0] === n).length;
      const bad = pods.filter((r) => r[2] !== "Running" && r[2] !== "Succeeded");
      const nsRows = ns.map(([n, ph]) => {
        const p = PROT.includes(n);
        const del = p ? `<span class="kc-dim">${esc(t("hệ thống"))}</span>` : `<button type="button" class="btn ghost kc-sm kc-del${armed === n ? " armed" : ""}" data-del="${esc(n)}">${armed === n ? esc(t("Bấm lại để xoá")) : esc(t("Xoá"))}</button>`;
        return `<tr><td><a href="#" data-filter="${esc(n)}">${esc(n)}</a></td><td>${esc(ph)}</td><td>${cnt(pods, n)}</td><td>${cnt(svc, n)}</td><td>${del}</td></tr>`;
      });
      const opts = `<option value="">${esc(t("Tất cả namespace"))}</option>` + ns.map(([n]) => `<option value="${esc(n)}"${filter === n ? " selected" : ""}>${esc(n)}</option>`).join("");
      const f = (r) => !filter || r[0] === filter;
      const svcRows = svc.filter(f).map(([n, s, ty, ip, ports]) => `<tr><td>${esc(n)}</td><td>${esc(s)}</td><td>${esc(ty)}</td><td>${esc(ip)}</td><td>${esc(ports)}</td></tr>`);
      const depRows = dep.filter(f).map(([n, s, rd]) => `<tr><td>${esc(n)}</td><td>${esc(s)}</td><td>${esc(rd.startsWith("/") ? "0" + rd : rd)}</td><td><button type="button" class="btn ghost kc-sm" data-rs="${esc(n)}|${esc(s)}">${esc(t("Restart"))}</button></td></tr>`);
      body.innerHTML = bar() +
        (note ? `<p class="kc-note">${esc(note)}</p>` : "") +
        `<section class="di-sec"><h4>${esc(t("Node"))}</h4><pre class="di-pre">${esc((d.nodes || []).join("\n") || t("(trống)"))}</pre></section>` +
        `<section class="di-sec"><h4>${esc(t("Namespace"))}</h4>` +
        `<form class="kc-new"><input id="kcName" placeholder="${esc(t("tên-namespace"))}" autocomplete="off" spellcheck="false" /><button type="submit" class="btn dark kc-sm">${esc(t("Tạo namespace"))}</button></form>` +
        tbl(["Tên", "Trạng thái", "Pod", "Service", ""], nsRows) + `</section>` +
        (bad.length ? `<section class="di-sec"><h4>${esc(t("Pod chưa ở trạng thái Running"))}</h4><pre class="di-pre">${esc(bad.slice(0, 20).map((r) => r[0] + "/" + r[1] + "  " + r[2]).join("\n"))}</pre></section>` : "") +
        `<section class="di-sec"><h4>${esc(t("Lọc theo namespace"))} <select id="kcFilter">${opts}</select></h4></section>` +
        `<section class="di-sec"><h4>Service</h4>${tbl(["Namespace", "Tên", "Loại", "Cluster IP", "Cổng"], svcRows)}</section>` +
        `<section class="di-sec"><h4>Deployment</h4>${tbl(["Namespace", "Tên", "Sẵn sàng", ""], depRows)}</section>`;
    }
    async function run(action, args, okMsg) {
      note = t("Đang thực hiện…"); armed = "";
      try {
        const out = await call(action, args);
        const e = /^ERR (.*)$/m.exec(out);
        note = e ? t("Lỗi") + ": " + e[1] : okMsg;
      } catch (e) { note = t("Lỗi") + ": " + String(e && e.message ? e.message : e); }
      await load();
    }
    body.onclick = (ev) => {
      if (ev.target.id === "kcApply") return load();
      const a = ev.target.closest("[data-filter],[data-del],[data-rs]");
      if (!a) return;
      ev.preventDefault();
      if (a.dataset.filter) { filter = a.dataset.filter; return load(); }
      if (a.dataset.rs) { const [n, s] = a.dataset.rs.split("|"); return run("deploy_restart", [n, s], t("Đã restart") + " " + s); }
      const n = a.dataset.del;
      if (armed !== n) { armed = n; a.textContent = t("Bấm lại để xoá"); return; }
      run("ns_delete", [n], t("Đã yêu cầu xoá namespace") + " " + n);
    };
    body.onchange = (ev) => {
      if (ev.target.id === "kcFilter") { filter = ev.target.value; load(); }
      if (ev.target.id === "kcRoot") { useRoot = ev.target.checked; if (!useRoot) pw = ""; load(); }
      if (ev.target.id === "kcRem") { remember = ev.target.checked; if (!remember) persist(); }
    };
    body.oninput = (ev) => { if (ev.target.id === "kcPw") pw = ev.target.value; };
    body.onkeydown = (ev) => { if (ev.target.id === "kcPw" && ev.key === "Enter") { ev.preventDefault(); load(); } };
    body.onsubmit = (ev) => {
      ev.preventDefault();
      const n = body.querySelector("#kcName").value.trim();
      if (!/^[a-z0-9]([-a-z0-9]{0,61}[a-z0-9])?$/.test(n)) { note = t("Tên không hợp lệ: chỉ a-z, 0-9, dấu gạch ngang"); return load(); }
      run("ns_create", [n], t("Đã tạo namespace") + " " + n);
    };
    if (store) {
      try { const sp = await store.get(); if (sp) { saved = pw = sp; useRoot = remember = true; } } catch (_) {}
    }
    await load();
  };
})();
