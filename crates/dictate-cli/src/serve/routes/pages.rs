// SPDX-License-Identifier: AGPL-3.0-only
use super::super::http::{respond, Stream};
use super::super::{Flow, VERSION};

const INDEX: &str = include_str!("../../../web/dist/index.html");
const WINDOW_INDEX: &str = include_str!("../../../web/dist/window.html");
const STYLESHEET: &str = include_str!("../../../web/dist/app.css");
const SCRIPT: &str = include_str!("../../../web/dist/app.js");
const BOOT_SCRIPT: &str = include_str!("../../../web/dist/boot.js");
const WINDOW_SCRIPT: &str = include_str!("../../../web/dist/window.js");
const BRAND_WORDMARK: &[u8] = include_bytes!("../../../../../assets/dictate-wordmark.png");
const LOGO: &[u8] = include_bytes!("../../../../../assets/icons/dictate-256.png");
const HERO_IMAGE: &[u8] = include_bytes!("../../../../../assets/murmur-hero.jpg");
pub(crate) const DOT_IMAGES: [(&str, &[u8]); 11] = [
    (
        "/assets/dots/blue.png",
        include_bytes!("../../../../../assets/dots/blue.png"),
    ),
    (
        "/assets/dots/lime.png",
        include_bytes!("../../../../../assets/dots/lime.png"),
    ),
    (
        "/assets/dots/coral.png",
        include_bytes!("../../../../../assets/dots/coral.png"),
    ),
    (
        "/assets/dots/lilac.png",
        include_bytes!("../../../../../assets/dots/lilac.png"),
    ),
    (
        "/assets/dots/mint.png",
        include_bytes!("../../../../../assets/dots/mint.png"),
    ),
    (
        "/assets/dots/yellow.png",
        include_bytes!("../../../../../assets/dots/yellow.png"),
    ),
    (
        "/assets/dots/pink.png",
        include_bytes!("../../../../../assets/dots/pink.png"),
    ),
    (
        "/assets/dots/rose.png",
        include_bytes!("../../../../../assets/dots/rose.png"),
    ),
    (
        "/assets/dots/snow.png",
        include_bytes!("../../../../../assets/dots/snow.png"),
    ),
    (
        "/assets/dots/jade.png",
        include_bytes!("../../../../../assets/dots/jade.png"),
    ),
    (
        "/assets/dots/peach.png",
        include_bytes!("../../../../../assets/dots/peach.png"),
    ),
];
const SURFACE_PATHS: [&str; 2] = ["/island", "/companion"];

