# Unified Search, Ranking & NixOS / Home Manager Options Plan (`NixDock` / `Avalaunch`)

## 1. Confirmed Root Causes (Verified Against Codebase & Live Nix CLI)

### A. Why `"obs studio"` Hid `obs-studio` and Returned Only Plugins
1. **Single-argument literal-space regex in `nix search` (`src-tauri/src/nixcli.rs:185-203`):**
   - `search_nixpkgs` runs `nix search nixpkgs "obs studio" --json`, passing `query.trim()` as **one** regex argument containing a literal space.
   - In `nixpkgs`, the root package attribute is `legacyPackages.x86_64-linux.obs-studio` (hyphenated) and its `meta.description` is `"Free and open source software for video recording and live streaming"` (which does **not** contain the literal substring `"obs studio"`).
   - Meanwhile, `obs-cmd` and 50+ derivations under `obs-studio-plugins.*` contain `"OBS Studio"` (with a space) in their descriptions, so `nix search` drops `obs-studio` completely and returns only plugins.
2. **Pre-ranking alphabetical truncation (`src-tauri/src/nixcli.rs:218-238`):**
   - Even when tokenized (`nix search nixpkgs obs studio --json`), `serde_json::Value` iterates keys lexicographically (`foxglove-studio`, `obs-cmd`, `obs-studio`, then `obs-studio-plugins.*`), and `obj.iter().take(50)` truncates **before** any relevance scoring or nested-plugin penalty.
3. **Unlocked global `"nixpkgs"` ref & missing metadata:**
   - `search_nixpkgs` always queries `"nixpkgs"` from `/tmp` instead of resolving the active repo's locked `nixpkgs` node from `flake.lock`, and drops unfree/cache hints.

### B. Why Home Manager & NixOS Module Options Are Missing
- Home Manager is not a package channel; it is a modular options hierarchy (`programs.obs-studio.*`, `services.*`, `home.packages`, `xdg.configFile`), parallel to NixOS module options (`programs.obs-studio.*`, `services.*`).
- NixDock currently has no option indexer or snippet generator — `add_package_module` (`src-tauri/src/lib.rs:135-235`) only wraps raw package names into `home.packages` / `environment.systemPackages`.
- **Verified live on this host:** Evaluating `nixosConfigurations.laptop.options` and `options.home-manager.users.type.nestedTypes.elemType.getSubOptions []` on `/home/komputer/Projects/nixos-homelab` with `builtins.tryEval` extracts **1,613 NixOS options** and **629 Home Manager options** (including `programs.obs-studio` with `subOptions = ["enable", "finalPackage", "package", "plugins"]` on HM and `["enable", "enableVirtualCamera", "finalPackage", "package", "plugins"]` on NixOS) in < 10s cold, and < 1 ms once cached per `flake.lock` hash.

### C. Why Search & Discovery UX Is Fragmented
- **Two separate search states & inputs:**
  - Top bar (`src/components/Toolbar.tsx:136-235`) binds to `searchQuery` / `searchResults` (`nix search` only, 8-row dropdown, no scope pills).
  - `FlakeHub` tab (`src/components/CenterTabs.tsx:547-575`) has a **second, independent** `flakeHubQuery` input and `Search FlakeHub` button.
  - `Package Search` tab (`src/components/CenterTabs.tsx:457-545`) has no filter controls and only echoes `searchResults`.
- **Scattered discovery tabs + pagination bug:**
  - `Package Search`, `FlakeHub`, `Discovered Flakes`, and `Launchers` sit as four separate tabs instead of a unified discovery engine with scope filters.
  - `src/components/CenterTabs.tsx` also has an accidental 5x duplication of the FlakeHub pagination footer across `discovered`, `search`, `flakehub`, `launchers`, and `diff` tabs (lines 421, 515, 678, 824, 892).

---

## 2. Target Backend Architecture (Rust / Tauri)

