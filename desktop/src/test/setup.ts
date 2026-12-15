/**
 * Global setup of the Vitest run.
 *
 * The pure unit tests run in node, the component test asks for jsdom with a
 * `@vitest-environment jsdom` docblock. Everything in here is therefore
 * guarded — it must never touch a browser global when there is none.
 */

const g = globalThis as unknown as Record<string, unknown>;

if (typeof g.window !== "undefined" && typeof g.document !== "undefined") {
  const win = g.window as unknown as Record<string, unknown>;

  // Node's Web Storage can shadow the jsdom storage in Vitest workers.
  const dom = g.jsdom as { window: Window } | undefined;
  if (dom) {
    for (const key of ["localStorage", "sessionStorage"] as const) {
      Object.defineProperty(globalThis, key, { configurable: true, value: dom.window[key] });
    }
  }

  // Radix (and therefore the floating-ui popper) observes its anchor element.
  if (typeof g.ResizeObserver === "undefined") {
    class ResizeObserverStub {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
    g.ResizeObserver = ResizeObserverStub;
    win.ResizeObserver = ResizeObserverStub;
  }

  // jsdom has no `matchMedia`.
  if (typeof g.matchMedia === "undefined") {
    const matchMedia = (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    });
    g.matchMedia = matchMedia;
    win.matchMedia = matchMedia;
  }

  // jsdom implements neither of the two scrolling helpers.
  const proto = (g.Element as unknown as { prototype: Record<string, unknown> })
    .prototype;
  if (typeof proto.scrollIntoView !== "function") {
    proto.scrollIntoView = () => {};
  }
  if (typeof proto.scrollTo !== "function") {
    proto.scrollTo = () => {};
  }

  // React needs to know that it runs inside a test environment.
  g.IS_REACT_ACT_ENVIRONMENT = true;
}
