// Progressive enhancement only: the page works without this file.
// 1. Offer the Linux build first to Linux visitors.
// 2. Refresh the server status from /status.json (written by `vdist status` every minute).
// 3. Copy SHA-256 sums.
(function () {
  "use strict";

  function platform() {
    var p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "";
    var ua = navigator.userAgent || "";
    if (/android|iphone|ipad/i.test(ua)) return "mobile";
    if (/linux/i.test(p) || /linux|x11/i.test(ua)) return "linux";
    if (/mac/i.test(p)) return "mac";
    return "windows";
  }

  var primary = document.querySelector("[data-primary]");
  if (primary && platform() === "mobile") {
    var note = document.createElement("p");
    note.className = "hero-meta cta-mobile-note";
    note.textContent = "Это игра для компьютера с Windows или Linux: скачивайте её на компьютере.";
    primary.parentNode.insertBefore(note, primary);
  }
  if (primary && platform() === "linux" && primary.dataset.linuxHref) {
    var secondary = document.querySelector("[data-secondary]");
    var winHref = primary.getAttribute("href");
    primary.setAttribute("href", primary.dataset.linuxHref);
    document.querySelector("[data-primary-label]").textContent = "Скачать для Linux";
    document.querySelector("[data-primary-size]").textContent = primary.dataset.linuxSize;
    if (secondary) {
      secondary.setAttribute("href", winHref);
      document.querySelector("[data-secondary-label]").textContent = "Версия для Windows";
    }
  }

  var box = document.querySelector("[data-status]");
  function fmtTime(iso) {
    var d = new Date(iso);
    if (isNaN(d)) return "—";
    var mins = Math.round((Date.now() - d.getTime()) / 60000);
    if (mins < 1) return "только что";
    if (mins < 60) return mins + " мин назад";
    return d.toLocaleString("ru-RU", { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
  }
  function show(st) {
    if (!box || !st) return;
    var state, head, details = "";
    if (!st.online) {
      state = "offline"; head = "Сервер недоступен";
      details = "Игровой сервер не ответил на последнюю проверку. Обычно это перезапуск или обновление: попробуйте через несколько минут.";
    } else {
      state = st.auth_online === false ? "degraded" : "online";
      head = state === "online" ? "Сервер в сети" : "Сервер в сети, вход временно не работает";
      if (st.stable_version && st.git_hash) {
        details = st.matches_stable
          ? "На сервере версия " + st.stable_version + ": она совпадает с актуальной сборкой."
          : "Сервер обновлён до коммита " + st.git_hash + ", а последняя сборка — " + st.stable_version + ". Новая сборка игры обычно появляется в течение часа.";
      }
      if (state === "degraded") details = "Сервер авторизации не ответил на последнюю проверку. " + details;
    }
    box.dataset.state = state;
    box.querySelector("[data-status-head]").textContent = head;
    box.querySelector("[data-status-details]").textContent = details;
    box.querySelector("[data-status-checked]").textContent = fmtTime(st.checked_at);
  }
  function refresh() {
    if (!window.fetch) return;
    fetch("/status.json", { cache: "no-store" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(show)
      .catch(function () {});
  }
  if (box) {
    var checked = box.dataset.checked;
    if (checked) box.querySelector("[data-status-checked]").textContent = fmtTime(checked);
    refresh();
    setInterval(function () { if (!document.hidden) refresh(); }, 60000);
  }

  document.addEventListener("click", function (ev) {
    var btn = ev.target.closest && ev.target.closest("[data-copy]");
    if (!btn || !navigator.clipboard) return;
    navigator.clipboard.writeText(btn.dataset.copy).then(function () {
      var label = btn.textContent;
      btn.textContent = "Скопировано";
      setTimeout(function () { btn.textContent = label; }, 1600);
    });
  });
})();
