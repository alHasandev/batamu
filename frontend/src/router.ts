import { cleanup, signal, UrlScheme } from "nsh";

export type AppRoute =
  | { name: "home" }
  | { name: "agency"; slug: string; ssoAutofill?: string; ssoError?: string }
  | { name: "track"; code: string; token: string }
  | { name: "kiosk" }
  | { name: "login"; ssoError?: string }
  | { name: "receptionist" }
  | { name: "approvals" }
  | { name: "admin" }
  | { name: "parent" };

export function parseRouteFromUrl(rawUrl: string | null | undefined): AppRoute {
  if (!rawUrl || !rawUrl.trim()) {
    return { name: "home" };
  }

  let pathname = "/";
  let params = new URLSearchParams();
  try {
    const trimmed = rawUrl.trim();
    const hasScheme = /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(trimmed);
    const parsed = hasScheme
      ? new URL(trimmed)
      : new URL(trimmed.startsWith("/") ? `https://portal.local${trimmed}` : `https://portal.local/${trimmed}`);

    params = parsed.searchParams;
    if (parsed.protocol === "portaltamu:") {
      const routeOverride = params.get("route")?.trim();
      if (routeOverride) {
        pathname = routeOverride.replace(/\/+$/, "") || "/";
      } else if (parsed.hostname && parsed.hostname !== "sso-callback" && parsed.hostname !== "app") {
        const combined = `/${parsed.hostname}${parsed.pathname}`;
        pathname = combined.replace(/\/+$/, "") || "/";
      } else {
        pathname = parsed.pathname.replace(/\/+$/, "") || "/";
      }
    } else {
      pathname = parsed.pathname.replace(/\/+$/, "") || "/";
    }
  } catch {
    return { name: "home" };
  }

  if (pathname === "/kiosk") return { name: "kiosk" };
  if (pathname === "/masuk" || pathname === "/login") {
    const ssoError = params.get("sso_error")?.trim() || undefined;
    return { name: "login", ssoError };
  }
  if (pathname === "/resepsionis") return { name: "receptionist" };
  if (pathname === "/persetujuan") return { name: "approvals" };
  if (pathname === "/admin") return { name: "admin" };
  if (pathname === "/induk") return { name: "parent" };

  if (pathname === "/lacak") {
    return {
      name: "track",
      code: (params.get("code") ?? "").trim().toUpperCase(),
      token: (params.get("token") ?? "").trim(),
    };
  }

  if (pathname.startsWith("/lacak/")) {
    const code = decodeURIComponent(pathname.slice("/lacak/".length)).trim().toUpperCase();
    return {
      name: "track",
      code,
      token: (params.get("token") ?? "").trim(),
    };
  }

  if (pathname.startsWith("/opd/")) {
    const slug = decodeURIComponent(pathname.slice("/opd/".length)).trim().toLowerCase();
    if (slug) {
      return {
        name: "agency",
        slug,
        ssoAutofill: params.get("sso_autofill")?.trim() || undefined,
        ssoError: params.get("sso_error")?.trim() || undefined,
      };
    }
  }

  return { name: "home" };
}

export function routeToUrlPath(route: AppRoute): string {
  switch (route.name) {
    case "home":
      return "/";
    case "agency": {
      const base = `/opd/${encodeURIComponent(route.slug)}`;
      const q = new URLSearchParams();
      if (route.ssoAutofill) q.set("sso_autofill", route.ssoAutofill);
      if (route.ssoError) q.set("sso_error", route.ssoError);
      const qs = q.toString();
      return qs ? `${base}?${qs}` : base;
    }
    case "track": {
      const base = route.code
        ? `/lacak/${encodeURIComponent(route.code)}`
        : "/lacak";
      if (route.token) {
        return `${base}?token=${encodeURIComponent(route.token)}`;
      }
      return base;
    }
    case "kiosk":
      return "/kiosk";
    case "login":
      return route.ssoError
        ? `/masuk?sso_error=${encodeURIComponent(route.ssoError)}`
        : "/masuk";
    case "receptionist":
      return "/resepsionis";
    case "approvals":
      return "/persetujuan";
    case "admin":
      return "/admin";
    case "parent":
      return "/induk";
  }
}

export const currentRoute = signal<AppRoute>(parseRouteFromUrl(UrlScheme.url()));

export function navigateTo(
  route: AppRoute,
  mode: "push" | "replace" = "push",
): void {
  currentRoute.set(route);
  const path = routeToUrlPath(route);
  try {
    UrlScheme.setUrl(path, { history: mode });
  } catch {
    // Non-web or headless environments keep the in-memory route state.
  }
}

export function initRouterListener(): () => void {
  currentRoute.set(parseRouteFromUrl(UrlScheme.url()));
  const unsubChange = UrlScheme.on("change", () => {
    currentRoute.set(parseRouteFromUrl(UrlScheme.url()));
  });
  const unsubOpen = UrlScheme.on("open", (ev) => {
    currentRoute.set(parseRouteFromUrl(ev.url));
  });
  const stop = () => {
    unsubChange();
    unsubOpen();
  };
  cleanup(stop);
  return stop;
}
