import { platform } from "nsh";
import { isAvailable as isDesktopAvailable, Menu } from "nsh/desktop";
import { BackHandler } from "nsh/mobile";

import { currentRoute, type AppRoute } from "../router";

export interface NativeBridgeActions {
  onOpenServerSettings: () => void;
  onNavigate: (route: AppRoute) => void;
}

export function setupNativeBridge(actions: NativeBridgeActions): () => void {
  const disposers: Array<() => void> = [];

  if (isDesktopAvailable) {
    try {
      Menu.setApplicationMenu([
        {
          label: "Portal Tamu Digital",
          submenu: [
            { role: "about" },
            { type: "separator" },
            {
              label: "Pengaturan Server API...",
              shortcut: "mod+,",
              onSelect: () => actions.onOpenServerSettings(),
            },
            { type: "separator" },
            { role: "hide" },
            { role: "hideOthers" },
            { role: "showAll" },
            { type: "separator" },
            { role: "quit" },
          ],
        },
        {
          label: "Navigasi",
          submenu: [
            {
              label: "Portal Publik OPD",
              shortcut: "mod+1",
              onSelect: () => actions.onNavigate({ name: "home" }),
            },
            {
              label: "Mode Kiosk Lobi",
              shortcut: "mod+2",
              onSelect: () => actions.onNavigate({ name: "kiosk" }),
            },
            {
              label: "Masuk Pegawai",
              shortcut: "mod+3",
              onSelect: () => actions.onNavigate({ name: "login" }),
            },
            { type: "separator" },
            {
              label: "Pengaturan Server API...",
              onSelect: () => actions.onOpenServerSettings(),
            },
          ],
        },
        {
          label: "Edit",
          submenu: [
            { role: "undo" },
            { role: "redo" },
            { type: "separator" },
            { role: "cut" },
            { role: "copy" },
            { role: "paste" },
            { role: "selectAll" },
          ],
        },
        {
          label: "Jendela",
          submenu: [
            { role: "minimize" },
            { role: "zoom" },
            { role: "toggleFullScreen" },
            { type: "separator" },
            { role: "close" },
          ],
        },
      ]);
      disposers.push(() => {
        try {
          Menu.setApplicationMenu(null);
        } catch {
          // Ignore cleanup errors on shutdown
        }
      });
    } catch {
      // Headless or web environment without native menus
    }
  }

  if (platform.os === "android") {
    try {
      const unsubBack = BackHandler.on("press", () => {
        if (currentRoute().name !== "home") {
          actions.onNavigate({ name: "home" });
          return true;
        }
        return false;
      });
      disposers.push(unsubBack);
    } catch {
      // Ignore outside Android runtime
    }
  }

  return () => {
    for (const dispose of disposers) {
      try {
        dispose();
      } catch {
        // Ignore cleanup errors
      }
    }
  };
}
