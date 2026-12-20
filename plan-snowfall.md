# Plan wdrożenia inspiracji ze Snowfall (`snowfallorg`) w Avalaunch / NixDock

> Osobny plan względem wcześniejszego `plan.md` (nie modyfikuje `plan.md`).
> Założenia nadrzędne:
> 1. **100% zachowania obecnego GUI i przepływu frontendu** (układ 3-panelowy, `Toolbar` z `Ctrl+K`, `UnifiedSearchHub`, `CenterTabs`, `EditorPane`, `BuildProgressBar` i `BottomPanel` bez łamania istniejących akcji 1-klikowych).
> 2. **Każda nowa funkcja tworzy parę Primary ↔ Fallback z obecnym kodem** (zero ryzyka regresji i bezpieczne działanie na 4-wątkowym laptopie z wrażliwym `/dev/sda`).
> 3. **Domyślny tryb instalacji wsadowej (checkboxy):** **osobny plik `.nix` na każdą zaznaczoną paczkę/moduł** (`apps/<scope>/<item>.nix`) — ułatwia późniejszy `Find Error (Bisect)`, a tryby *Combined bundle* i *Append to active module* pozostają opcjonalne.

---

## 1. Matryca Primary ↔ Fallback

| Obszar | Rozwiązanie Główne (Primary) | Rozwiązanie Zapasowe (Fallback) | Uzasadnienie |
| :--- | :--- | :--- | :--- |
| **1. Wyszukiwanie paczek i `meta` (`unfree`/`broken`)** *(wzorzec `nix-data` + `nix-data-generator`)* | **Lokalny indeks SQLite FTS5** (`~/.cache/avalaunch/nix_index_<rev>.sqlite`, linkowany do systemowego `pkgs.sqlite` z `flake.nix`) budowany w tle raz na rewizję `flake.lock` | **Obecny `search.rs`**: `pkg_persistent_cache.json` (z odznakami `Fresh` / `LockMismatch` / `Missing`) + `nix search` w `cgroup.rs` (`MemoryMax=2G`, timeout 15s) | Dopóki baza SQLite dla nowego `flake.lock` się nie zbuduje, obecny silnik działa od razu. Gdy SQLite jest gotowe — wyszukiwanie trwa `< 2 ms` i zużywa `0 MB` ewaluatora Nixa. |
| **2. Edycja plików `.nix` i dopisywanie do list** *(wzorzec `nix-editor`)* | **Natywny mutator CST na naszym `rnix 0.12`** (`add_to_array`, `remove_from_array`, `set_attr_value` — np. dopisanie paczki do istniejącego `home.packages = [ ... ]` bez duplikatów) | **Obecny `splice_snippet_with_rnix`** (wklejenie bloku przed końcową `}`) oraz **osobny plik `apps/<scope>/<name>.nix`** | Crate `snowfallorg/nix-editor` ciągnie stare `rnix 0.11` i `clap`, więc portujemy jego 3 operacje na nasze `rnix 0.12`. Nietypowa składnia automatycznie spada do osobnego modułu `.nix` lub obecnego `splice_snippet_with_rnix`. |
| **3. Bezpieczny zapis i przebudowa** *(wzorzec `smm-helper` WriteRebuild)* | **Obecny potok `Parse` → `Dry-Build` → `Changes Diff` → odblokowany `Switch`** wzbogacony o **Snapshot Transakcyjny** | **Automatyczny Rollback Snapshotu** jednym kliknięciem (lub auto-revert przy błędzie zapisu/parsowania) + obecny **`Find Error (Bisect)`** | Zachowujemy bramkowany `Dry-Build` → `Switch`, dodając migawkę wszystkich dotkniętych plików przed operacją, by w razie błędu cofnąć cały wsad naraz. |
| **4. Sprawdzanie obecności w `/nix/store`** *(wzorzec `whats-in-my-store`)* | **Szybki skan lokalnego `/nix/store` + `~/.nix-profile/manifest.json`** w Ruście (`fs::read_dir("/nix/store")` z cache’em in-memory) → badge `In /nix/store (instant run)` | **Obecny fallback `nix run` w `cgroup.rs`** (`MemoryHigh=4G`, `MemoryMax=6G`, `MemorySwapMax=0`) | Skan katalogów w `/nix/store` trwa kilkanaście ms bez budzenia `nix-daemon`. Jeśli paczki nie ma w store lub dopasowanie jest niepewne, zostaje obecna ścieżka w cgroupie. |
| **5. Aktualizacja inputów `flake.nix`** *(wzorzec `thaw`)* | **Tryb SemVer / Selektywny podgląd tagów** dla inputów z wersją (`Update Selected / SemVer`) z podglądem diffu w `EditorPane` | **Obecny `update_flake_lock` (`nix flake update`)** dla inputów gałęziowych (np. `nixos-26.05`) | Większość inputów śledzi gałęzie bez tagów SemVer, więc `nix flake update` zostaje jako fallback/standard. |
| **6. Domyślna konfiguracja ścieżek** *(wzorzec `nix-data` `NixDataConfig`)* | **Obecny auto-skaner + `localStorage` Avalauncha** (`repoStatus`, `#flakeAttr`, `defaultInstallTarget`) | **Odczyt `~/.config/nix-data/config.json` i `/etc/nix-data/config.json`** przy pustym `localStorage` | Kompatybilność z `nix-software-center` / `nixos-conf-editor` bez zmiany obecnego zachowania. |

