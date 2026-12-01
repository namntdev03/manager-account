// Hộp thoại "Chi tiết" của thẻ Deployment: hiện thẻ gồm những gì, thay đổi gì trên máy, không có gì.
// Dữ liệu ở deploy-detail.js và deploy-detail-setup.js (window.DEPLOY_DETAIL).
(function () {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const $ = (s) => document.querySelector(s);
  const pick = (pair) => (window.I18N.lang === "vi" ? pair[0] : pair[1]);
  let cur = null;
  function section(title, items) {
    if (!items || !items.length) return "";
    return `<section class="di-sec"><h4>${esc(window.I18N.t(title))}</h4><ul>${items.join("")}</ul></section>`;
  }
  function render(app, d) {
    const inc = (d.inc || []).map(([n, t]) => `<li><b>${esc(n)}</b><span>${esc(pick(t))}</span></li>`);
    const line = (t) => `<li><span>${esc(pick(t))}</span></li>`;
    $("#diBody").innerHTML =
      `<p class="di-sum">${esc(pick(d.sum))}</p>` +
      section("Gồm những gì", inc) +
      section("Thay đổi trên máy", (d.chg || []).map(line)) +
      section("Không có trong thẻ này (cài riêng)", (d.exc || []).map(line)) +
      section("Lưu ý", (d.note || []).map(line));
  }
  window.depInfoOpen = function (appId) {
    const app = (window.DEPLOY.APPS || []).find((a) => a.id === appId);
    const d = (window.DEPLOY_DETAIL || {})[appId];
    if (!app || !d) return;
    cur = appId;
    $("#diTitle").textContent = app.name;
    $("#diSub").textContent = window.I18N.t(app.desc);
    render(app, d);
    $("#depInfoDlg").showModal();
  };
  window.depInfoCurrent = () => cur;
  $("#diClose").addEventListener("click", () => $("#depInfoDlg").close());
})();