const OVERLAY: &str = r##"<!doctype html><html lang="en"><head><meta charset="utf-8" /><title>Murmur Overlay</title><link rel="icon" href="data:," /><style>html,body{margin:0;width:100%;height:100%;overflow:hidden;background:transparent}#ov{position:fixed;inset:0;width:100%;height:100%;overflow:visible;pointer-events:none}.ov-note-text{paint-order:stroke fill;stroke:rgba(4,6,12,.55);stroke-width:4px;stroke-linejoin:round;filter:drop-shadow(0 3px 8px rgba(0,0,0,.55))}@keyframes ovWrite{from{clip-path:inset(-20% 100% -20% -4%)}to{clip-path:inset(-20% -4% -20% -4%)}}.ov-circle{stroke-dasharray:1;stroke-dashoffset:1;animation:ovDraw 520ms cubic-bezier(.2,.7,.2,1) forwards}@keyframes ovDraw{to{stroke-dashoffset:0}}.ov-halo{animation:ovFade 380ms ease both}@keyframes ovFade{from{opacity:0}to{opacity:1}}#mc{position:fixed;left:0;top:0;width:0;height:0;z-index:5;opacity:0;pointer-events:none;transition:opacity 150ms ease;will-change:transform;font-family:"Segoe UI",Arial,sans-serif}#mc.on{opacity:1}#mc .ring{position:absolute;left:-24px;top:-24px;width:48px;height:48px;border-radius:50%;border:2px solid rgba(59,130,246,.78);background:radial-gradient(circle,rgba(96,165,250,.24) 0%,rgba(96,165,250,0) 68%);opacity:0;transform:scale(.4)}#mc.tap .ring{animation:mcTap 460ms cubic-bezier(.2,.7,.2,1) forwards}#mc .arrow{position:absolute;left:-5px;top:-4px;width:31px;height:34px;filter:drop-shadow(0 3px 5px rgba(0,0,0,.5));transform-origin:5px 4px;transition:transform 90ms ease}#mc.down .arrow{transform:scale(.84)}#mc .tag{position:absolute;left:22px;top:25px;padding:3px 9px;border-radius:9px;background:rgba(18,16,22,.9);border:1px solid rgba(96,165,250,.65);box-shadow:0 4px 14px rgba(0,0,0,.4);color:#fff8ef;font-size:11px;font-weight:700;letter-spacing:.03em;white-space:nowrap}@keyframes mcTap{0%{opacity:.95;transform:scale(.35)}100%{opacity:0;transform:scale(1.35)}}@media (prefers-reduced-motion: reduce){.ov-note-text,.ov-circle,.ov-halo{animation:none !important;stroke-dashoffset:0 !important;clip-path:none !important}}@media (prefers-color-scheme: light){#mc .arrow path{stroke:#0f172a}#mc .tag{background:rgba(248,250,252,.94);border-color:rgba(37,99,235,.55);color:#0f172a}}</style></head><body><svg id="ov" xmlns="http://www.w3.org/2000/svg" aria-hidden="true"></svg><div id="mc" aria-hidden="true"><span class="ring"></span><svg class="arrow" viewBox="0 0 30 34" xmlns="http://www.w3.org/2000/svg"><defs><linearGradient id="mg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#60a5fa"/><stop offset="1" stop-color="#2563eb"/></linearGradient></defs><path d="M5 3 L5 25 L11.2 19.4 L15.4 28.6 L19.2 26.8 L15 17.8 L23.2 17.4 Z" fill="url(#mg)" stroke="#fff8ef" stroke-width="1.8" stroke-linejoin="round"/></svg><span class="tag" id="mc-tag">Murmur</span></div><script src="/overlay.js"></script></body></html>"##;

