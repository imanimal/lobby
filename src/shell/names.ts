import type { IconName } from "../ui/Icon";
import type { View } from "../lib/store";

export const VIEW_INFO: Record<View, { label: string; icon: IconName }> = {
  library: { label: "Library", icon: "library" },
  game: { label: "Game", icon: "controller" },
  downloads: { label: "Downloads", icon: "downloads" },
  storage: { label: "Storage", icon: "database" },
  accounts: { label: "Accounts", icon: "user" },
  settings: { label: "Settings", icon: "settings" },
};
