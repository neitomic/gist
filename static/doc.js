(function () {
  var KEY = "gist-code-theme";
  var theme = null;
  try {
    theme = localStorage.getItem(KEY);
  } catch (e) {}
  if (!theme) theme = "auto";
  document.documentElement.setAttribute("data-code-theme", theme);

  var TOC_KEY = "gist-toc";
  var tocOn = true;
  try {
    tocOn = localStorage.getItem(TOC_KEY) !== "off";
  } catch (e) {}
  document.documentElement.setAttribute("data-toc", tocOn ? "on" : "off");

  var WIDTH_KEY = "gist-width";
  var pageWidth = "s";
  try {
    var storedWidth = localStorage.getItem(WIDTH_KEY);
    if (storedWidth === "m" || storedWidth === "l") pageWidth = storedWidth;
  } catch (e) {}
  document.documentElement.setAttribute("data-width", pageWidth);

  var COMMENTS_KEY = "gist-comments";
  var RESOLVED_KEY = "gist-comments-resolved";
  var commentsOn = true;
  var showResolved = false;
  try {
    commentsOn = localStorage.getItem(COMMENTS_KEY) !== "off";
    showResolved = localStorage.getItem(RESOLVED_KEY) === "on";
  } catch (e) {}
  document.documentElement.setAttribute("data-comments", commentsOn ? "on" : "off");

  function onReady(fn) {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", fn);
    } else {
      fn();
    }
  }

  onReady(function () {
    var sel = document.getElementById("code-theme");
    if (sel) {
      sel.value = theme;
      sel.addEventListener("change", function () {
        theme = sel.value || "auto";
        try {
          localStorage.setItem(KEY, theme);
        } catch (e) {}
        document.documentElement.setAttribute("data-code-theme", theme);
      });
    }
    wireTocToggle();
    wirePageWidth();
    wirePreviewViewport();
    wireDocMenu();
    addCopyButtons();
    watchToc();
    loadMermaid();
    wireInlineSvgs();
    wireDiagramMotion();
    wireImageZoom();
    wireComments();
  });

  var expandedMermaid = null;
  var activeDiagramControls = null;
  var diagramOutsideWired = false;
  var MOUSE_HIDE_MS = 2200;
  var TOUCH_HIDE_MS = 3000;

  function wireDocMenu() {
    var btn = document.getElementById("doc-more-btn");
    var menu = document.getElementById("doc-more-menu");
    if (!btn || !menu) return;
    function setOpen(open) {
      menu.hidden = !open;
      btn.setAttribute("aria-expanded", open ? "true" : "false");
      if (!open) resetDelete();
    }
    btn.addEventListener("click", function (e) {
      e.stopPropagation();
      setOpen(menu.hidden);
    });
    document.addEventListener("click", function (e) {
      if (!menu.hidden && !menu.contains(e.target) && e.target !== btn) setOpen(false);
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && !menu.hidden) setOpen(false);
    });
    var printBtn = document.getElementById("doc-print-btn");
    if (printBtn) {
      printBtn.addEventListener("click", function () {
        setOpen(false);
        window.print();
      });
    }
    var delForm = document.getElementById("doc-delete-form");
    var delBtn = document.getElementById("doc-delete-btn");
    function resetDelete() {
      if (!delBtn) return;
      delBtn.dataset.confirm = "0";
      delBtn.textContent = "Delete document";
    }
    if (delForm && delBtn) {
      delForm.addEventListener("submit", function (e) {
        if (delBtn.dataset.confirm !== "1") {
          e.preventDefault();
          delBtn.dataset.confirm = "1";
          delBtn.textContent = "Confirm delete?";
        }
      });
    }
  }

  function wireTocToggle() {
    var box = document.getElementById("toc-toggle");
    if (!box) return;
    box.checked = tocOn;
    box.addEventListener("change", function () {
      tocOn = box.checked;
      try {
        localStorage.setItem(TOC_KEY, tocOn ? "on" : "off");
      } catch (e) {}
      document.documentElement.setAttribute("data-toc", tocOn ? "on" : "off");
    });
  }

  function wirePageWidth() {
    var radios = document.querySelectorAll('.width-pick input[name="page-width"]');
    if (!radios.length) return;
    Array.prototype.forEach.call(radios, function (radio) {
      radio.checked = radio.value === pageWidth;
      radio.addEventListener("change", function () {
        if (!radio.checked) return;
        var next = radio.value === "m" || radio.value === "l" ? radio.value : "s";
        pageWidth = next;
        try {
          localStorage.setItem(WIDTH_KEY, next);
        } catch (e) {}
        document.documentElement.setAttribute("data-width", next);
      });
    });
  }

  function wirePreviewViewport() {
    var group = document.getElementById("preview-viewport");
    var stage = document.getElementById("preview-stage");
    if (!group || !stage) return;
    var KEY_VP = "gist-preview-viewport";
    function applyViewport(vp) {
      if (vp !== "mobile" && vp !== "tablet") vp = "full";
      stage.setAttribute("data-viewport", vp);
      group.querySelectorAll("button[data-viewport]").forEach(function (btn) {
        var active = btn.getAttribute("data-viewport") === vp;
        btn.classList.toggle("active", active);
        btn.setAttribute("aria-pressed", active ? "true" : "false");
      });
    }
    var saved = "full";
    try {
      saved = localStorage.getItem(KEY_VP) || "full";
    } catch (e) {}
    applyViewport(saved);
    group.querySelectorAll("button[data-viewport]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var next = btn.getAttribute("data-viewport") || "full";
        try {
          localStorage.setItem(KEY_VP, next);
        } catch (e) {}
        applyViewport(next);
      });
    });
  }

  function addCopyButtons() {
    document.querySelectorAll("article.doc .code-block").forEach(function (block) {
      if (block.querySelector(".copy-btn")) return;
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "copy-btn";
      btn.textContent = "Copy";
      btn.addEventListener("click", function () {
        var code = block.querySelector("pre");
        var text = code ? code.innerText : "";
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(text).then(
            function () {
              btn.textContent = "Copied";
              setTimeout(function () {
                btn.textContent = "Copy";
              }, 1200);
            },
            function () {}
          );
        }
      });
      var meta = block.querySelector(".code-meta");
      if (meta) meta.appendChild(btn);
      else block.insertBefore(btn, block.firstChild);
    });
  }

  function watchToc() {
    var links = Array.prototype.slice.call(document.querySelectorAll(".toc a[href^='#']"));
    if (!links.length || !("IntersectionObserver" in window)) return;
    var map = {};
    links.forEach(function (a) {
      map[decodeURIComponent(a.getAttribute("href").slice(1))] = a;
    });
    var observer = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          var a = map[entry.target.id];
          if (!a) return;
          if (entry.isIntersecting) {
            links.forEach(function (l) {
              l.classList.remove("active");
            });
            a.classList.add("active");
          }
        });
      },
      { rootMargin: "0px 0px -70% 0px", threshold: 0.1 }
    );
    Object.keys(map).forEach(function (id) {
      var el = document.getElementById(id);
      if (el) observer.observe(el);
    });
  }

  var imageZoom = null;
  var openCommentForElement = null;

  function canCommentDoc() {
    var article = document.querySelector("article.doc");
    return !!(article && article.getAttribute("data-comments-url"));
  }

  function imageQuote(img) {
    var block = blockOf(img);
    if (block) {
      var cap = block.querySelector("figcaption");
      if (cap && cap.textContent && cap.textContent.trim()) {
        return cap.textContent.trim().replace(/\s+/g, " ").slice(0, 160);
      }
    }
    var alt = (img.getAttribute("alt") || "").trim().replace(/\s+/g, " ");
    if (alt) return alt.slice(0, 160);
    var src = img.getAttribute("src") || img.src || "";
    var clean = src.split("?")[0].split("#")[0];
    var parts = clean.split("/");
    return decodeURIComponent(parts[parts.length - 1] || "image");
  }

  // A click opens the picture to the window. Another click shows it at its
  // own pixel size when that is larger, so a screenshot can be read. Escape,
  // Close, or the dimmed margin puts it back.
  function wireImageZoom() {
    var commentable = canCommentDoc();
    document.querySelectorAll("article.doc img").forEach(function (img) {
      img.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        openImage(img);
      });
      if (!commentable || !blockOf(img)) return;
      if (img.parentElement && img.parentElement.classList.contains("img-wrap")) return;
      var wrap = document.createElement("span");
      wrap.className = "img-wrap";
      img.parentNode.insertBefore(wrap, img);
      wrap.appendChild(img);
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "img-comment-btn";
      btn.textContent = "Comment";
      btn.setAttribute("aria-label", "Comment on this image");
      btn.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        if (openCommentForElement) {
          openCommentForElement(img, imageQuote(img), btn.getBoundingClientRect());
        }
      });
      wrap.appendChild(btn);
    });
  }

  function openImage(img) {
    closeImage();
    var back = document.createElement("div");
    back.className = "img-backdrop";
    var stage = document.createElement("div");
    stage.className = "img-stage";
    var view = document.createElement("img");
    view.src = img.currentSrc || img.src;
    view.alt = img.alt || "";
    var actions = document.createElement("div");
    actions.className = "img-zoom-actions";
    if (canCommentDoc() && blockOf(img)) {
      var commentBtn = document.createElement("button");
      commentBtn.type = "button";
      commentBtn.className = "img-zoom-close";
      commentBtn.textContent = "Comment";
      commentBtn.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        closeImage();
        if (openCommentForElement) {
          openCommentForElement(img, imageQuote(img), img.getBoundingClientRect());
        }
      });
      actions.appendChild(commentBtn);
    }
    var close = document.createElement("button");
    close.type = "button";
    close.className = "img-zoom-close";
    close.textContent = "Close";
    actions.appendChild(close);
    var zoomed = false;
    function fit() {
      zoomed = false;
      view.classList.remove("is-zoomed");
      view.style.width = "";
    }
    function enlarge() {
      var shown = view.getBoundingClientRect().width || view.clientWidth;
      var natural = view.naturalWidth || 0;
      var target = natural > shown + 8 ? natural : Math.round((shown || natural) * 2);
      if (!target) return;
      zoomed = true;
      view.classList.add("is-zoomed");
      view.style.width = target + "px";
    }
    view.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      if (zoomed) fit();
      else enlarge();
    });
    function shut(e) {
      if (e) {
        e.preventDefault();
        e.stopPropagation();
      }
      closeImage();
    }
    back.addEventListener("click", shut);
    stage.addEventListener("click", shut);
    close.addEventListener("click", shut);
    document.body.appendChild(back);
    document.body.appendChild(stage);
    stage.appendChild(view);
    document.body.appendChild(actions);
    document.body.classList.add("has-img-overlay");
    function onKey(e) {
      if (e.key === "Escape") closeImage();
    }
    document.addEventListener("keydown", onKey);
    imageZoom = { back: back, stage: stage, close: actions, onKey: onKey };
  }

  function closeImage() {
    if (!imageZoom) return;
    document.removeEventListener("keydown", imageZoom.onKey);
    ["back", "stage", "close"].forEach(function (key) {
      var node = imageZoom[key];
      if (node && node.parentNode) node.parentNode.removeChild(node);
    });
    document.body.classList.remove("has-img-overlay");
    imageZoom = null;
  }

  function loadMermaid() {
    var blocks = document.querySelectorAll("pre.mermaid");
    if (!blocks.length) return;
    blocks.forEach(function (pre) {
      var wrap = pre.closest && pre.closest(".mermaid-wrap");
      if (wrap && !wrap.dataset.mermaidSource) {
        wrap.dataset.mermaidSource = (pre.textContent || "").trim().replace(/\s+/g, " ");
      }
    });
    var s = document.createElement("script");
    s.src = "/static/mermaid.min.js";
    s.onload = function () {
      if (!window.mermaid) return;
      var codeTheme = document.documentElement.getAttribute("data-code-theme");
      var pageTheme = document.documentElement.getAttribute("data-theme");
      var pageDark =
        pageTheme === "dark" ||
        (pageTheme !== "light" &&
          window.matchMedia &&
          window.matchMedia("(prefers-color-scheme: dark)").matches);
      var dark =
        codeTheme === "ocean-dark" ||
        codeTheme === "mocha" ||
        codeTheme === "eighties" ||
        codeTheme === "solarized-dark" ||
        (codeTheme === "auto" && pageDark);
      window.mermaid.initialize({
        startOnLoad: false,
        securityLevel: "strict",
        theme: dark ? "dark" : "default",
      });
      var done = window.mermaid.run({ querySelector: "pre.mermaid" });
      if (done && typeof done.then === "function") {
        done.then(wireMermaidZoom).catch(wireMermaidZoom);
      } else {
        wireMermaidZoom();
      }
    };
    document.head.appendChild(s);
  }

  function wireInlineSvgs() {
    document.querySelectorAll("article.doc .diagram-wrap").forEach(function (wrap) {
      if (wrap.querySelector("svg")) enhanceMermaid(wrap);
    });
  }

  function wireMermaidZoom() {
    document.querySelectorAll("article.doc .mermaid-wrap").forEach(function (wrap) {
      if (wrap.querySelector("svg")) enhanceMermaid(wrap);
      else watchMermaidSvg(wrap);
    });
  }

  function wireDiagramMotion() {
    var roots = document.querySelectorAll("article.doc [data-motion-root]");
    if (!roots.length) return;
    var params = new URLSearchParams(window.location.search);
    var staticOverride =
      params.get("motion") === "static" ||
      document.documentElement.dataset.motion === "static";
    var requestedStep = params.get("step");
    var reduce =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)");

    roots.forEach(function (root) {
      if (root.classList.contains("motion-ready")) return;
      var count = Number(root.dataset.stepCount);
      if (!isFinite(count) || count <= 0) return;
      var hold =
        parseFloat(getComputedStyle(root).getPropertyValue("--motion-hold")) || 720;
      var parsedStep =
        requestedStep !== null && /^\d+$/.test(requestedStep)
          ? Number(requestedStep)
          : null;
      var exactStep =
        params.get("motion") === "step" &&
        parsedStep !== null &&
        parsedStep >= 0 &&
        parsedStep <= count
          ? parsedStep
          : null;
      var items = Array.prototype.slice.call(
        root.querySelectorAll("[data-motion-item]")
      );
      var labels = [];
      for (var idx = 0; idx <= count; idx++) {
        if (idx === 0) {
          labels.push("Ready");
        } else {
          labels.push(
            items
              .filter(function (item) {
                return (
                  !item.hasAttribute("data-motion-decorative") &&
                  Number(item.dataset.step) === idx
                );
              })
              .map(function (item) {
                return item.getAttribute("aria-label") || "";
              })
              .filter(Boolean)
              .join("; ")
          );
        }
      }
      var controls = root.querySelector("[data-motion-controls]");
      var status = root.querySelector("[data-motion-status]");
      var visibleStep = root.querySelector("[data-motion-step-label]");
      var step = count;
      var timer = 0;
      var playing = false;
      var stepBeforeReduce = 0;
      var resumeAfterReduce = root.dataset.motionMode === "reveal";

      function btn(action) {
        return controls
          ? controls.querySelector('[data-motion-action="' + action + '"]')
          : null;
      }
      function clearClock() {
        if (timer) {
          window.clearTimeout(timer);
          timer = 0;
        }
      }
      function setStatus(text) {
        if (status) status.textContent = text;
      }
      function announce() {
        setStatus("Step " + step + " of " + count + ": " + (labels[step] || "Complete"));
      }
      function setControlsAvailable(available) {
        if (!controls) return;
        controls.hidden = !available;
        controls.setAttribute("aria-hidden", String(!available));
        controls.dataset.playbackDisabled = String(!available);
        controls.querySelectorAll("button").forEach(function (c) {
          c.disabled = !available;
        });
      }
      function render(next, userInitiated) {
        step = Math.max(0, Math.min(count, next));
        root.dataset.stepCurrent = String(step);
        root.dataset.frame =
          step === count ? "end" : step === 0 ? "start" : "step";
        items.forEach(function (item) {
          var itemStep = Number(item.dataset.step);
          item.classList.toggle("is-visible", itemStep <= step);
          item.classList.toggle("is-current", itemStep === step);
        });
        if (visibleStep) visibleStep.textContent = String(step);
        var unavailable = controls && controls.dataset.playbackDisabled === "true";
        var prevBtn = btn("prev");
        var nextBtn = btn("next");
        if (prevBtn) prevBtn.disabled = !!(unavailable || step === 0);
        if (nextBtn) nextBtn.disabled = !!(unavailable || step === count);
        if (userInitiated) announce();
      }
      function pause(userInitiated) {
        clearClock();
        playing = false;
        root.classList.remove("is-playing");
        var playBtn = btn("play");
        var pauseBtn = btn("pause");
        if (playBtn) playBtn.setAttribute("aria-pressed", "false");
        if (pauseBtn) pauseBtn.setAttribute("aria-pressed", "true");
        if (userInitiated) setStatus("Paused at step " + step + " of " + count);
      }
      function finish() {
        pause(false);
        root.dataset.frame = "end";
        setStatus("Complete · step " + count + " of " + count);
      }
      function tick() {
        if (!playing) return;
        if (step >= count) {
          finish();
          return;
        }
        render(step + 1, false);
        if (step >= count) {
          finish();
          return;
        }
        timer = window.setTimeout(tick, hold);
      }
      function play(fromStart, userInitiated) {
        clearClock();
        if (fromStart || step >= count) render(0, userInitiated);
        playing = true;
        root.classList.add("is-playing");
        var playBtn = btn("play");
        var pauseBtn = btn("pause");
        if (playBtn) playBtn.setAttribute("aria-pressed", "true");
        if (pauseBtn) pauseBtn.setAttribute("aria-pressed", "false");
        timer = window.setTimeout(tick, hold);
      }

      if (controls) {
        controls.addEventListener("click", function (event) {
          var button = event.target.closest("[data-motion-action]");
          if (!button) return;
          var action = button.dataset.motionAction;
          if (action === "play") play(false, true);
          if (action === "pause") pause(true);
          if (action === "replay") play(true, true);
          if (action === "prev") {
            pause(false);
            render(step - 1, true);
          }
          if (action === "next") {
            pause(false);
            render(step + 1, true);
          }
        });
      }

      root.addEventListener("keydown", function (event) {
        if (isField(event.target)) return;
        if (event.target.closest && event.target.closest("a[href]")) return;
        if (event.code === "Space" && !(event.target.closest && event.target.closest("button"))) {
          event.preventDefault();
          if (playing) pause(true);
          else play(false, true);
          return;
        }
        if (
          !event.ctrlKey &&
          !event.metaKey &&
          !event.altKey &&
          event.key &&
          event.key.toLowerCase() === "r"
        ) {
          event.preventDefault();
          play(true, true);
          return;
        }
        var target = null;
        if (event.key === "ArrowLeft") target = step - 1;
        else if (event.key === "ArrowRight") target = step + 1;
        else if (event.key === "Home") target = 0;
        else if (event.key === "End") target = count;
        if (target === null) return;
        event.preventDefault();
        pause(false);
        render(target, true);
      });

      document.addEventListener("visibilitychange", function () {
        if (document.visibilityState === "hidden" && playing) pause(false);
      });

      var isReduced = !!(reduce && reduce.matches);
      if (reduce && reduce.addEventListener) {
        reduce.addEventListener("change", function (event) {
          if (event.matches && root.dataset.motionState !== "reduced") {
            stepBeforeReduce = step;
            resumeAfterReduce = playing;
          }
          pause(false);
          if (event.matches) {
            setControlsAvailable(false);
            render(count, false);
            root.dataset.frame = "static";
            root.dataset.motionState = "reduced";
            setStatus("Reduced motion · complete static frame");
          } else if (staticOverride || root.dataset.motionMode === "none") {
            setControlsAvailable(false);
            render(count, false);
            root.dataset.frame = "static";
            root.dataset.motionState = "static";
            setStatus("Static frame · complete diagram");
          } else {
            delete root.dataset.motionState;
            setControlsAvailable(true);
            render(stepBeforeReduce, false);
            setStatus("Ready · step " + step + " of " + count);
            if (resumeAfterReduce && root.dataset.motionMode === "reveal") {
              play(false, false);
            }
            resumeAfterReduce = false;
          }
        });
      }

      if (staticOverride || root.dataset.motionMode === "none") {
        pause(false);
        setControlsAvailable(false);
        render(count, false);
        root.dataset.frame = "static";
        root.dataset.motionState = "static";
        setStatus("Static frame · complete diagram");
      } else if (exactStep !== null) {
        pause(false);
        setControlsAvailable(false);
        render(exactStep, false);
        root.dataset.frame = "step";
        root.dataset.motionState = "test";
      } else if (isReduced) {
        // Respect reduced motion by skipping autoplay and showing the complete
        // diagram, while keeping manual step controls available.
        pause(false);
        setControlsAvailable(true);
        render(count, false);
        root.dataset.motionState = "reduced";
        setStatus("Reduced motion · step " + count + " of " + count);
      } else if (root.dataset.motionMode === "reveal") {
        setControlsAvailable(true);
        render(0, false);
        play(false, false);
      } else {
        pause(false);
        setControlsAvailable(true);
        render(count, false);
        setStatus("Ready · step " + count + " of " + count);
      }
      root.classList.add("motion-ready");
    });
  }

  function watchMermaidSvg(wrap) {
    var obs = new MutationObserver(function () {
      if (wrap.querySelector("svg")) {
        obs.disconnect();
        enhanceMermaid(wrap);
      }
    });
    obs.observe(wrap, { childList: true, subtree: true });
  }

  function ensureDiagramOutsideListener() {
    if (diagramOutsideWired) return;
    diagramOutsideWired = true;
    var lastScrollY = window.scrollY || 0;
    document.addEventListener("pointerdown", function (e) {
      if (
        activeDiagramControls &&
        !activeDiagramControls.wrap.contains(e.target)
      ) {
        hideDiagramControls(activeDiagramControls);
      }
    });
    window.addEventListener(
      "scroll",
      function () {
        var y = window.scrollY || 0;
        var delta = Math.abs(y - lastScrollY);
        lastScrollY = y;
        if (delta < 12) return;
        if (!activeDiagramControls || activeDiagramControls.expanded) return;
        activeDiagramControls.toolbarHovered = false;
        hideDiagramControls(activeDiagramControls);
      },
      { passive: true }
    );
  }

  function clearDiagramHideTimer(state) {
    if (state.hideTimer) {
      clearTimeout(state.hideTimer);
      state.hideTimer = null;
    }
  }

  function toolbarHasVisibleFocus(state) {
    if (!state.toolbar) return false;
    try {
      return !!state.toolbar.querySelector(":focus-visible");
    } catch (e) {
      return false;
    }
  }

  function scheduleDiagramHide(state, delay) {
    clearDiagramHideTimer(state);
    if (!state.controlsVisible) return;
    if (state.toolbarHovered || toolbarHasVisibleFocus(state)) return;
    state.hideTimer = setTimeout(function () {
      state.hideTimer = null;
      if (state.toolbarHovered || toolbarHasVisibleFocus(state)) return;
      hideDiagramControls(state);
    }, delay);
  }

  function showDiagramControls(state, delay) {
    if (activeDiagramControls && activeDiagramControls !== state) {
      hideDiagramControls(activeDiagramControls);
    }
    state.controlsVisible = true;
    state.wrap.classList.add("is-controls-visible");
    activeDiagramControls = state;
    scheduleDiagramHide(state, delay || TOUCH_HIDE_MS);
  }

  function hideDiagramControls(state) {
    clearDiagramHideTimer(state);
    state.controlsVisible = false;
    state.wrap.classList.remove("is-controls-visible");
    if (activeDiagramControls === state) activeDiagramControls = null;
    var active = document.activeElement;
    if (
      active &&
      state.toolbar &&
      state.toolbar.contains(active) &&
      !toolbarHasVisibleFocus(state)
    ) {
      try {
        active.blur();
      } catch (e) {}
    }
  }

  function enhanceMermaid(wrap) {
    if (!wrap || wrap.classList.contains("is-zoomable")) return;
    var svg = wrap.querySelector("svg");
    if (!svg) return;
    wrap.classList.add("is-zoomable");
    ensureDiagramOutsideListener();

    var toolbar = document.createElement("div");
    toolbar.className = "mermaid-toolbar";
    toolbar.setAttribute("role", "group");
    toolbar.setAttribute("aria-label", "Diagram zoom");

    var btnOut = mermaidBtn("−", "Zoom out", "out");
    var label = document.createElement("span");
    label.className = "mermaid-zoom-label";
    label.setAttribute("aria-live", "polite");
    label.textContent = "100%";
    var btnIn = mermaidBtn("+", "Zoom in", "in");
    var btnReset = mermaidBtn("Reset", "Reset zoom", "reset");
    var btnExpand = mermaidBtn("Expand", "Expand diagram", "expand");
    btnExpand.setAttribute("aria-expanded", "false");
    var btnComment = null;
    if (canCommentDoc() && blockOf(wrap)) {
      btnComment = mermaidBtn("Comment", "Comment on this diagram", "comment");
      toolbar.appendChild(btnComment);
    }
    toolbar.appendChild(btnOut);
    toolbar.appendChild(label);
    toolbar.appendChild(btnIn);
    toolbar.appendChild(btnReset);
    toolbar.appendChild(btnExpand);

    var viewport = document.createElement("div");
    viewport.className = "mermaid-viewport";
    var stage = document.createElement("div");
    stage.className = "mermaid-stage";
    while (wrap.firstChild) wrap.removeChild(wrap.firstChild);
    stage.appendChild(svg);
    viewport.appendChild(stage);
    wrap.appendChild(toolbar);
    wrap.appendChild(viewport);

    svg.style.maxWidth = "none";
    svg.style.maxHeight = "none";
    var nat = naturalSize(svg);
    svg.setAttribute("width", String(nat.w));
    svg.setAttribute("height", String(nat.h));
    svg.style.width = nat.w + "px";
    svg.style.height = nat.h + "px";
    svg.style.transformOrigin = "0 0";

    var state = {
      wrap: wrap,
      toolbar: toolbar,
      svg: svg,
      viewport: viewport,
      stage: stage,
      label: label,
      expandBtn: btnExpand,
      nat: nat,
      fit: 1,
      scale: 1,
      expanded: false,
      marker: null,
      prevScale: 1,
      prevScroll: [0, 0],
      pointers: {},
      pan: null,
      pinch: null,
      controlsVisible: false,
      hideTimer: null,
      toolbarHovered: false,
      toolbarPointerDown: false,
      lastToolbarPointerType: "",
      revealedByTapAt: 0,
      lastMouse: null,
      mouseWakeAnchor: null,
      tap: null,
      suppressClickUntil: 0,
    };
    state.fit = computeFit(state);
    state.scale = state.fit;
    applyMermaidLayout(state);
    requestAnimationFrame(function () {
      if (state.expanded) return;
      state.fit = computeFit(state);
      state.scale = state.fit;
      applyMermaidLayout(state);
    });

    function keepControlsAfterAction() {
      showDiagramControls(
        state,
        state.lastToolbarPointerType === "mouse" ? MOUSE_HIDE_MS : TOUCH_HIDE_MS
      );
    }

    toolbar.addEventListener(
      "click",
      function (e) {
        if (
          !state.toolbarPointerDown &&
          e.detail !== 0 &&
          Date.now() - state.revealedByTapAt < 400
        ) {
          e.preventDefault();
          e.stopPropagation();
        }
      },
      true
    );
    toolbar.addEventListener("pointerdown", function (e) {
      state.toolbarPointerDown = true;
      state.lastToolbarPointerType = e.pointerType || "";
      if (e.pointerType === "mouse") {
        state.toolbarHovered = true;
        showDiagramControls(state, MOUSE_HIDE_MS);
      } else {
        showDiagramControls(state, TOUCH_HIDE_MS);
      }
    });
    toolbar.addEventListener("pointerenter", function (e) {
      if (e.pointerType !== "mouse") return;
      state.toolbarHovered = true;
      clearDiagramHideTimer(state);
    });
    toolbar.addEventListener("pointermove", function (e) {
      if (e.pointerType !== "mouse") return;
      state.toolbarHovered = true;
      clearDiagramHideTimer(state);
    });
    toolbar.addEventListener("pointerleave", function (e) {
      if (e.pointerType !== "mouse") return;
      state.toolbarHovered = false;
      scheduleDiagramHide(state, MOUSE_HIDE_MS);
    });
    toolbar.addEventListener("focusin", function () {
      if (toolbarHasVisibleFocus(state)) {
        showDiagramControls(state, TOUCH_HIDE_MS);
      }
    });
    toolbar.addEventListener("focusout", function (e) {
      if (e.relatedTarget && toolbar.contains(e.relatedTarget)) return;
      if (state.toolbarHovered) return;
      if (e.relatedTarget && !wrap.contains(e.relatedTarget)) {
        hideDiagramControls(state);
      } else if (state.controlsVisible) {
        scheduleDiagramHide(
          state,
          state.lastToolbarPointerType === "mouse" ? MOUSE_HIDE_MS : TOUCH_HIDE_MS
        );
      }
    });

    wrap.addEventListener("pointerenter", function (e) {
      if (e.pointerType !== "mouse") return;
      if (Object.keys(state.pointers).length > 0) return;
      state.lastMouse = { x: e.clientX, y: e.clientY };
      state.mouseWakeAnchor = null;
      if (toolbar.contains(e.target)) state.toolbarHovered = true;
      showDiagramControls(state, MOUSE_HIDE_MS);
    });
    wrap.addEventListener("pointermove", function (e) {
      if (e.pointerType !== "mouse") return;
      if (Object.keys(state.pointers).length > 0) return;
      if (toolbar.contains(e.target)) {
        state.toolbarHovered = true;
        showDiagramControls(state, MOUSE_HIDE_MS);
        return;
      }
      if (state.mouseWakeAnchor) {
        var wx = e.clientX - state.mouseWakeAnchor.x;
        var wy = e.clientY - state.mouseWakeAnchor.y;
        if (wx * wx + wy * wy < 144) return;
        state.mouseWakeAnchor = null;
      }
      if (state.lastMouse) {
        var dx = e.clientX - state.lastMouse.x;
        var dy = e.clientY - state.lastMouse.y;
        if (dx * dx + dy * dy < 9) return;
      }
      state.lastMouse = { x: e.clientX, y: e.clientY };
      showDiagramControls(state, MOUSE_HIDE_MS);
    });
    wrap.addEventListener("pointerleave", function (e) {
      if (e.pointerType !== "mouse") return;
      state.toolbarHovered = false;
      state.lastMouse = null;
      state.mouseWakeAnchor = null;
      hideDiagramControls(state);
    });

    btnOut.addEventListener("click", function () {
      zoomMermaid(state, 1 / 1.25);
      keepControlsAfterAction();
    });
    btnIn.addEventListener("click", function () {
      zoomMermaid(state, 1.25);
      keepControlsAfterAction();
    });
    btnReset.addEventListener("click", function () {
      resetMermaid(state);
      keepControlsAfterAction();
    });
    btnExpand.addEventListener("click", function () {
      if (state.expanded) collapseMermaid(state);
      else expandMermaid(state);
    });
    if (btnComment) {
      btnComment.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        hideDiagramControls(state);
        if (state.expanded) collapseMermaid(state);
        if (openCommentForElement) {
          var titleEl = svg.querySelector("title");
          var svgLabel =
            wrap.getAttribute("data-diagram-title") ||
            (titleEl && titleEl.textContent
              ? titleEl.textContent.trim().replace(/\s+/g, " ")
              : "") ||
            (svg.getAttribute("aria-label") || "").trim().replace(/\s+/g, " ");
          var src = (wrap.dataset.mermaidSource || svgLabel || "diagram").slice(0, 120);
          openCommentForElement(wrap, src, btnComment.getBoundingClientRect());
        }
      });
    }

    viewport.addEventListener(
      "wheel",
      function (e) {
        if (!(e.ctrlKey || e.metaKey)) return;
        e.preventDefault();
        var factor =
          e.deltaMode === 0 ? Math.exp(-e.deltaY * 0.01) : e.deltaY < 0 ? 1.2 : 1 / 1.2;
        zoomMermaidAt(state, factor, e.clientX, e.clientY);
        showDiagramControls(state, MOUSE_HIDE_MS);
      },
      { passive: false }
    );

    viewport.addEventListener("click", function (e) {
      if (Date.now() < state.suppressClickUntil) {
        e.preventDefault();
        e.stopPropagation();
      }
    });

    viewport.addEventListener("pointerdown", function (e) {
      if (e.button !== 0 && e.pointerType === "mouse") return;
      state.pointers[e.pointerId] = { x: e.clientX, y: e.clientY };
      if (Object.keys(state.pointers).length === 1) {
        state.tap = {
          id: e.pointerId,
          x: e.clientX,
          y: e.clientY,
          moved: false,
          time: Date.now(),
          pointerType: e.pointerType || "",
          link: !!(e.target && e.target.closest && e.target.closest("a[href]")),
        };
      } else {
        state.tap = null;
        if (state.controlsVisible) hideDiagramControls(state);
      }
      try {
        viewport.setPointerCapture(e.pointerId);
      } catch (err) {}
      mermaidGestureStart(state);
    });
    viewport.addEventListener("pointermove", function (e) {
      if (!state.pointers[e.pointerId]) return;
      state.pointers[e.pointerId] = { x: e.clientX, y: e.clientY };
      if (state.tap && state.tap.id === e.pointerId && !state.tap.moved) {
        var dx = e.clientX - state.tap.x;
        var dy = e.clientY - state.tap.y;
        if (dx * dx + dy * dy > 64) {
          state.tap.moved = true;
          if (state.controlsVisible) hideDiagramControls(state);
        }
      }
      mermaidGestureMove(state);
    });
    function pointerEnd(e, cancelled) {
      var remainingBefore = Object.keys(state.pointers).length;
      var tap = state.tap;
      var wasActive = !!state.pointers[e.pointerId];
      delete state.pointers[e.pointerId];
      mermaidGestureEnd(state);
      if (!wasActive) return;
      if (tap && tap.id === e.pointerId) {
        state.tap = null;
        if (
          !cancelled &&
          !tap.moved &&
          !tap.link &&
          remainingBefore === 1 &&
          Date.now() - tap.time < 500
        ) {
          if (tap.pointerType === "mouse") {
            if (state.controlsVisible) {
              hideDiagramControls(state);
              state.mouseWakeAnchor = { x: e.clientX, y: e.clientY };
              state.lastMouse = { x: e.clientX, y: e.clientY };
            } else {
              state.mouseWakeAnchor = null;
              state.lastMouse = { x: e.clientX, y: e.clientY };
              state.revealedByTapAt = Date.now();
              state.toolbarPointerDown = false;
              showDiagramControls(state, MOUSE_HIDE_MS);
            }
          } else {
            if (state.controlsVisible) {
              hideDiagramControls(state);
            } else {
              state.revealedByTapAt = Date.now();
              state.toolbarPointerDown = false;
              showDiagramControls(state, TOUCH_HIDE_MS);
            }
          }
        } else if (tap.moved) {
          state.suppressClickUntil = Date.now() + 300;
          if (tap.pointerType === "mouse") {
            state.mouseWakeAnchor = { x: e.clientX, y: e.clientY };
            state.lastMouse = { x: e.clientX, y: e.clientY };
          }
        }
      } else if (remainingBefore >= 2) {
        state.suppressClickUntil = Date.now() + 300;
      }
    }
    viewport.addEventListener("pointerup", function (e) {
      pointerEnd(e, false);
    });
    viewport.addEventListener("pointercancel", function (e) {
      pointerEnd(e, true);
    });

    state.onKey = function (e) {
      if (e.key === "Escape") {
        e.preventDefault();
        collapseMermaid(state);
      } else if (e.key === "+" || e.key === "=") {
        e.preventDefault();
        zoomMermaid(state, 1.25);
        showDiagramControls(state, MOUSE_HIDE_MS);
      } else if (e.key === "-" || e.key === "_") {
        e.preventDefault();
        zoomMermaid(state, 1 / 1.25);
        showDiagramControls(state, MOUSE_HIDE_MS);
      } else if (e.key === "0") {
        e.preventDefault();
        resetMermaid(state);
        showDiagramControls(state, MOUSE_HIDE_MS);
      }
    };

    var resizeTimer = null;
    window.addEventListener("resize", function () {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(function () {
        var oldFit = state.fit;
        state.fit = computeFit(state);
        if (Math.abs(state.scale - oldFit) < 0.02) state.scale = state.fit;
        applyMermaidLayout(state);
      }, 120);
    });
  }

  function mermaidBtn(text, aria, act) {
    var b = document.createElement("button");
    b.type = "button";
    b.className = "mermaid-btn";
    b.textContent = text;
    b.setAttribute("aria-label", aria);
    b.title = aria;
    b.setAttribute("data-act", act);
    return b;
  }

  function naturalSize(svg) {
    var w = 0;
    var h = 0;
    var vb = svg.viewBox;
    if (vb && vb.baseVal && vb.baseVal.width && vb.baseVal.height) {
      w = vb.baseVal.width;
      h = vb.baseVal.height;
    }
    if (!w || !h) {
      var aw = parseFloat(svg.getAttribute("width"));
      var ah = parseFloat(svg.getAttribute("height"));
      var widthAttr = svg.getAttribute("width") || "";
      if (aw && ah && widthAttr.indexOf("%") === -1) {
        w = w || aw;
        h = h || ah;
      }
    }
    if (!w || !h) {
      try {
        var box = svg.getBBox();
        w = w || box.width;
        h = h || box.height;
      } catch (e) {}
    }
    if (!w || !h) {
      w = w || svg.clientWidth || 800;
      h = h || svg.clientHeight || 400;
    }
    return { w: Math.max(w, 1), h: Math.max(h, 1) };
  }

  function computeFit(state) {
    var cs = window.getComputedStyle ? window.getComputedStyle(state.viewport) : null;
    var padX = cs ? (parseFloat(cs.paddingLeft) || 0) + (parseFloat(cs.paddingRight) || 0) : 32;
    var padY = cs ? (parseFloat(cs.paddingTop) || 0) + (parseFloat(cs.paddingBottom) || 0) : 32;
    var availW = Math.max(40, state.viewport.clientWidth - padX);
    var s = availW / state.nat.w;
    if (state.expanded) {
      var availH = Math.max(40, state.viewport.clientHeight - padY);
      s = Math.min(s, availH / state.nat.h);
    }
    if (s > 1) s = 1;
    if (!(s > 0) || !isFinite(s)) s = 1;
    return s;
  }

  function clampScale(state, s) {
    var min = state.fit * 0.5;
    var max = Math.max(6, state.fit * 8);
    if (s < min) return min;
    if (s > max) return max;
    return s;
  }

  function applyMermaidLayout(state) {
    var w = state.nat.w * state.scale;
    var h = state.nat.h * state.scale;
    state.stage.style.width = w + "px";
    state.stage.style.height = h + "px";
    state.svg.style.transform = "scale(" + state.scale + ")";
    var pct = Math.round((state.scale / state.fit) * 100);
    if (!isFinite(pct) || pct < 1) pct = 100;
    state.label.textContent = pct + "%";
  }

  function zoomMermaid(state, factor) {
    var r = state.viewport.getBoundingClientRect();
    zoomMermaidAt(state, factor, r.left + r.width / 2, r.top + r.height / 2);
  }

  function zoomMermaidAt(state, factor, clientX, clientY) {
    var old = state.scale;
    var next = clampScale(state, old * factor);
    if (Math.abs(next - old) < 0.0001) return;
    var rect = state.viewport.getBoundingClientRect();
    var x = clientX - rect.left;
    var y = clientY - rect.top;
    var contentX = (state.viewport.scrollLeft + x) / old;
    var contentY = (state.viewport.scrollTop + y) / old;
    state.scale = next;
    applyMermaidLayout(state);
    state.viewport.scrollLeft = contentX * next - x;
    state.viewport.scrollTop = contentY * next - y;
  }

  function resetMermaid(state) {
    state.fit = computeFit(state);
    state.scale = state.fit;
    applyMermaidLayout(state);
    state.viewport.scrollLeft = 0;
    state.viewport.scrollTop = 0;
  }

  function mermaidPointers(state) {
    var ids = Object.keys(state.pointers);
    var out = [];
    for (var i = 0; i < ids.length; i++) out.push(state.pointers[ids[i]]);
    return out;
  }

  function mermaidGestureStart(state) {
    var pts = mermaidPointers(state);
    if (pts.length >= 2) {
      state.pan = null;
      var dx = pts[0].x - pts[1].x;
      var dy = pts[0].y - pts[1].y;
      state.pinch = { dist: Math.sqrt(dx * dx + dy * dy) || 1 };
    } else if (pts.length === 1) {
      state.pinch = null;
      state.pan = { x: pts[0].x, y: pts[0].y };
    }
  }

  function mermaidGestureMove(state) {
    var pts = mermaidPointers(state);
    if (pts.length >= 2) {
      var dx = pts[0].x - pts[1].x;
      var dy = pts[0].y - pts[1].y;
      var dist = Math.sqrt(dx * dx + dy * dy) || 1;
      var midX = (pts[0].x + pts[1].x) / 2;
      var midY = (pts[0].y + pts[1].y) / 2;
      if (state.pinch) zoomMermaidAt(state, dist / state.pinch.dist, midX, midY);
      state.pinch = { dist: dist };
      state.pan = null;
      state.viewport.classList.add("is-panning");
    } else if (state.pan && pts.length === 1) {
      state.viewport.scrollLeft -= pts[0].x - state.pan.x;
      state.viewport.scrollTop -= pts[0].y - state.pan.y;
      state.pan = { x: pts[0].x, y: pts[0].y };
      state.viewport.classList.add("is-panning");
    }
  }

  function mermaidGestureEnd(state) {
    var pts = mermaidPointers(state);
    if (pts.length >= 2) {
      var dx = pts[0].x - pts[1].x;
      var dy = pts[0].y - pts[1].y;
      state.pinch = { dist: Math.sqrt(dx * dx + dy * dy) || 1 };
      state.pan = null;
    } else if (pts.length === 1) {
      state.pinch = null;
      state.pan = { x: pts[0].x, y: pts[0].y };
    } else {
      state.pinch = null;
      state.pan = null;
      state.viewport.classList.remove("is-panning");
    }
  }

  function expandMermaid(state) {
    if (state.expanded) return;
    var home = state.wrap.parentNode;
    if (!home) return;
    if (expandedMermaid && expandedMermaid !== state) collapseMermaid(expandedMermaid);
    state.marker = document.createComment("mermaid");
    home.insertBefore(state.marker, state.wrap);
    state.prevScale = state.scale;
    state.prevScroll = [state.viewport.scrollLeft, state.viewport.scrollTop];
    var back = document.createElement("div");
    back.className = "mermaid-backdrop";
    back.addEventListener("click", function () {
      collapseMermaid(state);
    });
    document.body.appendChild(back);
    document.body.appendChild(state.wrap);
    document.body.classList.add("has-mermaid-overlay");
    state.wrap.classList.add("is-expanded");
    state.expanded = true;
    state.backdrop = back;
    expandedMermaid = state;
    state.expandBtn.textContent = "Close";
    state.expandBtn.setAttribute("aria-label", "Close expanded diagram");
    state.expandBtn.title = "Close expanded diagram";
    state.expandBtn.setAttribute("aria-expanded", "true");
    state.toolbarHovered = false;
    state.lastMouse = null;
    state.mouseWakeAnchor = null;
    showDiagramControls(state, TOUCH_HIDE_MS);
    document.addEventListener("keydown", state.onKey);
    state.fit = computeFit(state);
    state.scale = state.fit;
    applyMermaidLayout(state);
    requestAnimationFrame(function () {
      if (!state.expanded) return;
      state.fit = computeFit(state);
      state.scale = state.fit;
      applyMermaidLayout(state);
    });
  }

  function collapseMermaid(state) {
    if (!state.expanded) return;
    document.removeEventListener("keydown", state.onKey);
    if (state.backdrop && state.backdrop.parentNode) {
      state.backdrop.parentNode.removeChild(state.backdrop);
    }
    state.backdrop = null;
    state.wrap.classList.remove("is-expanded");
    if (state.marker && state.marker.parentNode) {
      state.marker.parentNode.insertBefore(state.wrap, state.marker);
      state.marker.parentNode.removeChild(state.marker);
    }
    state.marker = null;
    state.expanded = false;
    if (expandedMermaid === state) expandedMermaid = null;
    document.body.classList.remove("has-mermaid-overlay");
    state.expandBtn.textContent = "Expand";
    state.expandBtn.setAttribute("aria-label", "Expand diagram");
    state.expandBtn.title = "Expand diagram";
    state.expandBtn.setAttribute("aria-expanded", "false");
    state.toolbarHovered = false;
    state.lastMouse = null;
    state.mouseWakeAnchor = null;
    hideDiagramControls(state);
    state.fit = computeFit(state);
    state.scale = state.prevScale;
    applyMermaidLayout(state);
    state.viewport.scrollLeft = state.prevScroll[0];
    state.viewport.scrollTop = state.prevScroll[1];
  }

  function wireComments() {
    var dataNode = document.getElementById("doc-comments");
    var article = document.querySelector("article.doc");
    if (!dataNode || !article || !article.getAttribute("data-comments-url")) return;
    var data;
    try {
      data = JSON.parse(dataNode.textContent || "{}");
    } catch (e) {
      return;
    }
    var comments = data.comments || [];
    var url = article.getAttribute("data-comments-url");
    var rail = document.getElementById("comment-rail");
    var lostHost = document.getElementById("comment-lost");
    var toggle = document.getElementById("comments-toggle");
    var savedRange = null;
    var focusedHash = false;
    var hint = null;
    var hintSel = null;
    var composer = null;
    var popover = null;
    var popoverId = null;
    var resolvedToggle = null;
    var drafts = {};
    var lastRailMode = railMode();
    var resizeTimer = null;

    function shown(c) {
      return showResolved || !c.resolved;
    }

    function hasResolvedComments() {
      return comments.some(function (c) { return c.resolved; });
    }

    function toggleResolved() {
      showResolved = !showResolved;
      try { localStorage.setItem(RESOLVED_KEY, showResolved ? "on" : "off"); } catch (e) {}
      paint();
    }

    function railMode() {
      if (!commentsOn) return false;
      if (document.documentElement.getAttribute("data-width") === "l") return false;
      return window.innerWidth >= 1120;
    }

    function setComments(on) {
      commentsOn = on;
      try {
        localStorage.setItem(COMMENTS_KEY, on ? "on" : "off");
      } catch (e) {}
      document.documentElement.setAttribute("data-comments", on ? "on" : "off");
      if (toggle) toggle.setAttribute("aria-pressed", on ? "true" : "false");
      if (!on) {
        closePopover();
        closeComposer(false);
        hideHint();
      }
      paint();
    }

    function updateToggle() {
      if (!toggle) return;
      var open = comments.filter(function (c) { return !c.resolved; }).length;
      toggle.textContent = "Comments";
      if (open) {
        toggle.appendChild(document.createTextNode(" "));
        var num = document.createElement("span");
        num.className = "badge-num";
        num.textContent = String(open);
        toggle.appendChild(num);
      }
      toggle.setAttribute("aria-pressed", commentsOn ? "true" : "false");
      var showActionBtn = commentsOn && !railMode() && hasResolvedComments();
      if (showActionBtn) {
        if (!resolvedToggle) {
          resolvedToggle = document.createElement("button");
          resolvedToggle.type = "button";
          resolvedToggle.className = "tool-btn";
          resolvedToggle.id = "comments-resolved-toggle";
          resolvedToggle.addEventListener("click", toggleResolved);
          if (toggle.parentNode) toggle.parentNode.insertBefore(resolvedToggle, toggle.nextSibling);
        }
        resolvedToggle.textContent = showResolved ? "Hide resolved" : "Show resolved";
        resolvedToggle.hidden = false;
      } else if (resolvedToggle) {
        resolvedToggle.hidden = true;
      }
    }

    function isDiagramWrap(el) {
      return !!(el && (el.classList.contains("mermaid-wrap") || el.classList.contains("diagram-wrap")));
    }

    function isMediaBlock(block) {
      if (!block) return false;
      return isDiagramWrap(block) || !!block.querySelector(".mermaid-wrap, .diagram-wrap, img, video, audio");
    }

    function mediaKindLabel(block) {
      if (!block) return "On this passage";
      if (isDiagramWrap(block) || block.querySelector(".mermaid-wrap, .diagram-wrap")) return "On this diagram";
      if (block.querySelector("img, video, audio")) return "On this image";
      return "On this passage";
    }

    openCommentForElement = function (el, quote, rect) {
      var block = blockOf(el);
      if (!block || !quote) return;
      if (!commentsOn) setComments(true);
      openComposer({
        quote: quote,
        prefix: "",
        suffix: "",
        block: block.getAttribute("data-block") || "",
        range: null,
        rect: rect || block.getBoundingClientRect(),
      });
    };

    function setActiveComment(id) {
      article.querySelectorAll("mark.gist-comment.is-active, .has-comment-media.is-active").forEach(function (el) {
        if (!id || (el.dataset.comment !== id && el.dataset.mediaComment !== id)) {
          el.classList.remove("is-active");
        }
      });
      document.querySelectorAll(".comment-card.is-active").forEach(function (el) {
        if (!id || el.dataset.comment !== id) el.classList.remove("is-active");
      });
      if (!id) return;
      article
        .querySelectorAll('mark.gist-comment[data-comment="' + cssEscape(id) + '"]')
        .forEach(function (el) { el.classList.add("is-active"); });
      var c = comments.filter(function (item) { return item.id === id; })[0];
      if (c && c.block) {
        var blk = article.querySelector('.has-comment-media[data-block="' + cssEscape(c.block) + '"]');
        if (blk) blk.classList.add("is-active");
      }
      document
        .querySelectorAll('.comment-card[data-comment="' + cssEscape(id) + '"]')
        .forEach(function (el) { el.classList.add("is-active"); });
    }

    function clearMarks() {
      article.querySelectorAll("mark.gist-comment").forEach(function (mark) {
        var parent = mark.parentNode;
        if (!parent) return;
        while (mark.firstChild) parent.insertBefore(mark.firstChild, mark);
        parent.removeChild(mark);
        if (parent.normalize) parent.normalize();
      });
      article.querySelectorAll(".has-comment-changed").forEach(function (el) {
        el.classList.remove("has-comment-changed");
        delete el.dataset.changedComment;
      });
      article.querySelectorAll(".has-comment-media").forEach(function (el) {
        el.classList.remove("has-comment-media", "is-active");
        delete el.dataset.mediaComment;
      });
    }

    function paint() {
      lastRailMode = railMode();
      clearMarks();
      updateToggle();
      var placed = [];
      comments.forEach(function (c) {
        if (!shown(c)) return;
        var block = c.block ? article.querySelector('[data-block="' + cssEscape(c.block) + '"]') : null;
        if (c.anchor === "lost" || !block) {
          c._where = "lost";
          return;
        }
        var range = isMediaBlock(block) && isDiagramWrap(block)
          ? null
          : findQuote(block, c.quote, c.prefix, c.suffix);
        if (!range) {
          if (c.anchor !== "changed" && isMediaBlock(block)) {
            block.classList.add("has-comment-media");
            if (!block.dataset.mediaComment) block.dataset.mediaComment = c.id;
            c._where = "media";
          } else {
            block.classList.add("has-comment-changed");
            if (!block.dataset.changedComment) block.dataset.changedComment = c.id;
            c._where = "block";
          }
          placed.push(c);
          return;
        }
        var mark = wrapRange(range, c.id);
        if (mark) c._where = "mark";
        else if (c.anchor !== "changed" && isMediaBlock(block)) {
          block.classList.add("has-comment-media");
          if (!block.dataset.mediaComment) block.dataset.mediaComment = c.id;
          c._where = "media";
        } else {
          block.classList.add("has-comment-changed");
          if (!block.dataset.changedComment) block.dataset.changedComment = c.id;
          c._where = "block";
        }
        placed.push(c);
      });
      renderLost();
      renderRail(placed);
      var hash = location.hash || "";
      if (!focusedHash && hash.indexOf("#comment-") === 0) {
        focusedHash = true;
        focusComment(decodeURIComponent(hash.slice("#comment-".length)));
      }
    }

    function renderLost() {
      if (!lostHost) return;
      lostHost.innerHTML = "";
      var lost = comments.filter(function (c) { return shown(c) && c._where === "lost"; });
      if (!lost.length) {
        lostHost.hidden = true;
        return;
      }
      lostHost.hidden = false;
      var title = document.createElement("p");
      title.className = "comment-changed";
      title.textContent = "These notes no longer match a passage.";
      lostHost.appendChild(title);
      lost.forEach(function (c) { lostHost.appendChild(buildCard(c, false)); });
    }

    function renderRail(placed) {
      if (!rail) return;
      rail.innerHTML = "";
      var resolvedCount = comments.filter(function (c) { return c.resolved; }).length;
      var openCount = comments.length - resolvedCount;
      if (!railMode() || (!placed.length && !resolvedCount)) {
        rail.hidden = true;
        return;
      }
      rail.hidden = false;
      var tools = document.createElement("div");
      tools.className = "comment-rail-tools";
      var label = document.createElement("span");
      label.className = "comment-rail-title";
      label.textContent = openCount ? "Comments · " + openCount + " open" : "Comments";
      tools.appendChild(label);
      if (resolvedCount) {
        var btn = document.createElement("button");
        btn.type = "button";
        btn.textContent = showResolved ? "Hide resolved" : "Show resolved (" + resolvedCount + ")";
        btn.addEventListener("click", toggleResolved);
        tools.appendChild(btn);
      }
      rail.appendChild(tools);
      if (!placed.length) return;
      var host = document.createElement("div");
      host.className = "comment-rail-cards";
      placed.forEach(function (c) { host.appendChild(buildCard(c, false)); });
      rail.appendChild(host);
      layoutCards(host);
    }

    function layoutCards(host) {
      host.style.height = article.offsetHeight + "px";
      var railTop = host.getBoundingClientRect().top;
      var cards = Array.prototype.filter.call(host.children, function (el) {
        return el.classList && el.classList.contains("comment-card");
      });
      cards.sort(function (a, b) {
        return anchorTop(a, railTop) - anchorTop(b, railTop);
      });
      var y = 0;
      cards.forEach(function (card) {
        var want = anchorTop(card, railTop);
        if (want < y) want = y;
        card.style.top = want + "px";
        y = want + card.offsetHeight + 12;
      });
      if (y > article.offsetHeight) host.style.height = y + "px";
    }

    function anchorTop(card, railTop) {
      var mark = article.querySelector('mark.gist-comment[data-comment="' + cssEscape(card.dataset.comment) + '"]');
      var block = card.dataset.block
        ? article.querySelector('[data-block="' + cssEscape(card.dataset.block) + '"]')
        : null;
      var el = mark || block;
      if (!el) return 0;
      return el.getBoundingClientRect().top - railTop;
    }

    function buildCard(c, inPopover) {
      var card = document.createElement("article");
      card.className = "comment-card" + (c.resolved ? " is-resolved" : "");
      if (!inPopover) card.id = "comment-" + c.id;
      card.dataset.comment = c.id;
      card.dataset.block = c.block || "";
      card.tabIndex = 0;
      var head = document.createElement("header");
      var anchor = document.createElement("span");
      var targetBlock = c.block
        ? article.querySelector('[data-block="' + cssEscape(c.block) + '"]')
        : null;
      anchor.textContent =
        c.anchor === "changed"
          ? "Passage edited"
          : c.anchor === "lost"
          ? "Lost"
          : c._where === "media"
          ? mediaKindLabel(targetBlock)
          : "On this passage";
      head.appendChild(anchor);
      var headActions = document.createElement("div");
      headActions.className = "comment-head-actions";
      if (!c.resolved) {
        headActions.appendChild(actionButton("Resolve", function () { setResolved(c, true); }));
      } else {
        headActions.appendChild(actionButton("Reopen", function () { setResolved(c, false); }));
      }
      var del = actionButton("Delete", function () {
        if (del.dataset.confirm !== "1") {
          del.dataset.confirm = "1";
          del.textContent = "Confirm";
          return;
        }
        removeComment(c);
      });
      del.classList.add("danger");
      headActions.appendChild(del);
      head.appendChild(headActions);
      card.appendChild(head);
      if (c.anchor === "changed") {
        var changed = document.createElement("p");
        changed.className = "comment-changed";
        changed.textContent = "The words in this passage changed.";
        card.appendChild(changed);
      }
      var quote = document.createElement("blockquote");
      quote.textContent = c.quote;
      card.appendChild(quote);
      (c.notes || []).forEach(function (note) {
        var row = document.createElement("div");
        row.className = "comment-note";
        var whoRow = document.createElement("div");
        whoRow.className = "who-row";
        var who = document.createElement("span");
        who.className = "who";
        who.textContent = note.by || "you";
        whoRow.appendChild(who);
        if (note.at) {
          var at = document.createElement("span");
          at.className = "at";
          var formatted = window.__gistLocalTime ? window.__gistLocalTime(note.at) : null;
          at.textContent = formatted ? formatted.replace(/^today /, "") : "";
          if (at.textContent) whoRow.appendChild(at);
        }
        var body = document.createElement("div");
        body.className = "note-body";
        body.textContent = note.body || "";
        row.appendChild(whoRow);
        row.appendChild(body);
        card.appendChild(row);
      });
      if (!c.resolved) {
        var replyOpen = !!drafts[c.id] || inPopover;
        var trigger = document.createElement("button");
        trigger.type = "button";
        trigger.className = "comment-reply-trigger";
        trigger.textContent = "Reply…";
        trigger.hidden = replyOpen;

        var replyWrap = document.createElement("div");
        replyWrap.hidden = !replyOpen;

        var box = document.createElement("textarea");
        box.setAttribute("aria-label", "Reply");
        box.placeholder = "Write a reply… (Enter to send)";
        if (drafts[c.id]) box.value = drafts[c.id];
        box.addEventListener("input", function () {
          if (box.value) drafts[c.id] = box.value;
          else delete drafts[c.id];
        });
        function closeReply() {
          if (inPopover) return;
          replyWrap.hidden = true;
          trigger.hidden = false;
          var host = rail && rail.querySelector(".comment-rail-cards");
          if (host && railMode()) layoutCards(host);
        }
        box.addEventListener("keydown", function (e) {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            sendReply(c, box.value, box);
          } else if (e.key === "Escape") {
            e.preventDefault();
            if (box.value) {
              e.stopPropagation();
              box.value = "";
              delete drafts[c.id];
              closeReply();
              card.focus();
              return;
            }
            closeReply();
            card.focus();
            if (!(popover && popover.contains(card))) e.stopPropagation();
          }
        });
        replyWrap.appendChild(box);
        var replyBtns = document.createElement("div");
        replyBtns.className = "comment-actions";
        var sendBtn = actionButton("Send", function () { sendReply(c, box.value, box); });
        sendBtn.classList.add("primary");
        replyBtns.appendChild(sendBtn);
        if (!inPopover) {
          replyBtns.appendChild(actionButton("Cancel", function () {
            box.value = "";
            delete drafts[c.id];
            closeReply();
          }));
        }
        replyWrap.appendChild(replyBtns);

        trigger.addEventListener("click", function () {
          trigger.hidden = true;
          replyWrap.hidden = false;
          var host = rail && rail.querySelector(".comment-rail-cards");
          if (host && railMode()) layoutCards(host);
          box.focus();
        });
        card.appendChild(trigger);
        card.appendChild(replyWrap);
      }
      card.addEventListener("mouseenter", function () { setActiveComment(c.id); });
      card.addEventListener("mouseleave", function () { setActiveComment(null); });
      card.addEventListener("focusin", function () { setActiveComment(c.id); });
      card.addEventListener("focusout", function (e) {
        if (!card.contains(e.relatedTarget)) setActiveComment(null);
      });
      card.addEventListener("keydown", function (e) {
        if (e.key === "Enter" && e.target === card) {
          var trig = card.querySelector(".comment-reply-trigger");
          if (trig && !trig.hidden) {
            e.preventDefault();
            trig.click();
            return;
          }
          var field = card.querySelector("textarea");
          if (field) {
            e.preventDefault();
            field.focus();
          }
        }
      });
      return card;
    }

    function actionButton(label, fn) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.textContent = label;
      btn.addEventListener("click", fn);
      return btn;
    }

    function focusComment(id) {
      var card = document.getElementById("comment-" + id);
      if (card && railMode()) {
        card.focus();
        return;
      }
      var mark = article.querySelector('mark.gist-comment[data-comment="' + cssEscape(id) + '"]');
      if (mark) openPopover(id, mark.getBoundingClientRect());
      else if (card) card.focus();
    }

    function openPopover(id, rect) {
      var c = comments.filter(function (item) { return item.id === id; })[0];
      if (!c) return;
      closePopover();
      popover = document.createElement("div");
      popover.className = "comment-popover";
      popoverId = id;
      popover.appendChild(buildCard(c, true));
      document.body.appendChild(popover);
      placeFloating(popover, rect);
      var field = popover.querySelector("textarea");
      if (field) field.focus();
      else popover.querySelector(".comment-card").focus();
    }

    function closePopover() {
      if (popover && popover.parentNode) popover.parentNode.removeChild(popover);
      popover = null;
      popoverId = null;
    }

    function placeFloating(el, rect) {
      var left = Math.max(8, Math.min(rect.left, window.innerWidth - 340));
      var top = rect.bottom + 8;
      if (top > window.innerHeight - 160) top = Math.max(8, rect.top - 160);
      el.style.left = left + "px";
      el.style.top = top + "px";
    }

    function readSelection() {
      var sel = window.getSelection();
      if (!sel || sel.isCollapsed || !sel.rangeCount) return null;
      var range = sel.getRangeAt(0);
      if (!article.contains(range.commonAncestorContainer)) return null;
      if (inside(range.startContainer, ".mermaid-wrap, .diagram-wrap, .comment-card, .comment-compose")) return null;
      var startBlock = blockOf(range.startContainer);
      var endBlock = blockOf(range.endContainer);
      if (!startBlock || startBlock !== endBlock) return null;
      var quote = sel.toString();
      if (!quote || !quote.trim() || quote.length > 400) return null;
      var around = contextAround(startBlock, range);
      return {
        quote: quote,
        prefix: around.prefix,
        suffix: around.suffix,
        block: startBlock.getAttribute("data-block"),
        range: range.cloneRange(),
        rect: range.getBoundingClientRect(),
      };
    }

    function openComposer(sel) {
      closePopover();
      hideHint();
      composer = ensureComposer();
      composer.dataset.quote = sel.quote;
      composer.dataset.prefix = sel.prefix;
      composer.dataset.suffix = sel.suffix;
      composer.dataset.block = sel.block || "";
      savedRange = sel.range;
      var q = composer.querySelector("blockquote");
      if (q) q.textContent = sel.quote.trim();
      composer.hidden = false;
      placeFloating(composer, sel.rect);
      var field = composer.querySelector("textarea");
      field.value = "";
      var err = composer.querySelector(".comment-changed");
      if (err) err.textContent = "";
      field.focus();
    }

    function ensureComposer() {
      if (composer) return composer;
      composer = document.createElement("form");
      composer.className = "comment-compose";
      composer.hidden = true;
      var quotePreview = document.createElement("blockquote");
      var field = document.createElement("textarea");
      field.setAttribute("aria-label", "Comment");
      field.placeholder = "Comment on this passage";
      field.addEventListener("keydown", function (e) {
        if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          composer.requestSubmit();
        } else if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          closeComposer(true);
        }
      });
      var err = document.createElement("p");
      err.className = "comment-changed";
      var actions = document.createElement("div");
      actions.className = "comment-actions";
      var post = document.createElement("button");
      post.type = "submit";
      post.className = "primary";
      post.textContent = "Comment";
      var cancel = document.createElement("button");
      cancel.type = "button";
      cancel.textContent = "Cancel";
      cancel.addEventListener("click", function () { closeComposer(true); });
      actions.appendChild(post);
      actions.appendChild(cancel);
      composer.appendChild(quotePreview);
      composer.appendChild(field);
      composer.appendChild(err);
      composer.appendChild(actions);
      composer.addEventListener("submit", function (e) {
        e.preventDefault();
        var text = field.value.trim();
        if (!text) return;
        post.disabled = true;
        send("POST", url, {
          quote: composer.dataset.quote,
          prefix: composer.dataset.prefix,
          suffix: composer.dataset.suffix,
          block: composer.dataset.block,
          body: text,
          by: "you",
        }).then(function (created) {
          comments.push(created);
          closeComposer(false);
          paint();
          focusComment(created.id);
        }).catch(function (error) {
          err.textContent = error.message || "Could not save the comment";
        }).then(function () { post.disabled = false; });
      });
      document.body.appendChild(composer);
      return composer;
    }

    function closeComposer(restore) {
      if (!composer) return;
      composer.hidden = true;
      if (restore && savedRange) {
        var sel = window.getSelection();
        if (sel) {
          sel.removeAllRanges();
          sel.addRange(savedRange);
        }
      }
    }

    function showHint() {
      var sel = readSelection();
      if (!sel || !commentsOn) {
        hideHint();
        return;
      }
      hintSel = sel;
      if (!hint) {
        hint = document.createElement("button");
        hint.type = "button";
        hint.className = "comment-hint";
        hint.textContent = "Comment";
        hint.addEventListener("mousedown", function (e) { e.preventDefault(); });
        hint.addEventListener("click", function () {
          var current = readSelection() || hintSel;
          if (current) openComposer(current);
        });
        document.body.appendChild(hint);
      }
      hint.hidden = false;
      placeFloating(hint, sel.rect);
    }

    function hideHint() {
      if (hint) hint.hidden = true;
      hintSel = null;
    }

    function sendReply(c, text, field) {
      text = (text || "").trim();
      if (!text) return;
      send("POST", url + "/" + encodeURIComponent(c.id), { body: text, by: "you" }).then(function (updated) {
        delete drafts[c.id];
        replaceComment(updated);
        paint();
        focusComment(updated.id);
      }).catch(function (error) {
        field.setCustomValidity(error.message || "Could not reply");
        field.reportValidity();
      });
    }

    function setResolved(c, resolved) {
      var wasInPopover = !!(popover && popoverId === c.id);
      var rect = popover ? popover.getBoundingClientRect() : null;
      var path = url + "/" + encodeURIComponent(c.id) + (resolved ? "/resolve" : "/reopen");
      send("POST", path, {}).then(function (updated) {
        replaceComment(updated);
        paint();
        if (wasInPopover) {
          if (shown(updated) && rect) openPopover(updated.id, rect);
          else closePopover();
        }
      }).catch(function () {});
    }

    function removeComment(c) {
      send("DELETE", url + "/" + encodeURIComponent(c.id)).then(function () {
        delete drafts[c.id];
        comments = comments.filter(function (item) { return item.id !== c.id; });
        closePopover();
        paint();
      }).catch(function () {});
    }

    function replaceComment(updated) {
      comments = comments.map(function (item) { return item.id === updated.id ? updated : item; });
    }

    function send(method, path, payload) {
      var opts = {
        method: method,
        credentials: "same-origin",
        headers: { Accept: "application/json", "X-Gist-Author": "you" },
      };
      if (payload) {
        opts.headers["Content-Type"] = "application/json";
        opts.body = JSON.stringify(payload);
      }
      return fetch(path, opts).then(function (res) {
        if (res.status === 204) return null;
        return res.text().then(function (text) {
          var json = null;
          try { json = text ? JSON.parse(text) : null; } catch (e) {}
          if (!res.ok) {
            var msg = (json && (json.error || json.message)) || text || ("Could not save (" + res.status + ")");
            throw new Error(msg.trim());
          }
          return json;
        });
      });
    }

    if (toggle) {
      toggle.addEventListener("click", function () { setComments(!commentsOn); });
    }
    article.addEventListener("mouseover", function (e) {
      var mark = e.target.closest && e.target.closest("mark.gist-comment");
      if (mark) {
        setActiveComment(mark.dataset.comment);
        return;
      }
      var media = e.target.closest && e.target.closest(".g-block.has-comment-media");
      if (media && media.dataset.mediaComment) setActiveComment(media.dataset.mediaComment);
    });
    article.addEventListener("mouseout", function (e) {
      var mark = e.target.closest && e.target.closest("mark.gist-comment");
      if (mark) {
        var next = e.relatedTarget && e.relatedTarget.closest && e.relatedTarget.closest("mark.gist-comment");
        if (!next || next.dataset.comment !== mark.dataset.comment) setActiveComment(null);
        return;
      }
      var media = e.target.closest && e.target.closest(".g-block.has-comment-media");
      if (media && (!e.relatedTarget || !media.contains(e.relatedTarget))) setActiveComment(null);
    });
    article.addEventListener("click", function (e) {
      var mark = e.target.closest && e.target.closest("mark.gist-comment");
      if (mark) {
        if (railMode()) focusComment(mark.dataset.comment);
        else openPopover(mark.dataset.comment, mark.getBoundingClientRect());
        return;
      }
      if (railMode()) return;
      var block = e.target.closest && e.target.closest(".g-block.has-comment-changed, .g-block.has-comment-media");
      if (!block || (e.target.closest && e.target.closest("a, button, img"))) return;
      var cid = block.dataset.changedComment || block.dataset.mediaComment;
      if (cid) openPopover(cid, block.getBoundingClientRect());
    });
    document.addEventListener("mousedown", function (e) {
      if (!popover) return;
      if (e.target.closest && e.target.closest(".comment-popover, mark.gist-comment, .g-block.has-comment-changed, .g-block.has-comment-media")) return;
      closePopover();
    });
    document.addEventListener("mouseup", function (e) {
      if (e.target.closest && e.target.closest(".comment-hint, .comment-compose, .comment-card")) return;
      setTimeout(showHint, 0);
    });
    document.addEventListener("keydown", function (e) {
      if ((e.metaKey || e.ctrlKey) && e.altKey && !e.shiftKey && e.code === "KeyM") {
        e.preventDefault();
        var sel = readSelection();
        if (sel) openComposer(sel);
        else openAtCaret();
        return;
      }
      if (e.altKey && e.shiftKey && !e.metaKey && !e.ctrlKey && e.code === "KeyC") {
        if (isField(e.target)) return;
        e.preventDefault();
        setComments(!commentsOn);
        return;
      }
      if (e.key === "Escape") {
        if (composer && !composer.hidden) {
          e.preventDefault();
          closeComposer(true);
        } else if (popover) {
          e.preventDefault();
          closePopover();
        }
      }
    });
    if (rail) {
      rail.addEventListener("keydown", function (e) {
        if (isField(e.target)) return;
        if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        var cards = Array.prototype.slice.call(rail.querySelectorAll(".comment-card"));
        if (!cards.length) return;
        var current = -1;
        cards.forEach(function (card, i) {
          if (card === document.activeElement || card.contains(document.activeElement)) current = i;
        });
        var next = e.key === "ArrowDown" ? current + 1 : current - 1;
        if (current < 0) next = 0;
        if (next < 0) next = 0;
        if (next >= cards.length) next = cards.length - 1;
        cards[next].focus();
        e.preventDefault();
      });
    }
    window.addEventListener("resize", function () {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(function () {
        if (railMode() !== lastRailMode) {
          paint();
          return;
        }
        var host = rail && rail.querySelector(".comment-rail-cards");
        if (host && railMode()) layoutCards(host);
      }, 150);
    });
    if (window.ResizeObserver) {
      new ResizeObserver(function () {
        var host = rail && rail.querySelector(".comment-rail-cards");
        if (host && railMode()) layoutCards(host);
      }).observe(article);
    }
    document.querySelectorAll('.width-pick input[name="page-width"]').forEach(function (radio) {
      radio.addEventListener("change", function () { setTimeout(paint, 0); });
    });
    paint();

    function openAtCaret() {
      var sel = window.getSelection();
      if (!sel || !sel.anchorNode) return;
      var el = sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement;
      var mark = el && el.closest && el.closest("mark.gist-comment");
      if (mark) focusComment(mark.dataset.comment);
    }
  }

  function isField(el) {
    if (!el || !el.tagName) return false;
    var tag = el.tagName;
    return tag === "TEXTAREA" || tag === "INPUT" || el.isContentEditable;
  }

  function blockOf(node) {
    var el = node && node.nodeType === 1 ? node : node && node.parentElement;
    return el && el.closest ? el.closest("[data-block]") : null;
  }

  function inside(node, selector) {
    var el = node && node.nodeType === 1 ? node : node && node.parentElement;
    return !!(el && el.closest && el.closest(selector));
  }

  function contextAround(block, range) {
    try {
      var before = document.createRange();
      before.selectNodeContents(block);
      before.setEnd(range.startContainer, range.startOffset);
      var pre = before.toString();

      var after = document.createRange();
      after.selectNodeContents(block);
      after.setStart(range.endContainer, range.endOffset);
      var suf = after.toString();

      return {
        prefix: pre.slice(Math.max(0, pre.length - 48)),
        suffix: suf.slice(0, 48),
      };
    } catch (e) {
      return { prefix: "", suffix: "" };
    }
  }

  // Wrap only text-node slices inside `range` so inline/table/list structure
  // is never torn apart by extractContents() and clearMarks() cleanly restores it.
  function wrapRange(range, id) {
    var root = range.commonAncestorContainer;
    if (root.nodeType === 3) {
      var mark = document.createElement("mark");
      mark.className = "gist-comment";
      mark.dataset.comment = id;
      try {
        range.surroundContents(mark);
        return mark;
      } catch (e) {
        return null;
      }
    }
    var segments = [];
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: function (node) {
        var parent = node.parentElement;
        if (parent && parent.closest && parent.closest(".mermaid-toolbar, .copy-btn")) {
          return NodeFilter.FILTER_REJECT;
        }
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    while (walker.nextNode()) {
      var node = walker.currentNode;
      if (!node.nodeValue) continue;
      if (range.intersectsNode && !range.intersectsNode(node)) continue;
      var s = node === range.startContainer ? range.startOffset : 0;
      var e = node === range.endContainer ? range.endOffset : node.nodeValue.length;
      if (e > s) segments.push({ node: node, start: s, end: e });
    }
    var first = null;
    for (var i = segments.length - 1; i >= 0; i--) {
      var seg = segments[i];
      var sub = document.createRange();
      sub.setStart(seg.node, seg.start);
      sub.setEnd(seg.node, seg.end);
      var el = document.createElement("mark");
      el.className = "gist-comment";
      el.dataset.comment = id;
      try {
        sub.surroundContents(el);
        first = el;
      } catch (err) {}
    }
    return first;
  }

  function findQuote(root, quote, prefix, suffix) {
    if (!quote) return null;
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: function (node) {
        var parent = node.parentElement;
        if (parent && parent.closest && parent.closest(".mermaid-toolbar, .copy-btn")) {
          return NodeFilter.FILTER_REJECT;
        }
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    var nodes = [];
    var raw = "";
    while (walker.nextNode()) {
      nodes.push({ node: walker.currentNode, start: raw.length });
      raw += walker.currentNode.nodeValue;
    }
    var norm = normalizeWithMap(raw);
    var qn = quote.replace(/\s+/g, " ").trim();
    if (!qn || !norm.map.length) return null;
    var pn = (prefix || "").replace(/\s+/g, " ").trim();
    var sn = (suffix || "").replace(/\s+/g, " ").trim();

    var bestAt = -1;
    var bestScore = -1;
    var from = 0;
    while (from <= norm.text.length - qn.length) {
      var at = norm.text.indexOf(qn, from);
      if (at < 0) break;
      var score = 0;
      if (pn && norm.text.slice(0, at).trimEnd().endsWith(pn)) score += 2;
      if (sn && norm.text.slice(at + qn.length).trimStart().startsWith(sn)) score += 2;
      if (score > bestScore) {
        bestScore = score;
        bestAt = at;
      }
      from = at + 1;
    }
    if (bestAt < 0) return null;
    var start = norm.map[bestAt];
    var endAt = Math.min(norm.map.length - 1, bestAt + qn.length - 1);
    return rangeFrom(nodes, start, norm.map[endAt] + 1);
  }

  function normalizeWithMap(s) {
    var text = "";
    var map = [];
    var pending = false;
    for (var i = 0; i < s.length; i++) {
      if (/\s/.test(s.charAt(i))) {
        if (!pending && text.length) {
          map.push(i);
          text += " ";
          pending = true;
        }
        continue;
      }
      pending = false;
      map.push(i);
      text += s.charAt(i);
    }
    return { text: text, map: map };
  }

  function rangeFrom(nodes, start, end) {
    var a = pointAt(nodes, start);
    var b = pointAt(nodes, end);
    if (!a || !b) return null;
    var range = document.createRange();
    range.setStart(a.node, a.offset);
    range.setEnd(b.node, b.offset);
    return range;
  }

  function pointAt(nodes, index) {
    for (var i = 0; i < nodes.length; i++) {
      var len = nodes[i].node.nodeValue.length;
      if (index <= nodes[i].start + len) {
        return { node: nodes[i].node, offset: Math.max(0, index - nodes[i].start) };
      }
    }
    if (!nodes.length) return null;
    var last = nodes[nodes.length - 1];
    return { node: last.node, offset: last.node.nodeValue.length };
  }

  function cssEscape(value) {
    if (window.CSS && CSS.escape) return CSS.escape(value);
    return String(value).replace(/[^a-zA-Z0-9_-]/g, "\\$&");
  }
})();