### 2.1 Unified Data Model (`src-tauri/src/models.rs` & `src/types.ts`)
Add unified search types (preserving existing structs so existing modals/tests stay clean):
- `SearchScope`: `"all" | "packages" | "hm_options" | "nixos_options" | "flakes"`
- `UnifiedResultKind`: `"package" | "hm_option" | "nixos_option" | "flake" | "snippet"`
- `UnifiedSearchItem`:
  - `id: String`
  - `kind: String` (`"package" | "hm_option" | "nixos_option" | "flake" | "snippet"`)
  - `title: String` (e.g. `"obs-studio"`, `"programs.obs-studio"`, `"jacopone/antigravity-nix"`)
  - `subtitle: String` (attr path, option namespace, `flake.lock` rev, or local path)
  - `version: Option<String>`
  - `description: String`
  - `score: i32`
  - `source: String` (`"flake.lock nixpkgs"` | `"nixpkgs"` | `"flake-eval"` | `"builtin-fallback"` | `"local-module"` | `"flake.lock"` | `"discovered-flake"` | `"FlakeHub"` | `"launcher"`)
  - `unfree_hint: bool`
  - `cached_hint: bool`
  - `flake_ref: Option<String>` (for `Run`, `Check`, `Inspect`, `Add to Flake`)
  - `option_name: Option<String>`
  - `sub_options: Vec<String>`
  - `snippet: Option<String>` (ready-to-insert Nix block)
  - `target_scope: Option<Scope>` (`system` | `home`)
  - `module_id: Option<String>`
  - `dir_path: Option<String>`
  - `launcher_id: Option<String>`
- `UnifiedScopeCounts`: `{ all: usize, packages: usize, hm_options: usize, nixos_options: usize, flakes: usize }`
- `UnifiedSearchResponse`:
  - `query: String`
  - `normalized_slug: String`
  - `items: Vec<UnifiedSearchItem>`
  - `counts: UnifiedScopeCounts`
  - `options_source: String`
  - `warnings: Vec<String>`

### 2.2 Query Normalization, Locked `nixpkgs` Resolution & Ranking (`src-tauri/src/search.rs`)
1. **`normalize_search_query(raw: &str) -> NormalizedQuery`:**
   - Lowercase & trim; split on whitespace, `-`, `_`, `/` into `tokens: Vec<String>` (`"obs studio"` → `["obs", "studio"]`).
   - Compute `hyphen_slug = tokens.join("-")` (`"obs-studio"`) and `option_leaf` (stripping leading `programs.` / `services.` when matching packages/options cross-scope).
2. **Active `flake.lock` `nixpkgs` resolver (`resolve_locked_nixpkgs_ref(repo_path: &str) -> (String, bool)`):**
   - Parse `<repo_path>/flake.lock` → follow `nodes.root.inputs.nixpkgs` → `nodes.<id>.locked`.
   - Emit `github:<owner>/<repo>/<rev>` (or `path:<path>`), returning `("nixpkgs", false)` only if no valid `flake.lock` exists.
   - Cache `nix search` outputs in memory + `~/.cache/avalaunch/pkg_search_cache.json` keyed by `(nixpkgs_ref, tokens.join(" "))` with 30-min TTL.
3. **Tokenized `nix search` execution:**
   - Run `nix --extra-experimental-features "nix-command flakes" search <nixpkgs_ref> <tok1> <tok2> ... --json` in `/tmp` with clean env.
   - Parse **all** JSON entries before ranking/truncating (update `nixcli::search_nixpkgs` to use this same normalized/ranked engine too so `RunUriModal` and existing callers benefit automatically).
