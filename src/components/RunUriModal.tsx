import React, { useEffect, useRef, useState } from "react";
import { X, Terminal, CheckCircle2, AlertCircle, ShieldAlert } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";
import type { FlakeCapability } from "../types";

interface Candidate {
  ref: string;
  name: string;
  description: string;
  source: "FlakeHub" | "nixpkgs" | "local";
}

function normalizeFlakeRef(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  const hashIdx = trimmed.indexOf("#");
  const base = hashIdx >= 0 ? trimmed.slice(0, hashIdx).trim() : trimmed;
  const fragment = hashIdx >= 0 ? trimmed.slice(hashIdx + 1).trim() : "";

  const lower = base.toLowerCase();
  const isArchive =
    lower.endsWith(".tar.gz") ||
    lower.endsWith(".tgz") ||
    lower.endsWith(".tar.xz") ||
    lower.endsWith(".tar.bz2") ||
    lower.endsWith(".zip");

  let normBase = base;
  if (!isArchive && !lower.startsWith("https://flakehub.com/")) {
    const ghMatch = base.match(
      /^https?:\/\/github\.com\/([^/]+)\/([^/]+?)(?:\.git)?(?:\/tree\/(.+?))?\/?$/i
    );
    const glMatch = base.match(
      /^https?:\/\/gitlab\.com\/([^/]+)\/([^/]+?)(?:\.git)?(?:\/-\/tree\/(.+?)|\/tree\/(.+?))?\/?$/i
    );
    if (ghMatch) {
      const [, owner, repo, branch] = ghMatch;
      normBase = branch ? `github:${owner}/${repo}/${branch}` : `github:${owner}/${repo}`;
    } else if (glMatch) {
      const [, owner, repo, branchA, branchB] = glMatch;
      const branch = branchA || branchB;
      normBase = branch ? `gitlab:${owner}/${repo}/${branch}` : `gitlab:${owner}/${repo}`;
    } else if (lower.startsWith("https://codeberg.org/") || lower.startsWith("http://codeberg.org/")) {
      normBase = `git+${base.replace(/\/+$/, "").replace(/\.git$/, "")}`;
    }
  }

  return fragment ? `${normBase}#${fragment}` : normBase;
}

