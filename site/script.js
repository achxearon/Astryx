(function () {
  var reduceMotion = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* ---------- Mobile menu ---------- */
  var toggle = document.getElementById("navToggle");
  var links = document.getElementById("navLinks");

  if (toggle && links) {
    toggle.addEventListener("click", function () {
      var open = links.classList.toggle("open");
      toggle.setAttribute("aria-expanded", String(open));
    });
    links.querySelectorAll("a").forEach(function (a) {
      a.addEventListener("click", function () {
        links.classList.remove("open");
        toggle.setAttribute("aria-expanded", "false");
      });
    });
  }

  /* ---------- Active nav link ---------- */
  var sections = ["why", "screenshots", "features", "download"].map(function (id) {
    return document.getElementById(id);
  }).filter(Boolean);
  var navAnchors = links ? Array.prototype.slice.call(links.querySelectorAll('a[href^="#"]')) : [];

  function onScroll() {
    var current = "";
    sections.forEach(function (s) {
      if (s.getBoundingClientRect().top <= 140) current = s.id;
    });
    navAnchors.forEach(function (a) {
      a.classList.toggle("active", a.getAttribute("href") === "#" + current);
    });
  }
  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("resize", onScroll);
  onScroll();

  /* ---------- Reveal on scroll ---------- */
  var revealEls = document.querySelectorAll(".reveal");
  if ("IntersectionObserver" in window && !reduceMotion) {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add("in");
          io.unobserve(entry.target);
        }
      });
    }, { threshold: 0.1, rootMargin: "0px 0px -30px 0px" });
    revealEls.forEach(function (el) { io.observe(el); });
  } else {
    revealEls.forEach(function (el) { el.classList.add("in"); });
  }

  /* ---------- Lightbox ---------- */
  var lightbox = document.getElementById("lightbox");
  var lightboxImg = document.getElementById("lightboxImg");
  var closeBtn = document.getElementById("lightboxClose");

  function openLightbox(src, alt) {
    lightboxImg.src = src;
    lightboxImg.alt = alt || "Screenshot preview";
    lightbox.hidden = false;
    document.body.style.overflow = "hidden";
  }
  function closeLightbox() {
    lightbox.hidden = true;
    lightboxImg.src = "";
    document.body.style.overflow = "";
  }

  document.querySelectorAll("[data-lightbox]").forEach(function (el) {
    el.addEventListener("click", function () {
      var img = el.querySelector("img");
      openLightbox(el.getAttribute("data-lightbox"), img ? img.alt : "");
    });
  });
  if (closeBtn) closeBtn.addEventListener("click", closeLightbox);
  if (lightbox) {
    lightbox.addEventListener("click", function (e) {
      if (e.target === lightbox) closeLightbox();
    });
  }
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && lightbox && !lightbox.hidden) closeLightbox();
  });

  /* ---------- Copy button ---------- */
  document.querySelectorAll(".copy").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var text = btn.getAttribute("data-copy") || "";
      function done() {
        btn.textContent = "Copied";
        btn.classList.add("done");
        setTimeout(function () {
          btn.textContent = "Copy";
          btn.classList.remove("done");
        }, 1600);
      }
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(done, function () {});
      }
    });
  });

  /* ---------- Release version ---------- */
  var versionEls = document.querySelectorAll("[data-release-version]");
  if (versionEls.length && window.fetch) {
    fetch("https://api.github.com/repos/achxearon/Astryx/releases/latest")
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (!data || !data.tag_name) return;
        versionEls.forEach(function (el) { el.textContent = data.tag_name; });
      })
      .catch(function () {});
  }

  /* ---------- Pixel icons ---------- */
  var ICONS = {
    account: [
      "..####..",
      "..####..",
      "..####..",
      "........",
      ".######.",
      "########",
      "########",
      "########"
    ],
    chat: [
      ".######.",
      "#......#",
      "#.#..#.#",
      "#......#",
      "#.####.#",
      ".######.",
      "...#....",
      "....#..."
    ],
    bolt: [
      "....###.",
      "...###..",
      "..###...",
      ".######.",
      "...###..",
      "..###...",
      ".###....",
      "........"
    ],
    mods: [
      "###..###",
      "###..###",
      "###..###",
      "........",
      "........",
      "###..###",
      "###..###",
      "###..###"
    ],
    loader: [
      "..####..",
      ".#....#.",
      ".#..##..",
      ".#..##..",
      ".#......",
      ".#....#.",
      "..####..",
      "........"
    ],
    folder: [
      "........",
      "########",
      "#......#",
      "#......#",
      "#......#",
      "#......#",
      "########",
      "........"
    ],
    java: [
      ".######.",
      ".#....#.",
      ".######.",
      "..#..#..",
      "..####..",
      "...##...",
      "..####..",
      "........"
    ],
    skin: [
      "#......#",
      "###..###",
      "########",
      "..####..",
      "..####..",
      "..####..",
      "..####..",
      "........"
    ],
    pack: [
      ".######.",
      "##....##",
      "#.#..#.#",
      "#..##..#",
      "#......#",
      "#......#",
      ".######.",
      "........"
    ],
    world: [
      "..####..",
      ".#.##.#.",
      "#.#..#.#",
      "#.####.#",
      "#......#",
      ".#....#.",
      "..####..",
      "........"
    ],
    update: [
      "...##...",
      "..####..",
      ".######.",
      "...##...",
      "...##...",
      "...##...",
      "...##...",
      "........"
    ]
  };

  document.querySelectorAll(".ico[data-icon]").forEach(function (el) {
    var grid = ICONS[el.getAttribute("data-icon")];
    if (!grid) return;
    var rects = "";
    grid.forEach(function (row, y) {
      row.split("").forEach(function (ch, x) {
        if (ch === "#") rects += '<rect x="' + x + '" y="' + y + '" width="1" height="1"/>';
      });
    });
    el.innerHTML = '<svg viewBox="0 0 8 8" fill="currentColor" aria-hidden="true">' + rects + "</svg>";
  });
})();