4. **Deterministic Relevance Scorer (`score_candidate`):**
   - `+1000`: Exact top-level root package (`pname.eq_ignore_ascii_case(&hyphen_slug)` at 3-segment `legacyPackages.<sys>.<attr>`, e.g. `obs-studio`).
   - `+930`: Exact `programs.<hyphen_slug>` or `services.<hyphen_slug>` HM / NixOS option match (`programs.obs-studio`).
   - `+880`: Ready-to-insert declarative `Snippet` action card when an exact `programs.<hyphen_slug>` option exists.
   - `+720`: Exact `pname` match or top-level prefix `pname.starts_with(&format!("{}-", hyphen_slug))`.
   - `+450`: All query tokens match `pname` / option leaf / flake repo name.
   - `+150`: All query tokens match `description`.
   - **`-400` nested plugin/sub-package penalty:** `attr_path` has > 3 dot segments (`legacyPackages.x86_64-linux.obs-studio-plugins.*`, `vimPlugins.*`, `python3Packages.*`) or contains `-plugins.` unless `"plugin"` / `"plugins"` is in `tokens` or the leaf attribute itself equals `hyphen_slug`.
   - Tie-breaker: fewer `attr_path` segments → shorter `title` → alphabetical.

### 2.3 Local NixOS & Home Manager Options Indexer (`src-tauri/src/options_index.rs`)
1. **Cache Keyed by `flake.lock` Fingerprint:**
   - Hash `(repo_path, flake_attr, flake.lock mtime/size)` → `~/.cache/avalaunch/options_index_<hash>.json` + in-memory `OnceLock<Mutex<...>>`.
2. **Verified `builtins.tryEval` Nix Expression (15s timeout guard):**
   - **Tier 1 (Active Flake `nixosConfigurations.<host>.options`):**
     ```nix
     opts:
     let
       extract = prefix: set:
         builtins.concatLists (map (k:
           let
             v = set.${k};
             full = "${prefix}.${k}";
             hasEnable = builtins.isAttrs v && (v ? enable);
             descTry = if hasEnable
               then builtins.tryEval (v.enable.description or "")
               else builtins.tryEval (v.description or "");
             desc = if descTry.success && builtins.isString descTry.value then descTry.value else "";
             subKeys = if builtins.isAttrs v
               then builtins.filter (sk: sk != "_module" && !(builtins.elem sk ["functor" "type"])) (builtins.attrNames v)
               else [];
           in
             if (v._type or "") == "option" || hasEnable then
               [{ name = full; inherit hasEnable desc; subOptions = builtins.filter (sk: (v.${sk}._type or "") == "option") subKeys; }]
             else []
         ) (builtins.attrNames set));
     ```
     - Extracts NixOS options across `programs`, `services`, `virtualisation`, `hardware`, `security`, `networking`, `environment`, `xdg`, `fonts`.
     - If `opts ? home-manager`, also extracts `hmRoot = opts.home-manager.users.type.nestedTypes.elemType.getSubOptions []` across `programs`, `services`, `home`, `xdg`, `wayland`, `gtk`, `qt`.
   - **Tier 2 (`homeConfigurations.<user>.options` / Discovered Flake HM Fallback):**
     - Supports standalone HM flakes (`#homeConfigurations.<user>.options`) and falls back to any discovered local flake with a cached HM index or locked `nixpkgs` `nixos/lib/eval-config.nix` when viewing `/etc/nixos` without HM inputs.
   - **Tier 3 (Instant Built-In Curated Fallback):**
     - ~60 common NixOS & HM options (`programs.obs-studio`, `programs.git`, `programs.neovim`, `programs.zsh`, `programs.tmux`, `programs.firefox`, `programs.direnv`, `programs.starship`, `home.packages`, `home.file`, `home.sessionVariables`, `xdg.configFile`, `virtualisation.docker`, `services.tailscale`, `services.openssh`, etc.) tagged `source: "builtin-fallback"` while cold eval runs or when offline without HM inputs.
3. **Deterministic Snippet Generator & `rnix` CST Inserter:**
   - Generates clean Nix blocks from `(option_name, has_enable, sub_options)`:
     ```nix
     programs.obs-studio = {
       enable = true;
       # Available sub-options: finalPackage, package, plugins
     };
     ```
   - Command `insert_option_snippet(target_mode, module_path, option_name, snippet, scope)`:
     - **`"active_module"`:** Parses existing writable `.nix` file with `rnix::Root::parse`, locates the module body's closing `}` (supporting `{ config, pkgs, ... }: { ... }` and `{ ... }`), splices the indented snippet before `}` **preserving every `#` comment verbatim**, verifies syntax with `nix-instantiate --parse` on a temp buffer before returning/writing, and loads it into `EditorPane`.
     - **`"new_module"`:** Creates `apps/home/<slug>.nix` or `apps/system/<slug>.nix` in the active writable repo, validates with `nix-instantiate --parse`, updates `generated-imports.nix`, selects it in `EditorPane`, and marks ready for `Dry-Build`.
     - **Read-only guard (`/etc/nixos`):** Loads snippet preview in `EditorPane` with read-only notice + copyable snippet instead of failing silently.