export const RunUriModal: React.FC = () => {
  const {
    runUriModalOpen,
    setRunUriModalOpen,
    allowUnfree,
    setAllowUnfree,
    runTemporary,
    modules,
  } = useNixDockStore();

  const [flakeRef, setFlakeRef] = useState("nixpkgs#hello");
  const [argsText, setArgsText] = useState("");
  const [candidates, setCandidates] = useState<Candidate[]>([]);
  const [loading, setLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [verifiedSelected, setVerifiedSelected] = useState(false);
  const [capability, setCapability] = useState<FlakeCapability | null>(null);
  const [checkingCap, setCheckingCap] = useState(false);
  const cacheRef = useRef<Record<string, Candidate[]>>({});

  useEffect(() => {
    if (!runUriModalOpen) return;
    const q = flakeRef.trim().replace(/^nixpkgs#/, "");
    if (!q || q.startsWith("http://") || q.startsWith("https://")) {
      setCandidates([]);
      return;
    }

    if (cacheRef.current[q]) {
      setCandidates(cacheRef.current[q]);
      return;
    }

    const timer = setTimeout(async () => {
      setLoading(true);
      setCatalogError(null);
      const localMatches: Candidate[] = modules
        .filter((m) => m.is_flake && m.name.toLowerCase().includes(q.toLowerCase()))
        .slice(0, 4)
        .map((m) => ({
          ref: m.path.replace(/\/flake\.nix$/, ""),
          name: m.name,
          description: m.description || m.rel_path,
          source: "local",
        }));

      const [fhRes, npRes] = await Promise.allSettled([
        api.searchFlakeHub(q),
        api.searchPackages(q),
      ]);

      const combined: Candidate[] = [...localMatches];
      const errors: string[] = [];

      if (fhRes.status === "fulfilled") {
        for (const fh of fhRes.value.slice(0, 5)) {
          combined.push({
            ref: fh.url,
            name: fh.full_name,
            description: fh.description,
            source: "FlakeHub",
          });
        }
      } else {
        errors.push(`FlakeHub: ${String(fhRes.reason)}`);
      }

      if (npRes.status === "fulfilled") {
        for (const pkg of npRes.value.slice(0, 5)) {
          combined.push({
            ref: `nixpkgs#${pkg.pname}`,
            name: `${pkg.pname} (${pkg.version})`,
            description: pkg.description,
            source: "nixpkgs",
          });
        }
      } else {
        errors.push(`nixpkgs: ${String(npRes.reason)}`);
      }

      if (combined.length > 0) {
        cacheRef.current[q] = combined;
      }
      setCandidates(combined);
      setCatalogError(errors.length === 2 ? errors.join(" | ") : null);
      setLoading(false);
    }, 250);

    return () => clearTimeout(timer);
  }, [flakeRef, runUriModalOpen, modules]);

  if (!runUriModalOpen) return null;

  const checkCapabilities = async (targetRef: string) => {
    const normalized = normalizeFlakeRef(targetRef);
    setCheckingCap(true);
    setCatalogError(null);
    try {
      const cap = await api.inspectFlakeCapabilities(normalized);
      setCapability(cap);
    } catch (e) {
      setCapability(null);
      setCatalogError(String(e));
    } finally {
      setCheckingCap(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (capability && !capability.runnable) return;
    const normalized = normalizeFlakeRef(flakeRef);
    const args = argsText
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    setRunUriModalOpen(false);
    await runTemporary(normalized, args, allowUnfree);
  };

  const normalizedPreview = normalizeFlakeRef(flakeRef);
  const showNormalizedHint =
    normalizedPreview.length > 0 && normalizedPreview !== flakeRef.trim();

  const runBlocked = capability !== null && !capability.runnable;

  return (
    <div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
      <div className="w-full max-w-lg bg-white dark:bg-[#252526] border border-gray-300 dark:border-neutral-700 rounded-[4px] shadow-xl overflow-hidden">
        <div className="h-9 px-3 bg-[#f3f3f3] dark:bg-[#2d2d2d] border-b border-gray-300 dark:border-neutral-700 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <Terminal className="w-3.5 h-3.5 text-[#0067c0]" />
            <span>Try Without Installing (nix run)</span>
          </div>
          <button
            onClick={() => setRunUriModalOpen(false)}
            className="p-1 rounded-[4px] hover:bg-gray-200 dark:hover:bg-neutral-700"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="p-3 space-y-2.5 text-xs">
          <div>
            <div className="flex items-center justify-between mb-1">
              <label className="font-medium">
                Flake Reference or Search Catalog
              </label>
              {verifiedSelected ? (
                <span className="inline-flex items-center gap-1 text-[10px] text-emerald-600 dark:text-emerald-400">
                  <CheckCircle2 className="w-3 h-3" /> Catalog-verified
                </span>
              ) : (
                <span className="inline-flex items-center gap-1 text-[10px] text-gray-500">
                  <AlertCircle className="w-3 h-3" /> Unverified raw URI
                </span>
              )}
            </div>
            <div className="flex gap-1.5">
              <input
                type="text"
                required
                value={flakeRef}
                onChange={(e) => {
                  setFlakeRef(e.target.value);
                  setVerifiedSelected(false);
                  setCapability(null);
                  setCatalogError(null);
                }}
                placeholder="Search nixpkgs / FlakeHub or enter github:owner/repo..."
                className="flex-1 h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
              />
              <button
                type="button"
                disabled={checkingCap || !flakeRef.trim()}
                onClick={() => checkCapabilities(flakeRef)}
                className="h-7 px-2.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700 text-[11px] disabled:opacity-40"
              >
                {checkingCap ? "Checking..." : "Check"}
              </button>
            </div>
            {showNormalizedHint && (
              <div className="mt-1 text-[10px] font-mono text-[#0067c0] dark:text-blue-400">
                Flake ref: {normalizedPreview}
              </div>
            )}
          </div>

          {capability && (
            <div
              className={`px-2.5 py-1.5 rounded-[4px] border text-[11px] flex items-center justify-between ${
                capability.runnable
                  ? "bg-emerald-50 dark:bg-emerald-950/30 border-emerald-200 dark:border-emerald-800 text-emerald-700 dark:text-emerald-300"
                  : "bg-amber-50 dark:bg-amber-950/30 border-amber-200 dark:border-amber-800 text-amber-800 dark:text-amber-300"
              }`}
            >
              <span className="inline-flex items-center gap-1.5 font-medium">
                <ShieldAlert className="w-3.5 h-3.5" />
                {capability.label}
              </span>
              {capability.has_devshell && (
                <button
                  type="button"
                  onClick={async () => {
                    setRunUriModalOpen(false);
                    await api.openDevShell(flakeRef);
                  }}
                  className="px-2 py-0.5 rounded-[4px] bg-[#0067c0] text-white text-[10px]"
                >
                  Open DevShell
                </button>
              )}
            </div>
          )}

          {(loading || catalogError || candidates.length > 0) && (
            <div className="max-h-40 overflow-y-auto border border-gray-200 dark:border-neutral-700 rounded-[4px] bg-[#fafafa] dark:bg-[#1e1e1e]">
              {loading && (
                <div className="p-2 text-[11px] text-gray-500">
                  Querying FlakeHub &amp; nixpkgs...
                </div>
              )}
              {catalogError && (
                <div className="p-2 text-[11px] text-red-600 dark:text-red-400">
                  {catalogError}
                </div>
              )}
              {candidates.map((c, idx) => (
                <button
                  type="button"
                  key={`${c.source}-${c.ref}-${idx}`}
                  onClick={() => {
                    setFlakeRef(c.ref);
                    setVerifiedSelected(true);
                    setCapability(null);
                    setCatalogError(null);
                    checkCapabilities(c.ref);
                  }}
                  className="w-full text-left px-2.5 py-1.5 border-b last:border-b-0 border-gray-200 dark:border-neutral-800 hover:bg-[#eff6fc] dark:hover:bg-[#1a3a5c]/40 flex items-center justify-between gap-2"
                >
                  <div className="min-w-0">
                    <div className="font-mono font-medium truncate">{c.name}</div>
                    <div className="text-[11px] text-gray-500 truncate">
                      {c.description}
                    </div>
                  </div>
                  <span className="px-1.5 py-0.5 rounded-[4px] bg-gray-200 dark:bg-neutral-700 text-[10px] shrink-0">
                    {c.source}
                  </span>
                </button>
              ))}
            </div>
          )}

          <div>
            <label className="block font-medium mb-1">
              Arguments (passed after <code className="font-mono">--</code>)
            </label>
            <input
              type="text"
              value={argsText}
              onChange={(e) => setArgsText(e.target.value)}
              placeholder="--help --verbose"
              className="w-full h-7 px-2 font-mono rounded-[4px] bg-white dark:bg-[#1e1e1e] border border-gray-300 dark:border-neutral-700"
            />
          </div>

          <label className="flex items-center gap-2 pt-1 cursor-pointer">
            <input
              type="checkbox"
              checked={allowUnfree}
              onChange={(e) => setAllowUnfree(e.target.checked)}
              className="accent-[#0067c0]"
            />
            <span>
              Allow Unfree (<code className="font-mono">--impure</code> +{" "}
              <code className="font-mono">NIXPKGS_ALLOW_UNFREE=1</code>)
            </span>
          </label>

          <div className="pt-2 flex justify-end gap-2 border-t border-gray-200 dark:border-neutral-700">
            <button
              type="button"
              onClick={() => setRunUriModalOpen(false)}
              className="h-7 px-3 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-100 dark:hover:bg-neutral-700"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={runBlocked || !flakeRef.trim()}
              onClick={async () => {
                const normalized = normalizeFlakeRef(flakeRef);
                const name = normalized.split(/[#/]/).pop() || normalized;
                await api.saveLaunchProfile({
                  id: "",
                  name,
                  uri: normalized,
                  attr: "default",
                  cwd: "/tmp",
                  args: argsText.trim().split(/\s+/).filter(Boolean),
                  env: {},
                  allow_unfree: allowUnfree,
                  impure: allowUnfree,
                  status: "Cold (needs eval/download)",
                  last_error: null,
                  gc_root_path: null,
                  desktop_entry_path: null,
                });
                setRunUriModalOpen(false);
                useNixDockStore.getState().setCenterTab("launchers");
              }}
              className="h-7 px-3 rounded-[4px] border border-[#0067c0] text-[#0067c0] hover:bg-[#eff6fc] dark:hover:bg-[#1a3a5c]/40 font-medium disabled:opacity-40"
            >
              Pin as Launcher
            </button>
            <button
              type="submit"
              disabled={runBlocked}
              title={runBlocked ? capability?.label : "Run temporary"}
              className="h-7 px-3 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white font-medium disabled:opacity-40 disabled:cursor-not-allowed"
            >
              Run (Temporary)
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
