// Phím tắt tải lại toàn bộ giao diện: Cmd/Ctrl + R, F5 (thêm Shift hoặc Cmd/Ctrl + F5 cũng được).
// Không bắt phím khi con trỏ đang ở terminal (Ctrl+R là tìm lệnh cũ trong shell) hoặc ô nhập liệu.
(() => {
  "use strict";

  const inTerminal = (el) => !!(el && el.closest && el.closest(".xterm"));
  const inField = (el) => !!el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));

  document.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.altKey || e.repeat) return;
    const isR = (e.metaKey || e.ctrlKey) && (e.key === "r" || e.key === "R");
    const isF5 = e.key === "F5";
    if (!isR && !isF5) return;
    if (inTerminal(e.target)) return;
    if (isR && inField(e.target)) return;

    e.preventDefault();
    location.reload();
  });
})();
