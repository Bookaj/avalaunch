import { create } from "zustand";
import { api } from "./api";
import type {
  BuildProgressPayload,
  DetectedTools,
  DiffEntry,
  DiscoveredFlake,
  FlakeHubResult,
  FlakeInputPreview,
  Generation,
  GitInfo,
  NixError,
  NixModule,
  RepoStatus,
  Scope,
  SearchResult,
  SearchScope,
  TemplateRequest,
  UnifiedScopeCounts,
  UnifiedSearchItem,
  BatchLayoutMode,
  BatchPreview,
  AppLogEntry,
  WorkflowGraph,
} from "./types";

const REPO_STORAGE_KEY = "nixdock_repo_path";
const REPO_HOSTS_KEY = "avalaunch_repo_hosts_v1";
const DEFAULT_INSTALL_TARGET_KEY = "avalaunch_default_install_target";

function loadSavedRepoHosts(): Record<string, string> {
  try {
    const raw = localStorage.getItem(REPO_HOSTS_KEY);
    if (raw) return JSON.parse(raw);
  } catch {
    // ignore
  }
  return {};
}

function saveRepoHost(repoPath: string, host: string) {
  if (!repoPath.trim()) return;
  try {
    const map = loadSavedRepoHosts();
    map[repoPath.trim()] = host.trim();
    localStorage.setItem(REPO_HOSTS_KEY, JSON.stringify(map));
  } catch {
    // ignore
  }
}

export function resolveInstallTarget(opts: {
  kind?: string;
  hasNixosModule?: boolean;
  hasHmModule?: boolean;
  defaultTarget: Scope;
}): Scope {
  if (opts.hasNixosModule || opts.kind === "system") return "system";
  if (opts.hasHmModule || opts.kind === "home") return "home";
  return opts.defaultTarget;
}

function loadDefaultInstallTarget(): Scope {
  try {
    const v = localStorage.getItem(DEFAULT_INSTALL_TARGET_KEY);
    if (v === "home" || v === "system") return v;
  } catch {
    // ignore
  }
  return "system";
}

export type CenterTab = "main" | "modules" | "workflow" | "discovered" | "search" | "flakehub" | "launchers" | "diff";
export type BottomTab = "errors" | "log" | "git" | "shell" | "app_logs";
export type EditorMode =
  | "module"
  | "generated"
  | "git"
  | "flakehub_inspect"
  | "flakehub_diff"
  | "batch_diff";

const EXPERIMENTAL_KEY = "avalaunch_experimental_v1";

function loadExperimentalEnabled(): boolean {
  try {
    return localStorage.getItem(EXPERIMENTAL_KEY) === "true";
  } catch {
    return false;
  }
}

interface NixDockState {
  darkMode: boolean;
  mockMode: boolean;
  repoStatus: RepoStatus | null;
  modules: NixModule[];
  selectedModuleId: string | null;
  editorContent: string;
  originalContent: string;
  editorDirty: boolean;
  editorMode: EditorMode;
  jumpToLine: number | null;

  centerTab: CenterTab;
  bottomTab: BottomTab;
  bottomOpen: boolean;

  searchQuery: string;
  searchScope: SearchScope;
  searchResults: SearchResult[];
  unifiedResults: UnifiedSearchItem[];
  scopeCounts: UnifiedScopeCounts;
  optionsSource: string;
  searchPage: number;
  searching: boolean;

  flakeHubQuery: string;
  flakeHubResults: FlakeHubResult[];
  flakeHubSearching: boolean;
  pendingFlakeInput: FlakeInputPreview | null;
  batchQueue: Record<string, UnifiedSearchItem>;
  batchLayoutMode: BatchLayoutMode;
  pendingBatchPreview: BatchPreview | null;
  experimentalEnabled: boolean;
  templateModalOpen: boolean;
  runUriModalOpen: boolean;
  nixRunActive: boolean;
  allowUnfree: boolean;
  defaultInstallTarget: Scope;
  flakeAttr: string;
  availableHosts: string[];

  errors: NixError[];
  diffs: DiffEntry[];
  logs: string[];
  rawLogs: string[];
  appLogs: AppLogEntry[];
  gitInfo: GitInfo;
  generations: Generation[];
  tools: DetectedTools | null;

  dryBuildPassed: boolean;
  lastDryBuildText: string;
  busy: boolean;
  buildProgress: BuildProgressPayload | null;
  buildOp: "Dry-Build" | "Switch" | null;
  buildTerminal: {
    op: "Dry-Build" | "Switch";
    success: boolean;
    done: number;
    expected: number;
    phase: string;
    currentItem: string;
  } | null;
  sudoPromptAction: "dry_build" | "switch" | "write_retry" | null;
  workflowGraph: WorkflowGraph | null;
  pendingSudoRetry: ((pw: string) => Promise<void>) | null;

  discoveredFlakes: DiscoveredFlake[];
  discoveringFlakes: boolean;
  statusNote: string | null;
  extraRoots: string[];

