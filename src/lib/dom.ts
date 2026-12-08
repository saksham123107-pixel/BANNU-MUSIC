/** Tiny DOM helpers. No framework: the UI is small enough that templates plus
 * targeted updates are faster to ship and cheaper at runtime than a vdom. */

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number | boolean | undefined | null> = {},
  ...children: Array<Node | string | null | undefined>
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") el.className = String(v);
    else if (k === "html") el.innerHTML = String(v);
    else if (k === "text") el.textContent = String(v);
    else if (k.startsWith("on") && typeof v === "string") el.setAttribute(k, v);
    else if (v === true) el.setAttribute(k, "");
    else el.setAttribute(k, String(v));
  }
  for (const child of children) {
    if (child === null || child === undefined) continue;
    el.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return el;
}

/** Use innerHTML for static markup; callers pass already-escaped content or
 * trusted markup built by our own helpers. */
export function frag(html: string): DocumentFragment {
  const t = document.createElement("template");
  t.innerHTML = html.trim();
  return t.content;
}

export function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function qs<T extends Element = HTMLElement>(sel: string, root: ParentNode = document): T | null {
  return root.querySelector<T>(sel);
}

export function on<K extends keyof HTMLElementEventMap>(
  target: EventTarget | null,
  type: K,
  handler: (ev: HTMLElementEventMap[K]) => void,
  opts?: AddEventListenerOptions,
): void {
  target?.addEventListener(type, handler as EventListener, opts);
}

/** Build an `<img>` that fades in and falls back to a gradient with initials. */
export function artworkEl(
  src: string | null | undefined,
  alt: string,
  gradient: string,
  initialsText: string,
): HTMLElement {
  const wrap = document.createElement("div");
  wrap.style.cssText = "width:100%;height:100%;";
  if (src) {
    const img = document.createElement("img");
    img.alt = alt;
    img.loading = "lazy";
    img.decoding = "async";
    img.src = src;
    img.style.opacity = "0";
    img.style.transition = "opacity .35s ease";
    img.addEventListener("load", () => {
      img.style.opacity = "1";
    });
    img.addEventListener("error", () => {
      img.remove();
      wrap.append(fallbackEl(gradient, initialsText, alt));
    });
    wrap.append(img);
  } else {
    wrap.append(fallbackEl(gradient, initialsText, alt));
  }
  return wrap;
}

function fallbackEl(gradient: string, text: string, alt: string): HTMLElement {
  const div = document.createElement("div");
  div.className = "art-fallback";
  div.style.background = gradient;
  div.textContent = text;
  div.setAttribute("role", "img");
  div.setAttribute("aria-label", alt);
  return div;
}

export function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}
