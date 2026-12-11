import { signal } from "nsh";

import { fetchCurrentUser, logoutStaff, refreshCsrfToken } from "../api/client";
import type { AuthUserView, UserRole } from "../api/types";
import type { AppRoute } from "../router";
import { navigateTo } from "../router";

export const currentUser = signal<AuthUserView | null>(null);
export const authReady = signal<boolean>(false);

export function defaultRouteForRole(role: UserRole): AppRoute {
  switch (role) {
    case "super_admin":
      return { name: "parent" };
    case "executive":
      return currentUser()?.agency_id ? { name: "admin" } : { name: "parent" };
    case "agency_admin":
      return { name: "admin" };
    case "approver_host":
      return { name: "approvals" };
    case "receptionist":
      return { name: "receptionist" };
  }
}

export async function bootstrapSession(): Promise<void> {
  try {
    await refreshCsrfToken().catch(() => "");
    const user = await fetchCurrentUser();
    currentUser.set(user);
  } catch {
    currentUser.set(null);
  } finally {
    authReady.set(true);
  }
}

export function setAuthenticatedUser(user: AuthUserView | null): void {
  currentUser.set(user);
  authReady.set(true);
}

export async function performLogout(redirectToHome = true): Promise<void> {
  try {
    await logoutStaff();
  } catch {
    // Clear local session even if server session already expired.
  } finally {
    currentUser.set(null);
    if (redirectToHome) {
      navigateTo({ name: "home" });
    }
  }
}
