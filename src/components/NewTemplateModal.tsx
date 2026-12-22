import React, { useState } from "react";
import { X, FilePlus2 } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";
import type {
  CompilerEnvPreset,
  CompilerEnvTargetMode,
  TemplateKind,
} from "../types";

export const NewTemplateModal: React.FC = () => {
  const { templateModalOpen, setTemplateModalOpen, createFromTemplate, pushCliError } =
    useNixDockStore();

  const [kind, setKind] = useState<TemplateKind | "compiler_env">("home_module");
  const [name, setName] = useState("my-tool");
  const [relPath, setRelPath] = useState("apps/home/my-tool.nix");
  const [packagesText, setPackagesText] = useState("ripgrep, fd");
  const [category, setCategory] = useState("Utilities");
  const [description, setDescription] = useState("");
  const [runCheck, setRunCheck] = useState(false);

  // Compiler Environment fields
  const [cePreset, setCePreset] = useState<CompilerEnvPreset>("clang_stdenv");
  const [ceTargetMode, setCeTargetMode] = useState<CompilerEnvTargetMode>("shell_nix");
  const [strictDeps, setStrictDeps] = useState(true);
  const [nativeInputsText, setNativeInputsText] = useState("cmake, pkg-config");
  const [buildInputsText, setBuildInputsText] = useState("openssl");
  const [crossTarget, setCrossTarget] = useState("aarch64-multiplatform");
  const [rustStaticCaveat, setRustStaticCaveat] = useState(false);

  if (!templateModalOpen) return null;

  const handleKindChange = (next: TemplateKind | "compiler_env") => {
    setKind(next);
    const clean = name.trim() || "my-tool";
    if (next === "home_module") setRelPath(`apps/home/${clean}.nix`);
    else if (next === "system_module") setRelPath(`apps/system/${clean}.nix`);
    else if (next === "dev_shell") setRelPath(`shells/${clean}.nix`);
    else if (next === "compiler_env") setRelPath(`shells/${clean}.nix`);
    else setRelPath(`apps/${clean}/flake.nix`);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (kind === "compiler_env") {
      try {
        const preview = await api.previewCompilerEnv({
          preset: cePreset,
          name,
          target_mode: ceTargetMode,
          rel_path: relPath,
          strict_deps: strictDeps,
          native_build_inputs: nativeInputsText.split(",").map((s) => s.trim()).filter(Boolean),
          build_inputs: buildInputsText.split(",").map((s) => s.trim()).filter(Boolean),
          deps_build_build: [],
          native_check_inputs: [],
          cross_target: crossTarget,
          rust_static_caveat: rustStaticCaveat,
          hardening_disable: [],
          hardening_enable: [],
          nix_debug: null,
          pre_configure_ld_cc: false,
          wrap_cc: cePreset === "wrap_cc" ? {
            cc: "pkgs.gcc.cc",
            bintools: "pkgs.binutils",
            libc: "",
            no_libc: false,
            native_libc: true,
            libcxx: "",
            is_clang: false,
            is_gnu: true,
            is_ccache: false,
            extra_tools: [],
            extra_packages: [],
            extra_build_commands: "",
          } : null,
          fhs: cePreset === "build_fhs_env" ? {
            name,
            target_pkgs: buildInputsText.split(",").map((s) => s.trim()).filter(Boolean),
            multi_pkgs: [],
            run_script: "bash",
            profile: "",
          } : null,
        });
        setTemplateModalOpen(false);
        useNixDockStore.setState({
          pendingBatchPreview: preview,
          editorContent: preview.diff_text,
          originalContent: preview.diff_text,
          editorDirty: false,
          editorMode: "batch_diff",
          jumpToLine: null,
        });
      } catch (err) {
        pushCliError("preview_compiler_env", err);
      }
      return;
    }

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
              <option value="compiler_env">
                Compiler Environment (stdenv / clang / cross / static / FHS)
              </option>
              <option value="standalone_flake">
                Standalone app flake (wired to root flake.lock)
              </option>
            </select>
          </div>

          {kind === "compiler_env" && (
            <div className="p-2 rounded-[4px] bg-[#fafafa] dark:bg-[#1e1e1e] border border-gray-200 dark:border-neutral-700 space-y-2">
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="block font-medium mb-1">Toolchain Preset</label>
                  <select
                    value={cePreset}
                    onChange={(e) => setCePreset(e.target.value as CompilerEnvPreset)}
                    className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700"
                  >
                    <option value="gcc_stdenv">GCC stdenv</option>
                    <option value="clang_stdenv">clangStdenv</option>
                    <option value="libcxx_stdenv">libcxxStdenv (Clang + libc++)</option>
                    <option value="pkgs_llvm">pkgsLLVM (LLVM + lld)</option>
                    <option value="pkgs_static">pkgsStatic (musl)</option>
                    <option value="pkgs_cross">pkgsCross</option>
                    <option value="wrap_cc">wrapCC (cc-wrapper)</option>
                    <option value="build_fhs_env">buildFHSEnv (bubblewrap)</option>
                  </select>
                </div>
                <div>
                  <label className="block font-medium mb-1">Target File</label>
                  <select
                    value={ceTargetMode}
                    onChange={(e) => setCeTargetMode(e.target.value as CompilerEnvTargetMode)}
                    className="w-full h-7 px-2 rounded-[4px] bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700"
                  >
                    <option value="shell_nix">Standalone shell.nix</option>
                    <option value="package_nix">Standalone package.nix</option>
                    <option value="flake_wire">Wire into flake.nix (CST)</option>
                  </select>
                </div>
              </div>

              {cePreset === "pkgs_cross" && (
                <div>
                  <label className="block font-medium mb-1">Cross Target / Triple</label>
                  <input
                    list="cross-targets"
                    value={crossTarget}
                    onChange={(e) => setCrossTarget(e.target.value)}
                    className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700"
                  />
                  <datalist id="cross-targets">
                    <option value="aarch64-multiplatform" />
                    <option value="raspberryPi" />
                    <option value="mingw-msvcrt-x86_64" />
                    <option value="armhf-embedded" />
                  </datalist>
                </div>
              )}

              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="block font-medium mb-1">nativeBuildInputs</label>
                  <input
                    type="text"
                    value={nativeInputsText}
                    onChange={(e) => setNativeInputsText(e.target.value)}
                    className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700"
                  />
                </div>
                <div>
                  <label className="block font-medium mb-1">buildInputs</label>
                  <input
                    type="text"
                    value={buildInputsText}
                    onChange={(e) => setBuildInputsText(e.target.value)}
                    className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700"
                  />
                </div>
              </div>

              <div className="flex items-center gap-4">
                <label className="flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={strictDeps}
                    onChange={(e) => setStrictDeps(e.target.checked)}
                    className="accent-[#0067c0]"
                  />
                  <span>strictDeps = true</span>
                </label>
                {cePreset === "pkgs_static" && (
                  <label className="flex items-center gap-1.5 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={rustStaticCaveat}
                      onChange={(e) => setRustStaticCaveat(e.target.checked)}
                      className="accent-[#0067c0]"
                    />
                    <span>Rust musl linker</span>
                  </label>
                )}
              </div>
            </div>
          )}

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
