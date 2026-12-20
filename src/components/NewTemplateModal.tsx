import React, { useState } from "react";
import { X, FilePlus2 } from "lucide-react";
import { useNixDockStore } from "../store";
import type { TemplateKind } from "../types";

export const NewTemplateModal: React.FC = () => {
  const { templateModalOpen, setTemplateModalOpen, createFromTemplate } =
    useNixDockStore();

  const [kind, setKind] = useState<TemplateKind>("home_module");
  const [name, setName] = useState("my-tool");
  const [relPath, setRelPath] = useState("apps/home/my-tool.nix");
  const [packagesText, setPackagesText] = useState("ripgrep, fd");
  const [category, setCategory] = useState("Utilities");
  const [description, setDescription] = useState("");
  const [runCheck, setRunCheck] = useState(false);

  if (!templateModalOpen) return null;

  const handleKindChange = (next: TemplateKind) => {
    setKind(next);
    const clean = name.trim() || "my-tool";
    if (next === "home_module") setRelPath(`apps/home/${clean}.nix`);
    else if (next === "system_module") setRelPath(`apps/system/${clean}.nix`);
    else if (next === "dev_shell") setRelPath(`shells/${clean}.nix`);
    else setRelPath(`apps/${clean}/flake.nix`);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const packages = packagesText
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);

    await createFromTemplate(
      {
        kind,
        name,
        rel_path: relPath,
        packages,
        category,
        description,
      },
      runCheck
    );
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-md bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <FilePlus2 className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>New Flake / Module from Template</span>
          </div>
          <button
            onClick={() => setTemplateModalOpen(false)}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="p-3 space-y-2.5 text-xs">
          <div>
            <label className="block font-medium mb-1">Template Type</label>
            <select
              value={kind}
              onChange={(e) => handleKindChange(e.target.value as TemplateKind)}
              className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            >
              <option value="home_module">Home Manager app module</option>
              <option value="system_module">NixOS system module</option>
              <option value="dev_shell">DevShell (with packages)</option>
              <option value="standalone_flake">
                Standalone app flake (wired to root flake.lock)
              </option>
            </select>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div>
              <label className="block font-medium mb-1">Name</label>
              <input
                type="text"
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">@category</label>
              <input
                type="text"
                value={category}
                onChange={(e) => setCategory(e.target.value)}
                className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
              />
            </div>
          </div>

          <div>
            <label className="block font-medium mb-1">Relative Path</label>
            <input
              type="text"
              required
              value={relPath}
              onChange={(e) => setRelPath(e.target.value)}
              placeholder="./apps/my-tool.nix"
              className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            />
          </div>

          <div>
            <label className="block font-medium mb-1">
              Packages (comma-separated)
            </label>
            <input
              type="text"
              value={packagesText}
              onChange={(e) => setPackagesText(e.target.value)}
              placeholder="ripgrep, fd, jq"
              className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            />
          </div>

          <div>
            <label className="block font-medium mb-1">@desc (optional)</label>
            <input
              type="text"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Short description for header"
              className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            />
          </div>

          <label className="flex items-center gap-2 pt-1 cursor-pointer">
            <input
              type="checkbox"
              checked={runCheck}
              onChange={(e) => setRunCheck(e.target.checked)}
              className="accent-[#0067c0]"
            />
            <span>Run <code className="font-mono">nix flake check --no-build</code> after creating</span>
          </label>

          <div className="pt-2 flex justify-end gap-2 border-t border-gray-200 dark:border-neutral-700">
            <button
              type="button"
              onClick={() => setTemplateModalOpen(false)}
              className="h-7 px-3 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700"
            >
              Cancel
            </button>
            <button
              type="submit"
              className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium"
            >
              Generate &amp; Open
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