  init: () => Promise<void>;
  pickAndOpenRepo: () => Promise<void>;
  openRepoPath: (path: string) => Promise<void>;
  toggleDarkMode: () => void;
  toggleMockMode: () => Promise<void>;
  toggleBottomPanel: () => void;
  setCenterTab: (tab: CenterTab) => void;
  setBottomTab: (tab: BottomTab) => void;

  rescan: () => Promise<void>;
  selectModule: (id: string) => Promise<void>;
  toggleModuleEnabled: (id: string) => void;
  setEditorContent: (val: string) => void;
  saveEditor: () => Promise<void>;
  discardEditor: () => void;
  formatEditor: () => Promise<void>;
  viewGeneratedImports: () => Promise<void>;
  viewGitDiffInEditor: () => Promise<void>;

  setSearchQuery: (q: string) => void;
  setSearchScope: (scope: SearchScope) => void;
  setSearchPage: (page: number) => void;
  runSearch: (q: string) => Promise<void>;
  runUnifiedSearch: (q?: string) => Promise<void>;
  refreshOptionsIndex: () => Promise<void>;
  insertOptionSnippet: (
    item: UnifiedSearchItem,
    targetMode: "active_module" | "new_module",
    scopeOverride?: Scope,
    sudoPassword?: string
  ) => Promise<void>;
  addPackageAsModule: (
    pkg: SearchResult,
    scope: Scope,
    sudoPassword?: string
  ) => Promise<void>;

  searchFlakeHub: (q: string) => Promise<void>;
  inspectFlakeHub: (org: string, repo: string) => Promise<void>;
  previewAddFlakeHubInput: (org: string, repo: string, followsNixpkgs: boolean) => Promise<void>;
  confirmApplyFlakeInput: () => Promise<void>;
  cancelPendingFlakeInput: () => void;
  toggleBatchItem: (item: UnifiedSearchItem) => void;
  clearBatch: () => void;
  setBatchLayoutMode: (mode: BatchLayoutMode) => void;
  previewBatchInstall: () => Promise<void>;
  confirmBatchInstall: () => Promise<void>;
  cancelBatchPreview: () => void;
  rollbackLastBatch: () => Promise<void>;
  setExperimentalEnabled: (enabled: boolean) => void;
  previewExperimentalAtomize: (sourcePath: string) => Promise<void>;
  previewExperimentalMerge: (sources: string[]) => Promise<void>;

  setTemplateModalOpen: (open: boolean) => void;
  createFromTemplate: (req: TemplateRequest, runCheck: boolean) => Promise<void>;

  setRunUriModalOpen: (open: boolean) => void;
  setAllowUnfree: (allow: boolean) => void;
  setDefaultInstallTarget: (target: Scope) => void;
  setFlakeAttr: (attr: string) => Promise<void>;
  refreshFlakeHosts: (repoPath: string) => Promise<void>;
  runTemporary: (flakeRef: string, args?: string[], allowUnfreeOverride?: boolean) => Promise<void>;
  stopTemporaryRun: () => Promise<void>;

  discoverFlakes: (roots: string[], maxDepth?: number) => Promise<void>;
  cancelDiscoverFlakes: () => Promise<void>;
  selectDiscoveredFlake: (flake: DiscoveredFlake) => Promise<void>;
  autoScan: (extraRoot?: string) => Promise<void>;
  runFlakeCheckForSelected: () => Promise<void>;
  updateSelectedFlakeLock: () => Promise<void>;
  openSelectedDevShell: () => Promise<void>;

  runDryBuild: (sudoPassword?: string) => Promise<void>;
  runBisect: () => Promise<void>;
  runSwitch: (sudoPassword?: string) => Promise<void>;
  setSudoPromptAction: (action: "dry_build" | "switch" | "write_retry" | null) => void;
  dismissBuildTerminal: () => void;
  runRollback: () => Promise<void>;
  goToErrorLine: (file: string, line: number) => Promise<void>;
  pushCliError: (item: string, err: unknown) => void;
  refreshWorkflowGraph: () => Promise<void>;
}

