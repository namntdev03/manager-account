// Phím tắt tải lại:
//   Cmd/Ctrl + R hoặc F5          -> làm mới dữ liệu (như nút "Làm mới"); trang không có nút đó thì tải lại cả giao diện
//   Cmd/Ctrl + Shift + R          -> tải lại toàn bộ giao diện
// Không bắt phím khi con trỏ đang ở terminal (Ctrl+R là tìm lệnh cũ trong shell) hoặc ô nhập liệu.
(() => {
  "use strict";

  const inTerminal = (el) => !!(el && el.closest && el.closest(".xterm"));
  const inField = (el) => !!el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));

  function fullReload() {
    location.reload();
  }

  function softRefresh() {
    const btn = document.getElementById("refreshBtn");
    if (btn && !btn.hidden && !btn.disabled) btn.click();
    else fullReload();
  }

  document.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.altKey || e.repeat) return;
    const mod = e.metaKey || e.ctrlKey;
    const isR = e.key === "r" || e.key === "R";
    const isF5 = e.key === "F5";
    if (!(isF5 || (mod && isR))) return;
    if (inTerminal(e.target)) return;
    if (!isF5 && inField(e.target)) return;

    e.preventDefault(); // chặn tải lại mặc định của webview (Windows/Linux)
    if (e.shiftKey || (isF5 && (e.ctrlKey || e.metaKey))) fullReload();
    else softRefresh();
  });
})();