const OVERLAY_SCRIPT: &str = r##"(function () {
  var svg = document.getElementById("ov"), NS = "http://www.w3.org/2000/svg";
  function make(name, attrs) { var node = document.createElementNS(NS, name); Object.keys(attrs || {}).forEach(function (key) { node.setAttribute(key, String(attrs[key])); }); return node; }
  function clear() { if (!svg) return; svg.innerHTML = ""; svg.style.transition = "none"; svg.style.opacity = "1"; }
  function fade() { if (!svg) return; svg.style.transition = "opacity 340ms ease"; svg.style.opacity = "0"; }
  function show(payload) {
    clear(); if (!svg || !payload || !payload.view || !payload.shapes) return;
    svg.setAttribute("viewBox", "0 0 " + payload.view.width + " " + payload.view.height);
    svg.setAttribute("preserveAspectRatio", "none");
    var defs = make("defs"), marker = make("marker", { id: "ah", viewBox: "0 0 10 10", refX: "9", refY: "5", markerWidth: "7", markerHeight: "7", orient: "auto-start-reverse" });
    marker.appendChild(make("path", { d: "M0 0 L10 5 L0 10 z", fill: "#ff5a52" })); defs.appendChild(marker);
    svg.appendChild(defs);
    var typeAt = 0;
    payload.shapes.forEach(function (shape) {
      if (shape.kind === "ink") {
        svg.appendChild(make("path", { d: shape.d, fill: "none", stroke: "#ff5a52", "stroke-width": 3, "stroke-linecap": "round", "stroke-linejoin": "round", "vector-effect": "non-scaling-stroke", pathLength: 1, class: "ov-circle" }));
      } else if (shape.kind === "box") {
        svg.appendChild(make("rect", { x: shape.x, y: shape.y, width: shape.w, height: shape.h, rx: 6, fill: "rgba(255,90,82,0.10)", stroke: "#ff5a52", "stroke-width": 2, "vector-effect": "non-scaling-stroke" }));
      } else if (shape.kind === "circle") {
        var cx = shape.x + shape.w / 2, cy = shape.y + shape.h / 2;
        svg.appendChild(make("ellipse", { cx: cx, cy: cy, rx: shape.w / 2, ry: shape.h / 2, fill: "none", stroke: "rgba(255,90,82,0.28)", "stroke-width": 9, "vector-effect": "non-scaling-stroke", class: "ov-halo" }));
        svg.appendChild(make("ellipse", { cx: cx, cy: cy, rx: shape.w / 2, ry: shape.h / 2, fill: "none", stroke: "#ff5a52", "stroke-width": 3, "vector-effect": "non-scaling-stroke", pathLength: 1, class: "ov-circle" }));
      } else if (shape.kind === "arrow") {
        svg.appendChild(make("line", { x1: shape.x1, y1: shape.y1, x2: shape.x2, y2: shape.y2, stroke: "#ff5a52", "stroke-width": 2, "stroke-linecap": "round", "marker-end": "url(#ah)", "vector-effect": "non-scaling-stroke" }));
      } else if (shape.kind === "label") {
        var text = make("text", { x: shape.x + shape.w / 2, y: shape.y + shape.h / 2, fill: "#ffffff", "font-family": "Segoe UI, Arial, sans-serif", "font-size": shape.font, "font-weight": "600", "text-anchor": "middle", "dominant-baseline": "central", class: "ov-note-text" });
        text.textContent = shape.text; svg.appendChild(text);
      } else if (shape.kind === "text") {
        var line = make("text", { x: shape.x, y: shape.y, fill: shape.bold ? "#ffffff" : "#f7f5f0", "font-family": "Segoe UI, Arial, sans-serif", "font-size": shape.font, "font-weight": shape.bold ? "700" : "500", "dominant-baseline": "central", class: "ov-note-text" });
        line.textContent = shape.text;
        var chars = Math.max(1, line.textContent.length);
        var ms = Math.min(900, Math.max(180, chars * 22));
        line.style.animation = "ovWrite " + ms + "ms steps(" + chars + ", end) " + typeAt + "ms both";
        typeAt += ms + 40;
        svg.appendChild(line);
      }
    });
    svg.style.transition = "none"; svg.style.opacity = "0";
    requestAnimationFrame(function () { svg.style.transition = "opacity 180ms ease"; svg.style.opacity = "1"; });
  }
  var mc = document.getElementById("mc"), mcTag = document.getElementById("mc-tag"), mcPulse = -1;
  function cursor(state) {
    if (!mc) return;
    if (!state || !state.visible) { mc.classList.remove("on", "down", "tap"); return; }
    mc.style.transform = "translate3d(" + (Number(state.x || 0)) + "px," + (Number(state.y || 0)) + "px,0)";
    mc.classList.add("on");
    mc.classList.toggle("down", Boolean(state.down));
    if (mcTag && state.label) mcTag.textContent = String(state.label);
    if (typeof state.pulse === "number" && state.pulse !== mcPulse) {
      if (mcPulse >= 0) { mc.classList.remove("tap"); void mc.offsetWidth; mc.classList.add("tap"); }
      mcPulse = state.pulse;
    }
  }
  window.murmurOverlay = { show: show, clear: clear, fade: fade, cursor: cursor };
  try { var tauri = window.__TAURI__ && window.__TAURI__.core; if (tauri && tauri.invoke) tauri.invoke("overlay_ready").catch(function () {}); } catch (error) { void error; }
})();
"##;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
) -> Option<Result<Flow, String>> {
    let served = matches!(
        path,
        "/" | "/index.html"
            | "/app.css"
            | "/app.js"
            | "/boot.js"
            | "/window.js"
            | "/assets/dictate-wordmark.png"
            | "/assets/logo.png"
            | "/assets/murmur-hero.jpg"
            | "/overlay"
            | "/overlay.js"
    ) || SURFACE_PATHS.contains(&path)
        || DOT_IMAGES.iter().any(|(route, _)| *route == path);
    if method != "GET" || !served {
        return None;
    }
    Some(serve(path, stream))
}