### 2.4 Flakes / Repo / Launchers Scope Inside `unified_search`
- **`flake.lock` Inputs:** Parse `<repo>/flake.lock` `nodes` in < 1 ms and emit `Flake` items (`source: "flake.lock"`, e.g. `antigravity-nix — github:jacopone/antigravity-nix @ 687e190`).
- **Local `.nix` Modules & Discovered Flakes:** Match `modules` and `discoveredFlakes` against query tokens.
- **FlakeHub:** Query `flakehub::search_flakehub` (using existing 15-min disk cache + offline fallback).
- **Launchers & Snippets:** Match `launcher::list_launch_profiles` + emit synthesized `Snippet` quick-action cards for matching options.
- **Tauri Commands Added in `src-tauri/src/lib.rs`:**
  - `unified_search(query: String, modules: Vec<NixModule>, discovered_flakes: Vec<DiscoveredFlake>) -> Result<UnifiedSearchResponse, String>`
  - `refresh_options_index() -> Result<String, String>`
  - `insert_option_snippet(target_mode: String, module_path: Option<String>, option_name: String, snippet: String, scope: Scope) -> Result<TemplateResult, String>`

---

## 3. Target Frontend Architecture (React / TypeScript / Zustand)

### 3.1 Single Shared Search State (`src/store.ts`)
- Consolidate search state into **one** store slice shared by `Toolbar.tsx`, `CenterTabs.tsx`, and `Sidebar.tsx`:
  - `searchQuery: string` (remove separate `flakeHubQuery` divergence!)
  - `searchScope: SearchScope` (`"all" | "packages" | "hm_options" | "nixos_options" | "flakes"`)
  - `unifiedResults: UnifiedSearchItem[]`
  - `scopeCounts: UnifiedScopeCounts`
  - `optionsSource: string`
  - `searching: boolean`
  - `searchPage: number`
  - Actions: `setSearchQuery`, `setSearchScope`, `runUnifiedSearch` (debounced 250 ms with monotonic request counter to drop stale responses), `refreshOptionsIndex`, `insertOptionSnippet`.
- Update `CenterTab` union to `"modules" | "search" | "diff"` (mapping legacy `"discovered" | "flakehub" | "launchers"` transitions cleanly into `"search"` with the corresponding sub-filter/view selected so zero links break).

### 3.2 Unified UI Components (`src/components/UnifiedSearchHub.tsx`, `Toolbar.tsx`, `CenterTabs.tsx`, `Sidebar.tsx`)
1. **`<SearchScopePills />` (rendered identically in both Top Bar Popover & Center Hub):**
   - Filter chips: `All (N)` | `Packages (N)` | `HM Options (N)` | `NixOS Options (N)` | `Flakes (N)`
   - Clicking any chip updates `store.searchScope` instantaneously across both surfaces.
2. **`<UnifiedResultCard />`:**
   - Color-coded scope badges: `Package`, `HM Option`, `NixOS Option`, `Flake` (`local` / `flake.lock` / `FlakeHub`), `Snippet`, `Launcher`.
   - Metadata chips: version, `unfree` hint, `cached` / `flake.lock` badge, and option `subOptions` preview (`enable`, `plugins`, `enableVirtualCamera`).
   - Direct actions per kind:
     - `HM Option` / `NixOS Option` / `Snippet`: **`Insert Snippet`** (into open module or new `.nix` module) + **`Preview`** + **`Dry-Build`**.
     - `Package`: **`Add to Flake`** (with smart `Home` / `System` target selector), **`Run (Temporary)`**, plus quick **`Use programs.<name>`** button when a matching option exists.
     - `Flake`: **`Open`**, **`Check`**, **`Inspect`**, **`Add to Root flake.nix`** (`follows nixpkgs`), **`Run (Temporary)`**, **`Open DevShell`**.
     - `Launcher`: **`Run`**, **`Clear Cache`**, **`Add/Remove System Menu Shortcut`**, **`Delete`**.