---

## 2. Analiza dodania checkboxów (Batch Install dla paczek, opcji/configów i flake’ów)

### A. Integracja z obecnym GUI
- W `Modules List` kolumna `State` z checkboxami **zostaje bez zmian** (włączanie/wyłączanie istniejących modułów).
- W `Search & Discovery` (`UnifiedSearchHub.tsx`) oraz w tabeli `FlakeHub` (`CenterTabs.tsx`) dodajemy dyskretny checkbox (`14x14px`) po lewej stronie wiersza.
- Dotychczasowe przyciski po prawej (`Run`, `Add to Flake`, `Insert Snippet`, `Inspect`) **zostają na swoim miejscu**.
- W dropdownie `Ctrl+K` (`Toolbar.tsx`) checkboxy korzystają z tego samego `batchQueue` w `store.ts` (wybory utrzymują się między kolejnymi zapytaniami).
- **Pasek wsadowy `BatchStagingBar`** pojawia się **tylko gdy `batchQueue.length > 0`** nad `BuildProgressBar` (`height: 32px`):
  `Selected: N items (...) | Target: [Auto / Home ▾] | Layout: [Separate .nix per item ▾] | [Preview Diff] [Apply Batch] [Clear]`

### B. Reguły instalacji mieszanej
1. **Deduplikacja `(Package: X, Option: programs.X)`:**
   - Gdy użytkownik zaznaczy jednocześnie `Package: obs-studio` oraz `HM Option: programs.obs-studio`, w podglądzie `Package` jest oznaczony jako *„Zastąpione przez `programs.obs-studio`”* (z opcją ręcznego wymuszenia obu).
2. **Rozdział na 3 koszyki docelowe:**
   - **`flake.nix` (`inputs`):** zewnętrzne flake’i (FlakeHub / GitHub) dopisywane jednym przebiegiem do `inputs = { ... };`.
   - **`System (NixOS)`:** opcje `nixos_option` + paczki z targetem `system`.
   - **`Home Manager`:** opcje `hm_option` + paczki z targetem `home`.
3. **Tryby zapisu wsadu:**
   - **`Separate .nix per item` *(DOMYŚLNY)*:** tworzy osobny `apps/<scope>/<item>.nix` dla każdej zaznaczonej paczki/opcji — najlepsza izolacja pod `Find Error (Bisect)` i łatwe wyłączanie pojedynczych aplikacji checkboxem w `Modules List`.
   - **`Combined bundle module` *(opcjonalny)*:** jeden plik `apps/<scope>/batch-<nazwa>.nix` na użyty scope.
   - **`Append to active/existing module` *(opcjonalny, styl `nix-editor`)*:** dopisuje do istniejącego `home.packages` / `environment.systemPackages` przez mutator CST `rnix 0.12` (fallback: osobny moduł `.nix`).
