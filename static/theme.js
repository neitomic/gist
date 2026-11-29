(function () {
  var THEME_KEY = "gist-theme";
  var FONT_KEY = "gist-font";
  var theme = null;
  var font = null;
  try {
    theme = localStorage.getItem(THEME_KEY);
    font = localStorage.getItem(FONT_KEY);
  } catch (e) {}
  if (theme !== "light" && theme !== "dark") theme = "auto";
  if (font !== "vie") font = "eng";
  apply(theme, font);

  function apply(t, f) {
    theme = t;
    font = f;
    var root = document.documentElement;
    root.setAttribute("data-theme", t);
    root.setAttribute("data-font", f);
    root.lang = f === "vie" ? "vi" : "en";
    syncButtons();
  }

  function syncButtons() {
    var themeGroup = document.getElementById("color-scheme");
    if (themeGroup) {
      themeGroup.querySelectorAll("button[data-theme-val]").forEach(function (btn) {
        var on = btn.getAttribute("data-theme-val") === theme;
        btn.classList.toggle("active", on);
        btn.setAttribute("aria-pressed", on ? "true" : "false");
      });
    }
    var fontGroup = document.getElementById("font-face");
    if (fontGroup) {
      fontGroup.querySelectorAll("button[data-font-val]").forEach(function (btn) {
        var on = btn.getAttribute("data-font-val") === font;
        btn.classList.toggle("active", on);
        btn.setAttribute("aria-pressed", on ? "true" : "false");
      });
    }
  }

  function onReady(fn) {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", fn);
    } else {
      fn();
    }
  }

  function two(n) {
    return (n < 10 ? "0" : "") + n;
  }

  function sameDay(a, b) {
    return (
      a.getFullYear() === b.getFullYear() &&
      a.getMonth() === b.getMonth() &&
      a.getDate() === b.getDate()
    );
  }

  // The server label is UTC. Rewrite it from the viewer's local clock.
  function localTimeLabel(iso) {
    var t = new Date(iso);
    if (isNaN(t.getTime())) return null;
    var now = new Date();
    var hm = two(t.getHours()) + ":" + two(t.getMinutes());
    if (sameDay(t, now)) return "today " + hm;
    var yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    if (sameDay(t, yesterday)) return "yesterday " + hm;
    var months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    return t.getDate() + " " + months[t.getMonth()] + " " + t.getFullYear();
  }

  window.__gistLocalTime = localTimeLabel;

  function showLocalTimes() {
    Array.prototype.forEach.call(document.querySelectorAll("time[datetime]"), function (el) {
      var label = localTimeLabel(el.getAttribute("datetime"));
      if (label) el.textContent = label;
    });
  }

  function wireSearchShortcut() {
    var input = document.getElementById("inbox-search");
    if (!input) return;
    document.addEventListener("keydown", function (e) {
      if (e.key !== "/" || e.metaKey || e.ctrlKey || e.altKey) return;
      var tag = document.activeElement && document.activeElement.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || (document.activeElement && document.activeElement.isContentEditable)) {
        return;
      }
      e.preventDefault();
      input.focus();
      input.select();
    });
  }

  function wireTokenToggle() {
    var btn = document.getElementById("toggle-token");
    var input = document.getElementById("token");
    if (!btn || !input) return;
    btn.addEventListener("click", function () {
      var reveal = input.type === "password";
      input.type = reveal ? "text" : "password";
      btn.textContent = reveal ? "Hide" : "Show";
      btn.setAttribute("aria-label", reveal ? "Hide token" : "Show token");
    });
  }

  function wireDropzone() {
    var zone = document.getElementById("file-dropzone");
    var input = document.getElementById("file");
    var label = document.getElementById("file-dropzone-name");
    if (!zone || !input) return;
    function showName() {
      if (!label) return;
      var f = input.files && input.files[0];
      label.textContent = f ? f.name : "";
    }
    input.addEventListener("change", showName);
    ["dragenter", "dragover"].forEach(function (ev) {
      zone.addEventListener(ev, function (e) {
        e.preventDefault();
        zone.classList.add("is-dragover");
      });
    });
    ["dragleave", "drop"].forEach(function (ev) {
      zone.addEventListener(ev, function (e) {
        e.preventDefault();
        zone.classList.remove("is-dragover");
      });
    });
    zone.addEventListener("drop", function (e) {
      var files = e.dataTransfer && e.dataTransfer.files;
      if (!files || !files.length) return;
      try {
        input.files = files;
      } catch (err) {}
      showName();
    });
  }

  onReady(function () {
    showLocalTimes();
    syncButtons();

    var themeGroup = document.getElementById("color-scheme");
    if (themeGroup) {
      themeGroup.querySelectorAll("button[data-theme-val]").forEach(function (btn) {
        btn.addEventListener("click", function () {
          var t = btn.getAttribute("data-theme-val");
          if (t !== "light" && t !== "dark") t = "auto";
          try {
            localStorage.setItem(THEME_KEY, t);
          } catch (e) {}
          apply(t, font);
        });
      });
    }

    var fontGroup = document.getElementById("font-face");
    if (fontGroup) {
      fontGroup.querySelectorAll("button[data-font-val]").forEach(function (btn) {
        btn.addEventListener("click", function () {
          var f = btn.getAttribute("data-font-val") === "vie" ? "vie" : "eng";
          try {
            localStorage.setItem(FONT_KEY, f);
          } catch (e) {}
          apply(theme, f);
        });
      });
    }

    wireSearchShortcut();
    wireTokenToggle();
    wireDropzone();
  });
})();
