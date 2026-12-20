import React from "react";
import { useNixDockStore } from "../store";

export const StatusBar: React.FC = () => {
  const { repoStatus, modules, lastDryBuildText, errors } = useNixDockStore();
  const enabledCount = modules.filter((m) => m.enabled).length;

  return (
    <footer className="h-6 bg-[#0067c0] text-white px-3 flex items-center justify-between text-[11px] select-none shrink-0">
      <div className="flex items-center gap-4 truncate">
        <span>
          Repo: {repoStatus ? `${repoStatus.path} (${repoStatus.branch})` : "None"}
        </span>
        <span>
          flake.lock:{" "}
          {repoStatus?.has_lock
            ? `${repoStatus.lock_status}${repoStatus.lock_modified_at ? ` (${repoStatus.lock_modified_at})` : ""}`
            : "Missing"}
        </span>
        {repoStatus && (
          <span>Git dirty: {repoStatus.git_dirty_count}</span>
        )}
        <span>Enabled: {enabledCount} modules</span>
        <span>
          Last Dry-Build: {lastDryBuildText}
          {errors.length > 0 ? ` (${errors.length} errors)` : ""}
        </span>
      </div>
      <span>UTF-8</span>
    </footer>
  );
};
