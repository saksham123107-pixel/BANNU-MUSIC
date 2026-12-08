/** A positioning-aware context menu used by track rows and cards. */
import { clamp, h } from "../lib/dom";
import { escapeHtml } from "../lib/dom";
import { icon } from "../lib/icons";

export interface MenuItem {
  label: string;
  icon: string;
  run: () => void;
  disabled?: boolean;
  hint?: string;
}

let current: HTMLElement | null = null;

export function closeMenu(): void {
  current?.remove();
  current = null;
}

export function openMenu(anchor: HTMLElement, items: MenuItem[]): void {
  closeMenu();
  const menu = h("div", { class: "menu", role: "menu" });
  for (const item of items) {
    const btn = h("button", { role: "menuitem" });
    btn.innerHTML = `${icon(item.icon, 16)}<span>${escapeHtml(item.label)}</span>${
      item.hint ? `<span class="spacer"></span><span class="muted small">${escapeHtml(item.hint)}</span>` : ""
    }`;
    if (item.disabled) {
      btn.disabled = true;
      btn.style.opacity = "0.4";
      btn.style.cursor = "not-allowed";
    } else {
      btn.addEventListener("click", () => {
        item.run();
        closeMenu();
      });
    }
    menu.append(btn);
  }
  document.body.append(menu);

  const rect = anchor.getBoundingClientRect();
  const mw = menu.offsetWidth;
  const mh = menu.offsetHeight;
  menu.style.left = `${clamp(rect.right - mw, 8, window.innerWidth - mw - 8)}px`;
  menu.style.top = `${clamp(rect.bottom + 6, 8, window.innerHeight - mh - 8)}px`;
  current = menu;

  setTimeout(() => {
    const off = (ev: MouseEvent) => {
      if (!menu.contains(ev.target as Node)) {
        closeMenu();
        document.removeEventListener("click", off, true);
      }
    };
    document.addEventListener("click", off, true);
  }, 0);
}