4. **Jedna atomowa transakcja i jeden `Dry-Build`:**
   - Wspólny podgląd diffu w prawym `EditorPane` (tryb `batch_diff`, wzorzec jak `flakehub_diff`: `Confirm & Apply Batch` / `Cancel`).
   - Każdy nowy/zmieniony plik przechodzi `nix-instantiate --parse` przed zapisem; elementy `cache_status === "missing"` mają zablokowany checkbox.
   - Zbiorcze ostrzeżenie przed zapisem, jeśli wśród zaznaczonych paczek są `meta.unfree` lub `meta.broken`.
   - Po zatwierdzeniu zapisywany jest `TransactionSnapshot` (`Undo Last Batch` jednym kliknięciem) i raz odświeżany jest `generated-imports.nix`.

---

## 3. Fazy wdrożenia

### Faza 1 — Transakcyjny Snapshot + Multi-Select Checkboxy (domyślnie: osobny `.nix` na paczkę) + mutator `rnix 0.12`
1. **Backend (`src-tauri/src/nix_edit.rs` + `src-tauri/src/batch.rs`):**
   - Operacje CST na `rnix 0.12`: `append_packages_to_array`, `upsert_option_attr`, fallback do `splice_snippet_with_rnix` / osobnego modułu.
   - `TransactionSnapshot` (w `AppState` + `.nixdock-last-transaction.json`): `preview_batch_install`, `apply_batch_install`, `rollback_last_batch`.
2. **Frontend (`src/store.ts`, `UnifiedSearchHub.tsx`, `CenterTabs.tsx`, `Toolbar.tsx`, `EditorPane.tsx`):**
   - Stan `batchQueue` + akcje `toggleBatchItem`, `clearBatch`, `previewBatchInstall`, `confirmBatchInstall`, `rollbackLastBatch`.
   - Checkboxy w `UnifiedResultRow` i `FlakeHub`, pasek `BatchStagingBar` (domyślny tryb: `Separate .nix per item`), tryb `batch_diff` w `EditorPane.tsx`.

### Faza 2 — Szybki detektor `/nix/store` i profilu + ostrzeżenia `unfree`/`broken` + dialog niezapisanych zmian
1. **Backend (`src-tauri/src/store_audit.rs`):**
   - Skan nazw w `/nix/store` + odczyt `~/.nix-profile/manifest.json` → prawdziwy badge `In /nix/store`.
2. **Frontend (`EditorPane.tsx` / `store.ts`):**
   - Strażnik `editorDirty` przy przełączaniu pliku oraz `beforeunload` przy zamykaniu okna.

### Faza 3 — Lokalny indeks SQLite FTS5 w tle (Primary) z `search.rs` jako Fallback
1. **`flake.nix` + `Cargo.toml`:** `pkgs.sqlite` + `rusqlite = { version = "0.32", features = ["fts5"] }`.
2. **Backend (`src-tauri/src/sqlite_index.rs`):**
   - Budowa indeksu FTS5 w tle (`cgroup.rs`, `MemoryMax=2G`) z polami `pname`, `version`, `description`, `unfree`, `broken`, `insecure`, `homepage`, `license`.
   - `search::unified_search`: SQLite FTS5 (`< 2 ms`) z automatycznym fallbackiem do `search_nixpkgs_ranked` + `pkg_persistent_cache.json`.

### Faza 4 — Selektywny `Update Input` / SemVer (`thaw`) i fallback `nix-data`
1. Wybór pojedynczego inputu z `flake.lock` + podgląd nowszego tagu SemVer na GitHubie (fallback: `nix flake update <input>`).
2. Odczyt `~/.config/nix-data/config.json` przy pustym `localStorage`.