export const useNixDockStore = create<NixDockState>((set, get) => ({
  darkMode: false,
  mockMode: false,
  repoStatus: null,
  modules: [],
  selectedModuleId: null,
  editorContent: "",
  originalContent: "",
  editorDirty: false,
  editorMode: "module",
  jumpToLine: null,

  centerTab: "modules",
  bottomTab: "errors",
  bottomOpen: false,

  searchQuery: "",
  searchScope: "all",
  searchResults: [],
  unifiedResults: [],
  scopeCounts: { all: 0, packages: 0, hm_options: 0, nixos_options: 0, flakes: 0 },
  optionsSource: "builtin-fallback",
  searchPage: 1,
  searching: false,

  flakeHubQuery: "",
  flakeHubResults: [],
  flakeHubSearching: false,
  pendingFlakeInput: null,
  batchQueue: {},
  batchLayoutMode: "separate",
  pendingBatchPreview: null,
  experimentalEnabled: loadExperimentalEnabled(),
  templateModalOpen: false,
  runUriModalOpen: false,
  nixRunActive: false,
  allowUnfree: false,
  defaultInstallTarget: loadDefaultInstallTarget(),
  flakeAttr: "",
  availableHosts: [],

  errors: [],
  diffs: [],
  logs: [],
  rawLogs: [],
  appLogs: [],
  gitInfo: { status_porcelain: "", diff: "", dirty_count: 0 },
  generations: [],
  tools: null,

  dryBuildPassed: false,
  lastDryBuildText: "Not run",
  busy: false,
  buildProgress: null,
  buildOp: null,
  buildTerminal: null,
  sudoPromptAction: null,
  workflowGraph: null,
  refreshWorkflowGraph: async () => {
    const st = get();
    if (!st.repoStatus) return;
    try {
      const g = await api.buildWorkflowGraph(
        st.modules,
        st.repoStatus.branch || "HEAD",
        st.repoStatus.git_dirty_count > 0,
        st.dryBuildPassed
      );
      set({ workflowGraph: g });
    } catch {
      // keep previous graph on transient error
    }
  },
  pendingSudoRetry: null,

  discoveredFlakes: [],
  discoveringFlakes: false,
  statusNote: null,
  extraRoots: [],

  pushCliError: (item: string, err: unknown) => {
    const msg = err instanceof Error ? err.message : String(err);
    set((s) => ({
      errors: [
        ...s.errors,
        {
          item,
          file: "flake.nix",
          phase: "CLI",
          message: msg,
          line: 1,
        },
      ],
      logs: [...s.logs, `[Error] ${item}: ${msg}`],
      bottomOpen: false,
      bottomTab: "errors",
    }));
  },

  init: async () => {
    await api.subscribeLogs(
      (line) => set((s) => ({ logs: [...s.logs, line] })),
      (raw) => set((s) => ({ rawLogs: [...s.rawLogs, raw] }))
    );
    await api.subscribeBuildProgress(
      (p) => set({ buildProgress: p }),
      (p) =>
        set((s) => ({
          buildProgress: null,
          busy: false,
          buildTerminal: {
            op: s.buildOp || "Dry-Build",
            success: p.phase === "done",
            done: p.done,
            expected: p.expected,
            phase: p.phase,
            currentItem: p.current_item,
          },
        }))
    );
    const [mockMode, tools] = await Promise.all([
      api.getMockMode(),
      api.detectTools(),
    ]);
    set({ mockMode, tools });

    if (mockMode) {
      await get().openRepoPath("~/nixos-config");
      return;
    }

    await get().autoScan();
  },

  autoScan: async (extraRoot?: string) => {
    const nextExtras = extraRoot
      ? Array.from(new Set([...get().extraRoots, extraRoot]))
      : get().extraRoots;
    set({
      extraRoots: nextExtras,
      statusNote: "Scanning Nix directories...",
    });
    try {
      const modules = await api.autoScanNix(nextExtras);
      set({
        modules,
        statusNote: `Auto-scanned ${modules.length} .nix file(s)`,
      });

      if (!get().repoStatus && modules.length > 0) {
        let savedRepo: string | null = null;
        try {
          savedRepo = localStorage.getItem(REPO_STORAGE_KEY);
        } catch {
          // ignore
        }

        const preferred =
          (savedRepo &&
            modules.find((m) => m.is_flake && m.path === `${savedRepo}/flake.nix`)) ||
          modules.find(
            (m) =>
              m.is_flake &&
              m.writable &&
              (m.kind === "system" || m.kind === "home")
          ) ||
          modules.find((m) => m.is_flake && m.writable) ||
          modules.find((m) => m.path === "/etc/nixos/flake.nix") ||
          modules.find((m) => m.is_flake && m.kind === "system") ||
          modules.find((m) => m.writable);

        const targetDir =
          savedRepo && savedRepo.trim()
            ? savedRepo.trim()
            : preferred?.path.replace(/\/[^/]+$/, "");

        if (targetDir) {
          try {
            const repoStatus = await api.openRepo(targetDir);
            set({ repoStatus });
            await get().refreshFlakeHosts(targetDir);
          } catch {
            if (preferred) {
              const fallbackDir = preferred.path.replace(/\/[^/]+$/, "");
              try {
                const repoStatus = await api.openRepo(fallbackDir);
                set({ repoStatus });
                await get().refreshFlakeHosts(fallbackDir);
              } catch {
                // ignore
              }
            }
          }
        }
      }

      if (modules.length > 0 && !get().selectedModuleId) {
        await get().selectModule(modules[0].id);
      }
    } catch (e) {
      set({ statusNote: null });
      get().pushCliError("auto_scan_nix", e);
    }
  },

  pickAndOpenRepo: async () => {
    try {
      const selected = await api.pickRepoDirectory();
      if (!selected) return;
      await get().openRepoPath(selected);
    } catch (e) {
      get().pushCliError("open_repo", e);
    }
  },

  openRepoPath: async (path: string) => {
    try {
      const repoStatus = await api.openRepo(path);
      if (typeof localStorage !== "undefined") {
        localStorage.setItem(REPO_STORAGE_KEY, repoStatus.path);
      }
      set({
        repoStatus,
        errors: [],
        statusNote: null,
        selectedModuleId: null,
        editorContent: "",
        originalContent: "",
        editorDirty: false,
      });
      await get().rescan();
      if (!repoStatus.has_flake) {
        set({ centerTab: "discovered" });
        await get().discoverFlakes([repoStatus.path], 4);
      }
    } catch (e) {
      if (typeof localStorage !== "undefined") {
        localStorage.removeItem(REPO_STORAGE_KEY);
      }
      set({ repoStatus: null, modules: [] });
      get().pushCliError("open_repo", e);
    }
  },

  toggleDarkMode: () => {
    set((s) => {
      const next = !s.darkMode;
      if (typeof document !== "undefined") {
        document.documentElement.classList.toggle("dark", next);
      }
      return { darkMode: next };
    });
  },

  toggleMockMode: async () => {
    const next = await api.setMockMode(!get().mockMode);
    set({ mockMode: next, errors: [], modules: [], repoStatus: null });
    if (next) {
      await get().openRepoPath("~/nixos-config");
    } else {
      const saved =
        typeof localStorage !== "undefined"
          ? localStorage.getItem(REPO_STORAGE_KEY)
          : null;
      if (saved) await get().openRepoPath(saved);
    }
  },

  toggleBottomPanel: () => set((s) => ({ bottomOpen: !s.bottomOpen })),
  setCenterTab: (tab) => {
    if (get().centerTab === "search" && tab !== "search" && get().searching) {
      api.cancelActiveSearch();
      set({ centerTab: tab, searching: false });
    } else {
      set({ centerTab: tab });
    }
  },
  setBottomTab: (tab) => set({ bottomTab: tab, bottomOpen: true }),

  rescan: async () => {
    await get().autoScan();
  },

  selectModule: async (id: string) => {
    const mod = get().modules.find((m) => m.id === id);
    if (!mod) return;
    try {
      const content = await api.readFile(mod.path);
      set({
        selectedModuleId: id,
        editorContent: content,
        originalContent: content,
        editorDirty: false,
        editorMode: "module",
        jumpToLine: mod.error_line ?? null,
      });
    } catch (e) {
      get().pushCliError(mod.rel_path, e);
    }
  },

  toggleModuleEnabled: (id: string) => {
    set((s) => ({
      dryBuildPassed: false,
      modules: s.modules.map((m) =>
        m.id === id
          ? {
              ...m,
              enabled: !m.enabled,
              status: !m.enabled ? "Selected" : "Disabled",
            }
          : m
      ),
    }));
  },

  setEditorContent: (val: string) => {
    set((s) => ({
      editorContent: val,
      editorDirty: val !== s.originalContent,
    }));
  },

  saveEditor: async () => {
    const { selectedModuleId, modules, editorContent, editorMode } = get();
    if (editorMode !== "module" || !selectedModuleId) return;
    const mod = modules.find((m) => m.id === selectedModuleId);
    if (!mod) return;
    try {
      await api.writeFile(mod.path, editorContent);
      set({
        originalContent: editorContent,
        editorDirty: false,
        dryBuildPassed: false,
      });
      await get().rescan();
    } catch (e) {
      get().pushCliError(mod.rel_path, e);
    }
  },

  discardEditor: () => {
    set((s) => ({
      editorContent: s.originalContent,
      editorDirty: false,
    }));
  },

  formatEditor: async () => {
    try {
      const formatted = await api.formatNixCode(get().editorContent);
      set((s) => ({
        editorContent: formatted,
        editorDirty: formatted !== s.originalContent,
      }));
    } catch (e) {
      get().pushCliError("format", e);
    }
  },

  viewGeneratedImports: async () => {
    try {
      const content = await api.generateImports(get().modules);
      set({
        editorContent: content,
        originalContent: content,
        editorDirty: false,
        editorMode: "generated",
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError("generated-imports.nix", e);
    }
  },

  viewGitDiffInEditor: async () => {
    try {
      const gitInfo = await api.getGitInfo();
      const text = gitInfo.diff || gitInfo.status_porcelain || "# Clean working tree";
      set({
        gitInfo,
        editorContent: text,
        originalContent: text,
        editorDirty: false,
        editorMode: "git",
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError("git diff", e);
    }
  },

  setSearchQuery: (q: string) => {
    if (!q.trim()) {
      api.cancelActiveSearch();
      set({ searchQuery: q, searchPage: 1, searching: false });
    } else {
      set({ searchQuery: q, searchPage: 1 });
    }
  },
  setSearchScope: (scope: SearchScope) => set({ searchScope: scope, searchPage: 1 }),
  setSearchPage: (page: number) => set({ searchPage: Math.max(1, page) }),

  runUnifiedSearch: async (qArg?: string) => {
    const q = qArg !== undefined ? qArg : get().searchQuery;
    set({ searchQuery: q, searching: true, searchPage: 1 });
    if (!q.trim()) {
      api.cancelActiveSearch();
      set({
        unifiedResults: [],
        searchResults: [],
        scopeCounts: { all: 0, packages: 0, hm_options: 0, nixos_options: 0, flakes: 0 },
        searching: false,
      });
      return;
    }
    try {
      const { modules, discoveredFlakes } = get();
      const res = await api.unifiedSearch(q, modules, discoveredFlakes);
      // Drop stale response if user typed something newer
      if (get().searchQuery !== q) return;
      const pkgResults: SearchResult[] = res.items
        .filter((i) => i.kind === "package")
        .map((i) => ({
          attr_path: i.subtitle,
          pname: i.title,
          version: i.version || "",
          description: i.description,
        }));
      const guardWarnings = res.warnings.filter(
        (w) =>
          w.includes("MemoryMax") ||
          w.includes("timed out") ||
          w.includes("safety cap") ||
          w.includes("cancelled")
      );
      set((s) => ({
        unifiedResults: res.items,
        searchResults: pkgResults,
        scopeCounts: res.counts,
        optionsSource: res.options_source,
        searching: false,
        logs:
          res.warnings.length > 0
            ? [...s.logs, ...res.warnings.map((w) => `[Search] ${w}`)]
            : s.logs,
        errors:
          guardWarnings.length > 0
            ? [
                ...s.errors,
                ...guardWarnings.map((w) => ({
                  item: "nix search",
                  file: "flake.nix",
                  phase: "Resource Guard",
                  message: w,
                  line: 1,
                })),
              ]
            : s.errors,
        bottomOpen: guardWarnings.length > 0 ? true : s.bottomOpen,
      }));
    } catch (e) {
      set({ searching: false });
      const msg = String(e);
      if (!msg.includes("superseded")) {
        get().pushCliError("unified_search", e);
      }
    }
  },

  runSearch: async (q: string) => {
    await get().runUnifiedSearch(q);
  },

  refreshOptionsIndex: async () => {
    try {
      const msg = await api.refreshOptionsIndex();
      set((s) => ({
        optionsSource: "flake-eval (cached)",
        logs: [...s.logs, `[NixDock] ${msg}`],
      }));
      if (get().searchQuery.trim()) {
        await get().runUnifiedSearch(get().searchQuery);
      }
    } catch (e) {
      get().pushCliError("refresh_options_index", e);
    }
  },

  insertOptionSnippet: async (
    item: UnifiedSearchItem,
    targetMode: "active_module" | "new_module",
    scopeOverride?: Scope,
    sudoPassword?: string
  ) => {
    const scope = scopeOverride ?? item.target_scope ?? get().defaultInstallTarget;
    const optionName = item.option_name || item.title;
    const snippet = item.snippet || `${optionName}.enable = true;`;
    const activeMod = get().modules.find((m) => m.id === get().selectedModuleId);
    const modPath = targetMode === "active_module" ? activeMod?.path ?? null : null;
    try {
      const res = await api.insertOptionSnippet(
        targetMode,
        modPath,
        optionName,
        snippet,
        scope,
        sudoPassword
      );
      set((s) => ({
        modules: [...s.modules.filter((m) => m.id !== res.module.id), res.module],
        selectedModuleId: res.module.id,
        editorContent: res.content,
        originalContent: res.content,
        editorDirty: false,
        editorMode: "module",
        dryBuildPassed: false,
        logs: [...s.logs, `[NixDock] Inserted ${optionName} into ${res.module.rel_path}`],
      }));
    } catch (e) {
      const msg = String(e);
      if (msg.includes("SUDO_REQUIRED:") && !sudoPassword) {
        set({
          sudoPromptAction: "write_retry",
          pendingSudoRetry: (pw) =>
            get().insertOptionSnippet(item, targetMode, scopeOverride, pw),
        });
        return;
      }
      get().pushCliError("insert_option_snippet", e);
    }
  },

  addPackageAsModule: async (pkg: SearchResult, scope: Scope, sudoPassword?: string) => {
    try {
      const mod = await api.addPackageModule(pkg.pname, pkg.description, scope, sudoPassword);
      set((s) => ({
        modules: [...s.modules.filter((m) => m.id !== mod.id), mod],
        centerTab: "modules",
        dryBuildPassed: false,
        logs: [...s.logs, `[NixDock] Added ${mod.rel_path} (${scope})`],
      }));
      await get().selectModule(mod.id);
    } catch (e) {
      const msg = String(e);
      if (msg.includes("SUDO_REQUIRED:") && !sudoPassword) {
        set({
          sudoPromptAction: "write_retry",
          pendingSudoRetry: (pw) => get().addPackageAsModule(pkg, scope, pw),
        });
        return;
      }
      get().pushCliError("add_package_module", e);
    }
  },

  searchFlakeHub: async (q: string) => {
    set({ flakeHubQuery: q, flakeHubSearching: true });
    try {
      const results = await api.searchFlakeHub(q);
      set({ flakeHubResults: results, flakeHubSearching: false });
    } catch (e) {
      set({ flakeHubSearching: false });
      get().pushCliError("FlakeHub", e);
    }
  },

  inspectFlakeHub: async (org: string, repo: string) => {
    try {
      const content = await api.inspectFlakeHub(org, repo);
      set({
        editorContent: content,
        originalContent: content,
        editorDirty: false,
        editorMode: "flakehub_inspect",
        pendingFlakeInput: null,
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError(`FlakeHub ${org}/${repo}`, e);
    }
  },

  previewAddFlakeHubInput: async (
    org: string,
    repo: string,
    followsNixpkgs: boolean
  ) => {
    try {
      const preview = await api.previewAddFlakeHubInput(
        org,
        repo,
        followsNixpkgs
      );
      set({
        pendingFlakeInput: preview,
        editorContent: preview.diff_text,
        originalContent: preview.diff_text,
        editorDirty: false,
        editorMode: "flakehub_diff",
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError("Add FlakeHub input", e);
    }
  },

  confirmApplyFlakeInput: async () => {
    const pending = get().pendingFlakeInput;
    if (!pending) return;
    try {
      await api.applyFlakeInput(pending.updated_content);
      set((s) => ({
        pendingFlakeInput: null,
        logs: [
          ...s.logs,
          `[NixDock] Added FlakeHub input '${pending.input_name}' to root flake.nix`,
        ],
      }));
      await get().rescan();
      const flakeMod = get().modules.find((m) => m.rel_path === "flake.nix");
      if (flakeMod) {
        await get().selectModule(flakeMod.id);
      }
    } catch (e) {
      get().pushCliError("Save flake.nix", e);
    }
  },

  cancelPendingFlakeInput: () => {
    set({ pendingFlakeInput: null });
    const sel = get().selectedModuleId;
    if (sel) get().selectModule(sel);
  },

  toggleBatchItem: (item: UnifiedSearchItem) => {
    if (item.cache_status === "missing") return;
    set((s) => {
      const next = { ...s.batchQueue };
      if (next[item.id]) {
        delete next[item.id];
      } else {
        next[item.id] = item;
      }
      return { batchQueue: next };
    });
  },
  clearBatch: () => set({ batchQueue: {}, pendingBatchPreview: null }),
  setBatchLayoutMode: (mode: BatchLayoutMode) => set({ batchLayoutMode: mode }),
  previewBatchInstall: async () => {
    const items = Object.values(get().batchQueue);
    if (items.length === 0) return;
    const activeMod = get().modules.find((m) => m.id === get().selectedModuleId);
    try {
      const preview = await api.previewBatchInstall(
        items,
        get().defaultInstallTarget,
        get().batchLayoutMode,
        activeMod?.path ?? null
      );
      set({
        pendingBatchPreview: preview,
        editorContent: preview.diff_text,
        originalContent: preview.diff_text,
        editorDirty: false,
        editorMode: "batch_diff",
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError("preview_batch_install", e);
    }
  },
  confirmBatchInstall: async () => {
    const preview = get().pendingBatchPreview;
    if (!preview || preview.blocked_reason) return;
    try {
      const count = await api.applyBatchInstall(preview);
      set((s) => ({
        pendingBatchPreview: null,
        batchQueue: {},
        dryBuildPassed: false,
        logs: [...s.logs, `[Batch] Applied ${count} file(s). Snapshot saved for rollback.`],
      }));
      await get().rescan();
      const sel = get().selectedModuleId;
      if (sel) await get().selectModule(sel);
    } catch (e) {
      get().pushCliError("apply_batch_install", e);
    }
  },
  cancelBatchPreview: () => {
    set({ pendingBatchPreview: null });
    const sel = get().selectedModuleId;
    if (sel) get().selectModule(sel);
  },
  rollbackLastBatch: async () => {
    try {
      const msg = await api.rollbackLastBatch();
      set((s) => ({
        dryBuildPassed: false,
        logs: [...s.logs, `[Batch] ${msg}`],
      }));
      await get().rescan();
    } catch (e) {
      get().pushCliError("rollback_last_batch", e);
    }
  },
  setExperimentalEnabled: (enabled: boolean) => {
    try {
      localStorage.setItem(EXPERIMENTAL_KEY, enabled ? "true" : "false");
    } catch {
      // ignore
    }
    set({ experimentalEnabled: enabled });
  },
  previewExperimentalAtomize: async (sourcePath: string) => {
    const outDir = sourcePath.replace(/\/[^/]+$/, "");
    try {
      const preview = await api.previewExperimentalAtomize(sourcePath, outDir);
      set({
        pendingBatchPreview: preview,
        editorContent: preview.diff_text,
        originalContent: preview.diff_text,
        editorDirty: false,
        editorMode: "batch_diff",
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError("snowpiercer", e);
    }
  },
  previewExperimentalMerge: async (sources: string[]) => {
    if (sources.length < 2) {
      get().pushCliError("snowman", "Select at least 2 modules to merge.");
      return;
    }
    const targetPath = sources[0].replace(/\/[^/]+$/, "/merged-bundle.nix");
    try {
      const preview = await api.previewExperimentalMerge(sources, targetPath);
      set({
        pendingBatchPreview: preview,
        editorContent: preview.diff_text,
        originalContent: preview.diff_text,
        editorDirty: false,
        editorMode: "batch_diff",
        jumpToLine: null,
      });
    } catch (e) {
      get().pushCliError("snowman", e);
    }
  },

  setTemplateModalOpen: (open: boolean) => set({ templateModalOpen: open }),
  setRunUriModalOpen: (open: boolean) => set({ runUriModalOpen: open }),
  setAllowUnfree: (allow: boolean) => set({ allowUnfree: allow }),
  setDefaultInstallTarget: (target: Scope) => {
    try {
      localStorage.setItem(DEFAULT_INSTALL_TARGET_KEY, target);
    } catch {
      // ignore
    }
    set({ defaultInstallTarget: target });
  },
  setFlakeAttr: async (attr: string) => {
    const saved = await api.setFlakeAttr(attr);
    const repoPath = get().repoStatus?.path;
    if (repoPath) saveRepoHost(repoPath, saved);
    set({ flakeAttr: saved, dryBuildPassed: false });
  },
  refreshFlakeHosts: async (repoPath: string) => {
    try {
      const hosts = await api.listFlakeHosts(repoPath);
      const savedMap = loadSavedRepoHosts();
      const savedHost = savedMap[repoPath.trim()];
      const cur = get().flakeAttr.trim();
      if (savedHost) {
        await api.setFlakeAttr(savedHost);
        set({ availableHosts: hosts, flakeAttr: savedHost });
      } else if (!cur && hosts.length > 0) {
        const autoHost =
          hosts.length === 1
            ? hosts[0]
            : hosts.includes("nixos")
            ? "nixos"
            : hosts[0];
        await api.setFlakeAttr(autoHost);
        saveRepoHost(repoPath, autoHost);
        set({ availableHosts: hosts, flakeAttr: autoHost });
      } else {
        set({ availableHosts: hosts });
      }
    } catch {
      set({ availableHosts: [] });
    }
  },

  runTemporary: async (flakeRef: string, args: string[] = [], allowUnfreeOverride?: boolean) => {
    const unfree = allowUnfreeOverride ?? get().allowUnfree;
    set({ nixRunActive: true, bottomOpen: true, bottomTab: "log" });
    try {
      const msg = await api.nixRunTemp(flakeRef, args, unfree);
      set((s) => ({
        nixRunActive: false,
        logs: [...s.logs, `[nix run] ${msg}`],
      }));
    } catch (e) {
      set({ nixRunActive: false });
      get().pushCliError(`nix run ${flakeRef}`, e);
    }
  },

  stopTemporaryRun: async () => {
    try {
      await api.stopNixRun();
      set({ nixRunActive: false });
    } catch (e) {
      set({ nixRunActive: false });
      get().pushCliError("stop nix run", e);
    }
  },

  discoverFlakes: async (roots: string[], maxDepth = 4) => {
    set({
      discoveringFlakes: true,
      statusNote: `Scanning ${roots.join(", ")} for flake.nix...`,
    });
    try {
      const res = await api.discoverFlakes(roots, maxDepth);
      set((s) => ({
        discoveringFlakes: false,
        discoveredFlakes: res.flakes,
        errors: res.errors.length > 0 ? [...s.errors, ...res.errors] : s.errors,
        statusNote: res.cancelled
          ? `Scan cancelled (${res.flakes.length} flake(s) found)`
          : res.flakes.length === 0
          ? "No flake.nix files found in selected directory"
          : `Found ${res.flakes.length} flake(s)`,
      }));
    } catch (e) {
      set({ discoveringFlakes: false, statusNote: null });
      get().pushCliError("discover_flakes", e);
    }
  },

  cancelDiscoverFlakes: async () => {
    await api.cancelDiscoverFlakes();
  },

  selectDiscoveredFlake: async (flake: DiscoveredFlake) => {
    await get().openRepoPath(flake.dir_path);
    set({ centerTab: "modules" });
    const flakeMod = get().modules.find((m) => m.rel_path === "flake.nix");
    if (flakeMod) {
      await get().selectModule(flakeMod.id);
    }
  },

  runFlakeCheckForSelected: async () => {
    set({ busy: true, bottomOpen: true, bottomTab: "log" });
    try {
      const msg = await api.runFlakeCheck();
      set((s) => ({ busy: false, logs: [...s.logs, `[NixDock] ${msg}`] }));
    } catch (e) {
      set({ busy: false });
      get().pushCliError("nix flake check", e);
    }
  },

  updateSelectedFlakeLock: async () => {
    const mod = get().modules.find((m) => m.id === get().selectedModuleId);
    if (!mod) return;
    const dir = mod.path.replace(/\/[^/]+$/, "");
    set({ busy: true, bottomOpen: true, bottomTab: "log" });
    try {
      const msg = await api.updateFlakeLock(dir);
      set((s) => ({ busy: false, logs: [...s.logs, `[NixDock] ${msg}`] }));
    } catch (e) {
      set({ busy: false });
      get().pushCliError("nix flake update", e);
    }
  },

  openSelectedDevShell: async () => {
    const mod = get().modules.find((m) => m.id === get().selectedModuleId);
    if (!mod) return;
    const dir = mod.path.replace(/\/[^/]+$/, "");
    try {
      await api.openDevShell(dir);
    } catch (e) {
      get().pushCliError("nix develop", e);
    }
  },

  createFromTemplate: async (req: TemplateRequest, runCheck: boolean) => {
    try {
      const res = await api.createFromTemplate(req);
      set((s) => ({
        templateModalOpen: false,
        modules: [...s.modules.filter((m) => m.id !== res.module.id), res.module],
        errors:
          res.syntax_errors.length > 0
            ? [...s.errors, ...res.syntax_errors]
            : s.errors,
        logs: [
          ...s.logs,
          `[Template] Created ${res.module.rel_path}`,
        ],
      }));
      await get().selectModule(res.module.id);
      if (res.syntax_errors.length > 0) {
        set({ bottomOpen: true, bottomTab: "errors" });
      } else if (runCheck) {
        set({ bottomOpen: true, bottomTab: "log", busy: true });
        try {
          const msg = await api.runFlakeCheck();
          set((s) => ({ busy: false, logs: [...s.logs, `[NixDock] ${msg}`] }));
        } catch (err) {
          set({ busy: false });
          get().pushCliError("nix flake check", err);
        }
      }
    } catch (e) {
      get().pushCliError("Template", e);
    }
  },

  setSudoPromptAction: (action) => set({ sudoPromptAction: action }),
  dismissBuildTerminal: () => set({ buildTerminal: null }),

  runDryBuild: async (sudoPassword?: string) => {
    if (!sudoPassword && get().repoStatus?.path === "/etc/nixos") {
      set({ sudoPromptAction: "dry_build" });
      return;
    }
    set({
      busy: true,
      buildOp: "Dry-Build",
      buildTerminal: null,
      bottomOpen: false,
      bottomTab: "log",
    });
    try {
      const res = await api.runDryBuild(
        get().modules,
        sudoPassword,
        get().flakeAttr || undefined
      );
      set((s) => ({
        busy: false,
        dryBuildPassed: res.success,
        lastDryBuildText: res.summary,
        errors: res.errors,
        diffs: res.diffs,
        bottomTab: res.errors.length > 0 ? "errors" : "log",
        modules: s.modules.map((m) => {
          const err = res.errors.find((e) => e.file === m.rel_path || e.file === m.path);
          if (err) {
            return {
              ...m,
              status: `Error (${err.phase})`,
              last_dry_build: "Failed",
              error_line: err.line,
              error_message: err.message,
            };
          }
          return {
            ...m,
            status: m.enabled ? "OK" : "Disabled",
            last_dry_build: res.success ? "Passed" : m.last_dry_build,
            error_line: null,
            error_message: null,
          };
        }),
      }));
    } catch (e) {
      set({ busy: false });
      get().pushCliError("dry-build", e);
    }
  },

  runBisect: async () => {
    set({ busy: true, bottomOpen: true, bottomTab: "log" });
    try {
      const res = await api.runBisect(get().modules);
      set((s) => ({
        busy: false,
        errors: res.errors,
        bottomTab: res.errors.length > 0 ? "errors" : "log",
        logs: [...s.logs, `[Bisect] ${res.summary} (${res.steps_taken} steps)`],
        modules: s.modules.map((m) => {
          if (res.culprits.includes(m.rel_path)) {
            const err = res.errors.find((e) => e.file === m.rel_path);
            return {
              ...m,
              status: `Error (${err?.phase ?? "Eval"})`,
              last_dry_build: "Failed",
              error_line: err?.line ?? 1,
              error_message: err?.message ?? "Bisect culprit",
            };
          }
          return m;
        }),
      }));
    } catch (e) {
      set({ busy: false });
      get().pushCliError("bisect", e);
    }
  },

  runSwitch: async (sudoPassword?: string) => {
    if (!sudoPassword && get().repoStatus?.path === "/etc/nixos") {
      set({ sudoPromptAction: "switch" });
      return;
    }
    set({
      busy: true,
      buildOp: "Switch",
      buildTerminal: null,
      bottomOpen: false,
      bottomTab: "log",
    });
    try {
      const msg = await api.runSwitch(
        get().modules,
        sudoPassword,
        get().flakeAttr || undefined
      );
      set((s) => ({ busy: false, logs: [...s.logs, `[NixDock] ${msg}`] }));
    } catch (e) {
      set({ busy: false });
      get().pushCliError("switch", e);
    }
  },

  runRollback: async () => {
    set({ busy: true, bottomOpen: true, bottomTab: "log" });
    try {
      const msg = await api.runRollback();
      set((s) => ({ busy: false, logs: [...s.logs, `[NixDock] ${msg}`] }));
    } catch (e) {
      set({ busy: false });
      get().pushCliError("rollback", e);
    }
  },

  goToErrorLine: async (file: string, line: number) => {
    const mod = get().modules.find(
      (m) => m.rel_path === file || m.path === file || m.rel_path.endsWith(file)
    );
    if (mod) {
      await get().selectModule(mod.id);
      set({ jumpToLine: line });
    }
  },
}));