fn page(source: &str) -> String {
    source.replace("__DICTATE_VERSION__", VERSION)
}

fn serve(path: &str, stream: &mut dyn Stream) -> Result<Flow, String> {
    if let Some((_, image)) = DOT_IMAGES.iter().find(|(route, _)| *route == path) {
        return respond(stream, "200 OK", "image/png", image).map(|()| Flow::Serve);
    }
    let answer = match path {
        "/app.css" => respond(
            stream,
            "200 OK",
            "text/css; charset=utf-8",
            STYLESHEET.as_bytes(),
        ),
        "/app.js" => respond(
            stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            SCRIPT.as_bytes(),
        ),
        "/boot.js" => respond(
            stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            BOOT_SCRIPT.as_bytes(),
        ),
        "/window.js" => respond(
            stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            WINDOW_SCRIPT.as_bytes(),
        ),
        "/assets/dictate-wordmark.png" => respond(stream, "200 OK", "image/png", BRAND_WORDMARK),
        "/assets/logo.png" => respond(stream, "200 OK", "image/png", LOGO),
        "/assets/murmur-hero.jpg" => respond(stream, "200 OK", "image/jpeg", HERO_IMAGE),
        "/overlay" => respond(
            stream,
            "200 OK",
            "text/html; charset=utf-8",
            OVERLAY.as_bytes(),
        ),
        "/overlay.js" => respond(
            stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            OVERLAY_SCRIPT.as_bytes(),
        ),
        _ if SURFACE_PATHS.contains(&path) => {
            let window = page(WINDOW_INDEX);
            respond(
                stream,
                "200 OK",
                "text/html; charset=utf-8",
                window.as_bytes(),
            )
        }
        _ => {
            let index = page(INDEX);
            respond(
                stream,
                "200 OK",
                "text/html; charset=utf-8",
                index.as_bytes(),
            )
        }
    };
    answer.map(|()| Flow::Serve)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_carry_the_scripts_and_the_mark() {
        assert!(INDEX.contains("boot.js"));
        assert!(WINDOW_INDEX.contains("window.js"));
        assert!(WINDOW_SCRIPT.contains("dictateBegin"));
        assert!(SCRIPT.contains("show_island"));
        assert!(OVERLAY.contains("overlay.js"));
        assert!(OVERLAY.contains("ov-note-text"));
        assert!(OVERLAY_SCRIPT.contains("ov-note-text"));
        assert!(!OVERLAY_SCRIPT.contains("panel"));
        assert!(OVERLAY.contains("ovWrite"));
        assert!(OVERLAY_SCRIPT.contains("ovWrite"));
        assert!(OVERLAY_SCRIPT.contains("circle"));
        assert!(OVERLAY.contains("ov-circle"));
        assert!(OVERLAY_SCRIPT.contains("ov-circle"));
        assert!(OVERLAY.contains("id=\"mc\""));
        assert!(OVERLAY_SCRIPT.contains("function cursor"));
        assert!(
            OVERLAY_SCRIPT.contains("murmurOverlay.cursor")
                || OVERLAY_SCRIPT.contains("cursor: cursor")
        );
        assert!(OVERLAY_SCRIPT.contains("murmurOverlay"));
        assert!(OVERLAY_SCRIPT.contains("overlay_ready"));
        assert!(!BRAND_WORDMARK.is_empty());
        assert!(!LOGO.is_empty());
        assert!(DOT_IMAGES.iter().all(|(_, bytes)| !bytes.is_empty()));
    }
}