### Faza 5 — Eksperymentalne sloty rozszerzeń: `flake-merger` (`snowman`) i `flake-atomizer` (`snowpiercer`)
1. **Cel i status (`Experimental`, domyślnie wyłączone):**
   - `flake-merger` (codename: **`snowman`**): łączy wybrane drobne moduły `.nix` w jeden większy moduł zbiorczy.
   - `flake-atomizer` (codename: **`snowpiercer`**): rozbija duży, monolityczny plik `.nix` (np. `configuration.nix`, `home.nix`, duży bundle) na mniejsze tematyczne moduły `.nix`.
   - Bez projektowania teraz docelowego algorytmu AST (poszukamy gotowych narzędzi w sieci) — rezerwujemy czysty interfejs w kodzie i UI, który od razu korzysta z mechanizmów Fazy 1 (`TransactionSnapshot`, podgląd wieloplikowego diffu w `EditorPane`, walidacja `nix-instantiate --parse` i bramka `Dry-Build`).
2. **Miejsce w backendzie Rust (`src-tauri/src/experimental/mod.rs`):**
   - Wspólny trait `ModuleRefactorEngine` + struktura `RefactorPlan` kompatybilna z `BatchPreview` / `TransactionSnapshot` z Fazy 1 (lista plików do utworzenia, zmodyfikowania i wyłączenia w `generated-imports.nix`, nigdy bezpowrotne kasowanie oryginałów bez backupu).
   - Dwa sloty adapterów:
     - `snowman`: `merge_modules(sources, target, opts) -> Result<RefactorPlan, String>`
     - `snowpiercer`: `atomize_module(source, out_dir, opts) -> Result<RefactorPlan, String>`
   - Wsparcie dla podpięcia **zewnętrznego narzędzia CLI** (`RefactorProvider::ExternalCommand` uruchamianego w `cgroup.rs` na katalogu tymczasowym) albo przyszłej biblioteki Rust — gotowe narzędzie znalezione w sieci wepniemy w jedno miejsce bez ruszania Tauri IPC i Reacta.
   - Zarezerwowane komendy Tauri: `preview_experimental_merge` (`snowman`) oraz `preview_experimental_atomize` (`snowpiercer`), zwracające ten sam typ podglądu diffu co instalacja wsadowa z Fazy 1.
3. **Miejsce we frontendzie (ukryte za flagą `Experimental`):**
   - Przełącznik `Tools → Experimental: Snowman & Snowpiercer` (`localStorage`: `avalaunch_experimental_v1`, domyślnie `false`).
   - Działają również na **istniejących flake’ach i modułach już obecnych w systemie / na dysku** (w tym podgląd diffu bez mutowania read-only `/etc/nixos`).
   - **Menu kontekstowe pod prawym przyciskiem myszy na lewym pasku (`Sidebar.tsx`):**
     - `onContextMenu` na każdym module/flake’u w drzewie po lewej stronie pokazuje (gdy flaga `Experimental` jest włączona):
       - **`Atomize (Snowpiercer 🧪)`** — rozbijanie wskazanego modułu lub `flake.nix` na mniejsze moduły (dla plików `Read-only`, np. `/etc/nixos`, generuje bezpieczny podgląd propozycji bez bezpośredniego zapisu).
       - **`Merge (Snowman 🧪)`** — łączenie klikniętego modułu/flake’a z innymi zaznaczonymi modułami.
   - Dodatkowo w `Modules List` / `EditorPane` (te same akcje i komendy `preview_experimental_merge` / `preview_experimental_atomize`):
     - Przy zaznaczeniu ≥ 2 modułów: przycisk **`Merge (Snowman 🧪)`**.
     - Przy pojedynczym dużym module: przycisk **`Atomize (Snowpiercer 🧪)`**.
   - Obie akcje otwierają istniejący prawy `EditorPane` w trybie podglądu diffu (`Confirm` / `Cancel` + `Undo Last Transaction`).

---

## 4. Weryfikacja każdej fazy (bez dotykania `/etc/nixos`)
- Testy jednostkowe Rust (`cargo test --lib`): deduplikacja `obs-studio` + `programs.obs-studio`, tryb domyślny *Separate .nix per item*, dopisywanie do tablicy w `rnix 0.12` z zachowaniem komentarzy `#`, atomowy `apply_batch_install` → `rollback_last_batch`, fallback `SQLite miss → JSON cache / cgroup search`.
- Build frontendu (`tsc && vite build`) + E2E (`cargo test --test e2e_ipc -- --test-threads=1`).
