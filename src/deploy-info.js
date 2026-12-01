// Hộp thoại "Cấu hình" của thẻ Deployment: đọc cấu hình THẬT đang chạy trên máy đích (chỉ đọc).
// main.js truyền hàm lấy dữ liệu (gọi deploy_inspect). Phần mô tả tĩnh (DEPLOY_DETAIL) nằm trong mục thu gọn.
(function () {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const $ = (s) => document.querySelector(s);
  const t = (s) => window.I18N.t(s);
  const pick = (pair) => (window.I18N.lang === "vi" ? pair[0] : pair[1]);
  let cur = null, fetcher = null, actor = null, store = null, seq = 0;

  function staticDocs(d) {
    if (!d) return "";
    const li = (x) => `<li><span>${esc(pick(x))}</span></li>`;
    const inc = (d.inc || []).map(([n, x]) => `<li><b>${esc(n)}</b><span>${esc(pick(x))}</span></li>`).join("");
    const sec = (title, items) => (items && items.length ? `<section class="di-sec"><h4>${esc(t(title))}</h4><ul>${items}</ul></section>` : "");
    return `<details class="di-doc"><summary>${esc(t("Thẻ này cài những gì"))}</summary><p class="di-sum">${esc(pick(d.sum))}</p>` +
      sec("Gồm những gì", inc) + sec("Thay đổi trên máy", (d.chg || []).map(li).join("")) +
      sec("Không có trong thẻ này (cài riêng)", (d.exc || []).map(li).join("")) + sec("Lưu ý", (d.note || []).map(li).join("")) + `</details>`;
  }
  function parse(out) {
    const parts = [];
    let c = null;
    String(out || "").split("\n").forEach((l) => {
      if (l.startsWith("@@ ")) { c = { title: l.slice(3).trim(), lines: [] }; parts.push(c); }
      else if (c) c.lines.push(l);
    });
    return parts;
  }
  function renderLive(out) {
    const parts = parse(out);
    if (!parts.length) return `<p class="di-sum">${esc(t("Không đọc được gì từ máy này."))}</p>`;
    return parts.map((p) => {
      const body = p.lines.join("\n").replace(/\s+$/, "");
      return `<section class="di-sec"><h4>${esc(p.title)}</h4><pre class="di-pre">${esc(body || t("(trống)"))}</pre></section>`;
    }).join("");
  }
  async function load() {
    const my = ++seq, id = cur;
    if (window.DEPLOY_CFG && window.DEPLOY_CFG[id] && actor) {
      $("#diRefresh").disabled = false;
      return window.DEPLOY_CFG[id]($("#diBody"), actor, store);
    }
    const body = $("#diBody"), docs = staticDocs((window.DEPLOY_DETAIL || {})[id]);
    $("#diRefresh").disabled = true;
    body.innerHTML = `<p class="di-sum">${esc(t("Đang đọc cấu hình từ máy đích…"))}</p>` + docs;
    let html;
    try { html = renderLive(await fetcher(id)); }
    catch (e) { html = `<p class="di-err">${esc(String(e && e.message ? e.message : e))}</p>`; }
    if (my !== seq) return; // đã đóng hoặc mở thẻ khác
    body.innerHTML = html + docs;
    $("#diRefresh").disabled = false;
  }
  window.depInfoOpen = function (appId, fetchFn, actFn, storeApi) {
    const app = (window.DEPLOY.APPS || []).find((a) => a.id === appId);
    if (!app) return;
    cur = appId; fetcher = fetchFn; actor = actFn; store = storeApi;
    $("#diTitle").textContent = app.name;
    $("#diSub").textContent = t(app.desc);
    $("#depInfoDlg").showModal();
    load();
  };
  window.depInfoCurrent = () => cur;
  $("#diRefresh").addEventListener("click", load);
  $("#diClose").addEventListener("click", () => { seq++; $("#depInfoDlg").close(); });
  $("#depInfoDlg").addEventListener("close", () => { seq++; });
})();