3. **Top Search Bar (`src/components/Toolbar.tsx`):**
   - Bound directly to `store.searchQuery`, `store.searchScope`, and filtered `store.unifiedResults`.
   - Dropdown renders `<SearchScopePills compact />` + top 8 ranked unified items + `"Open full Search & Discovery view (Enter)"`.
4. **Center `Search & Discovery` Hub (`src/components/CenterTabs.tsx` & `UnifiedSearchHub.tsx`):**
   - Center tabs: **`Modules List (N)`** | **`Search & Discovery (N)`** | **`Changes Diff (N)`**.
   - Hub header mirrors `store.searchQuery` 1:1 + `<SearchScopePills />` + options index badge (`Options: flake-eval` / `Re-index`) + `follows nixpkgs` toggle + `Scan for Flakes` button.
   - When `searchQuery` is empty, displays clean tabbed/collapsible discovery sections for **Pinned Launchers**, **Discovered Local Flakes**, and **Browse FlakeHub** so every existing capability remains one click away.
   - Single clean 50-per-page `Prev / Next` pagination footer (and remove the 4 accidental duplicated FlakeHub pagination blocks in `CenterTabs.tsx`).
   - Docked `BuildProgressBar.tsx` and `BottomPanel.tsx` (`Errors`, `Dry-Build / Run Log`, `Git Diff`, `Shell`) remain completely intact.

---

## 4. Verification & Testing Checklist (For Execution Turn)

1. **Safe Baseline Check:**
   - Verify `nix search` on active `flake.lock` for `obs-studio`, and test inserting `programs.obs-studio = { enable = true; };` into a disposable temp copy of a module followed by `nix-instantiate --parse` and dry-eval / `Dry-Build` (never mutating `/etc/nixos` or uncommitted user files).
2. **Rust Unit Tests (`cargo test --lib`):**
   - `search::tests::normalizes_obs_studio_query`: `"obs studio"` → tokens `["obs", "studio"]`, slug `"obs-studio"`.
   - `search::tests::ranks_obs_studio_above_plugins`: verifies `obs-studio` (`Package`) and `programs.obs-studio` (`HM Option` / `NixOS Option`) rank at the top above `obs-cmd`, `foxglove-studio`, and all `obs-studio-plugins.*`.
   - `options_index::tests::cst_inserts_snippet_preserving_comments`: verifies `rnix` CST insertion into a commented `.nix` module preserves all `#` comments verbatim and passes `nix-instantiate --parse`.
   - `search::tests::resolves_locked_nixpkgs_and_flake_lock_inputs`: verifies `flake.lock` parsing.
3. **Real CLI E2E Integration Test (`src-tauri/tests/e2e_ipc.rs` & `./tests/e2e/run_e2e.sh`):**
   - `e2e_unified_search_obs_studio_and_options`: invokes `search::unified_search("obs studio", ...)` against the real host Nix CLI + `/home/komputer/Projects/nixos-homelab`, asserting:
     - First package result is `obs-studio` (ahead of every `obs-studio-plugins.*`).
     - Both `hm_option` and `nixos_option` results include `programs.obs-studio` with valid Nix snippets passing `nix-instantiate --parse`.
4. **Frontend Typecheck, Build & UI Parity Verification:**
   - `nix develop --offline -c npm run build` (`tsc && vite build` exits `0`).
   - Verify in live app / automated store+component check that focusing the top search bar (`Ctrl+K`) and opening `Search & Discovery` show the **exact same `searchQuery`, active `searchScope` pill, counts, and result items**.