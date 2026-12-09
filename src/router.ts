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
  /** Incremented on every navigation; capture it to detect being superseded. */
  token: number;
  /** False once the user has navigated away from this screen. */
  isCurrent: () => boolean;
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
/** Monotonic guard so a slow screen cannot overwrite a newer one. */
let renderToken = 0;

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
  const token = ++renderToken;
  try {
    // Only the *chunk* is awaited. Loading a view module is a local disk read
    // that resolves immediately; it must never be confused with the network
    // calls the view itself makes.
    const factory = await entry.factory();
    if (token !== renderToken) return; // a newer navigation already happened
    const ctx: RouteContext = { shell, navigate, param, token, isCurrent: () => token === renderToken };

    // Views are allowed to paint a complete screen (header, chips, skeletons)
    // and fill their content in afterwards. Awaiting the view used to mean the
    // whole app sat on "Loading…" until every provider answered — with six
    // sequential provider fan-outs behind a rate limiter that could be minutes.
    const maybePromise = factory(ctx) as Promise<HTMLElement> | HTMLElement;
    if (maybePromise instanceof Promise) {
      // Slow-to-construct views still show something instantly.
      const view = await maybePromise;
      if (token !== renderToken) return;
      area.replaceChildren(view);
      attachCleanup(view);
    } else {
      area.replaceChildren(maybePromise);
      attachCleanup(maybePromise);
    }
  } catch (err) {
    if (token !== renderToken) return;
    area.replaceChildren(
      errorState(
        "This screen failed to load",
        (err as Error).message ?? String(err),
        () => void render(),
      ),
    );
  }
}

function attachCleanup(view: HTMLElement): void {
  const cleanup = (view as unknown as { __cleanup?: () => void }).__cleanup;
  if (typeof cleanup === "function") currentCleanup = cleanup;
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
