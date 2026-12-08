/**
 * Hash router. Deliberately tiny: 19 screens, one scroll container, one
 * back-stack (the browser's own history, so hardware Back on Android works).
 */
import type { Shell } from "./components/shell";
import { loadingState, errorState } from "./components/ui";
import { h } from "./lib/dom";

export type Navigate = (route: string, param?: string) => void;

export interface RouteContext {
  shell: Shell;
  navigate: Navigate;
  param?: string;
}

type ViewFactory = (ctx: RouteContext) => Promise<HTMLElement> | HTMLElement;

const routes = new Map<string, { factory: () => Promise<ViewFactory>; label: string }>();

/** Register a route lazily so startup only loads the first screen. */
export function route(
  id: string,
  label: string,
  loader: () => Promise<ViewFactory>,
): void {
  routes.set(id, { factory: loader, label });
}

let shellRef: Shell | null = null;
let currentCleanup: (() => void) | null = null;

export function setShell(shell: Shell): void {
  shellRef = shell;
}

export function navigate(routeId: string, param?: string): void {
  const hash = param !== undefined ? `#/${routeId}/${encodeURIComponent(param)}` : `#/${routeId}`;
  if (location.hash === hash) {
    void render();
    return;
  }
  location.hash = hash;
}

export async function render(): Promise<void> {
  if (!shellRef) return;
  const shell = shellRef;
  const raw = location.hash.replace(/^#\/?/, "");
  const [routeIdRaw, ...rest] = raw.split("/");
  const routeId = routes.has(routeIdRaw) ? routeIdRaw : "home";
  const param = rest.length ? decodeURIComponent(rest.join("/")) : undefined;

  currentCleanup?.();
  currentCleanup = null;

  shell.setRoute(routeId);
  const area = shell.scrollArea;
  area.replaceChildren(loadingState("Loading"));
  area.scrollTop = 0;

  const entry = routes.get(routeId)!;
  try {
    const factory = await entry.factory();
    const ctx: RouteContext = { shell, navigate, param };
    const view = await factory(ctx);
    area.replaceChildren(view);
    if (typeof (view as unknown as { __cleanup?: () => void }).__cleanup === "function") {
      currentCleanup = (view as unknown as { __cleanup: () => void }).__cleanup;
    }
  } catch (err) {
    area.replaceChildren(
      errorState(
        "This screen failed to load",
        (err as Error).message ?? String(err),
        () => void render(),
      ),
    );
  }
}

export function startRouter(): void {
  window.addEventListener("hashchange", () => void render());
  if (!location.hash) {
    location.hash = "#/home";
  }
  void render();
}

/** Wrap a view so its listeners can be released on navigation. */
export function withCleanup(view: HTMLElement, cleanup: () => void): HTMLElement {
  (view as unknown as { __cleanup: () => void }).__cleanup = cleanup;
  return view;
}

export { h };
