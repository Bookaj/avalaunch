import React, { useEffect, useRef } from "react";
import Editor, { OnMount } from "@monaco-editor/react";
import type * as Monaco from "monaco-editor";
import { Save, Undo2, Wand2, ExternalLink } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";

export const EditorPane: React.FC<{ width?: number }> = ({ width = 480 }) => {
  const {
    darkMode,
    modules,
    selectedModuleId,
    editorContent,
    editorDirty,
    editorMode,
    jumpToLine,
    setEditorContent,
    saveEditor,
    discardEditor,
    formatEditor,
    viewGeneratedImports,
    viewGitDiffInEditor,
    selectModule,
    pendingFlakeInput,
    confirmApplyFlakeInput,
    cancelPendingFlakeInput,
    pendingBatchPreview,
    confirmBatchInstall,
    cancelBatchPreview,
    rollbackLastBatch,
    tools,
  } = useNixDockStore();

  const editorRef = useRef<Monaco.editor.IStandaloneCodeEditor | null>(null);
  const monacoRef = useRef<typeof Monaco | null>(null);

  const selectedMod = modules.find((m) => m.id === selectedModuleId);

  const handleMount: OnMount = (editor, monaco) => {
    editorRef.current = editor;
    monacoRef.current = monaco;

    if (!monaco.languages.getLanguages().some((l) => l.id === "nix")) {
      monaco.languages.register({ id: "nix" });
      monaco.languages.setMonarchTokensProvider("nix", {
        keywords: [
          "let",
          "in",
          "with",
          "rec",
          "inherit",
          "if",
          "then",
          "else",
          "assert",
          "import",
          "or",
          "true",
          "false",
          "null",
        ],
        tokenizer: {
          root: [
            [/#.*$/, "comment"],
            [/\/\*/, "comment", "@comment"],
            [
              /[a-zA-Z_][\w'-]*/,
              {
                cases: {
                  "@keywords": "keyword",
                  "@default": "identifier",
                },
              },
            ],
            [/"([^"\\]|\\.)*$/, "string.invalid"],
            [/"/, "string", "@string"],
            [/\.\.?\/[^\s;)}\]]+/, "string.link"],
            [/\d+/, "number"],
          ],
          comment: [
            [/[^/*]+/, "comment"],
            [/\*\//, "comment", "@pop"],
            [/[/*]/, "comment"],
          ],
          string: [
            [/[^\\"$]+/, "string"],
            [/\$\{/, "delimiter.bracket", "@interp"],
            [/\\./, "string.escape"],
            [/"/, "string", "@pop"],
          ],
          interp: [
            [/[^}]+/, "identifier"],
            [/\}/, "delimiter.bracket", "@pop"],
          ],
        },
      });
    }
  };

  useEffect(() => {
    if (jumpToLine && editorRef.current) {
      editorRef.current.revealLineInCenter(jumpToLine);
      editorRef.current.setPosition({ lineNumber: jumpToLine, column: 1 });
      editorRef.current.focus();
    }
  }, [jumpToLine, selectedModuleId]);

  const titlePath =
    editorMode === "generated"
      ? "generated-imports.nix (read-only)"
      : editorMode === "git"
      ? "git diff (read-only)"
      : editorMode === "flakehub_inspect"
      ? "FlakeHub README / Metadata (read-only)"
      : editorMode === "flakehub_diff"
      ? `Confirm flake.nix input: ${pendingFlakeInput?.input_name || ""}`
      : editorMode === "batch_diff"
      ? `Batch Preview (${pendingBatchPreview?.files.length || 0} file(s))`
      : selectedMod?.rel_path || "No file selected";

  const lineCount = editorContent.split("\n").length;

  return (
    <div
      style={{ width }}
      className="shrink-0 flex flex-col bg-white dark:bg-[#1e1e1e] overflow-hidden"
    >
      {/* Header */}
      <div className="h-9 bg-[#f3f3f3] dark:bg-[#252526] border-b border-gray-300 dark:border-neutral-700 px-2.5 flex items-center justify-between gap-2 select-none">
        <div className="text-xs font-medium truncate flex items-center gap-1.5">
          <span className="truncate">Code Editor &amp; Preview — {titlePath}</span>
          {selectedMod && !selectedMod.writable && editorMode === "module" && (
            <span className="px-1.5 py-0.2 rounded-[4px] bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300 text-[10px] shrink-0">
              Read-only
            </span>
          )}
          {editorDirty && (
            <span className="w-2 h-2 rounded-full bg-[#0067c0] shrink-0" title="Unsaved changes" />
          )}
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button
            onClick={saveEditor}
            disabled={!editorDirty || editorMode !== "module"}
            className="h-6 px-2 rounded-[4px] bg-[#0067c0] hover:bg-[#005a9e] text-white text-[11px] font-medium flex items-center gap-1 disabled:opacity-40"
          >
            <Save className="w-3 h-3" />
            Save
          </button>
          <button
            onClick={discardEditor}
            disabled={!editorDirty || editorMode !== "module"}
            className="h-6 px-2 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px] flex items-center gap-1 disabled:opacity-40"
          >
            <Undo2 className="w-3 h-3" />
            Discard
          </button>
          <button
            onClick={formatEditor}
            disabled={editorMode !== "module"}
            className="h-6 px-2 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px] flex items-center gap-1 disabled:opacity-40"
            title="Format with nixfmt / nixpkgs-fmt"
          >
            <Wand2 className="w-3 h-3" />
            Format
          </button>
          <button
            onClick={() =>
              selectedMod && api.launchExternalTool("code", selectedMod.path)
            }
            disabled={!tools?.vscode || !selectedMod}
            className="h-6 px-1.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700 text-[11px] disabled:opacity-40"
            title="Open in VS Code"
          >
            <ExternalLink className="w-3 h-3" />
          </button>
        </div>
      </div>

      {/* Mode Switcher */}
      <div className="h-7 bg-[#fafafa] dark:bg-[#202020] border-b border-gray-200 dark:border-neutral-800 px-2 flex items-center justify-between gap-2 text-[11px] select-none">
        <div className="flex items-center gap-2">
          <button
            onClick={() => selectedModuleId && selectModule(selectedModuleId)}
            className={`px-2 py-0.5 rounded-[4px] ${
              editorMode === "module"
                ? "bg-[#0067c0]/15 text-[#0067c0] dark:text-blue-300 font-medium"
                : "text-gray-600 dark:text-neutral-400"
            }`}
          >
            Module
          </button>
          <button
            onClick={viewGeneratedImports}
            className={`px-2 py-0.5 rounded-[4px] ${
              editorMode === "generated"
                ? "bg-[#0067c0]/15 text-[#0067c0] dark:text-blue-300 font-medium"
                : "text-gray-600 dark:text-neutral-400"
            }`}
          >
            generated-imports.nix
          </button>
          <button
            onClick={viewGitDiffInEditor}
            className={`px-2 py-0.5 rounded-[4px] ${
              editorMode === "git"
                ? "bg-[#0067c0]/15 text-[#0067c0] dark:text-blue-300 font-medium"
                : "text-gray-600 dark:text-neutral-400"
            }`}
          >
            git diff
          </button>
        </div>

        {editorMode === "flakehub_diff" && pendingFlakeInput && (
          <div className="flex items-center gap-1.5">
            <button
              onClick={confirmApplyFlakeInput}
              className="px-2 py-0.5 rounded-[4px] bg-emerald-600 hover:bg-emerald-700 text-white font-medium"
            >
              Confirm &amp; Save flake.nix
            </button>
            <button
              onClick={cancelPendingFlakeInput}
              className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700"
            >
              Cancel
            </button>
          </div>
        )}

        {editorMode === "batch_diff" && pendingBatchPreview && (
          <div className="flex items-center gap-1.5">
            <button
              disabled={Boolean(pendingBatchPreview.blocked_reason)}
              title={pendingBatchPreview.blocked_reason || "Apply planned batch changes"}
              onClick={confirmBatchInstall}
              className="px-2 py-0.5 rounded-[4px] bg-emerald-600 hover:bg-emerald-700 text-white font-medium disabled:opacity-40 disabled:cursor-not-allowed"
            >
              Confirm &amp; Apply Batch
            </button>
            <button
              onClick={rollbackLastBatch}
              className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700"
            >
              Undo Last Batch
            </button>
            <button
              onClick={cancelBatchPreview}
              className="px-2 py-0.5 rounded-[4px] border border-gray-300 dark:border-neutral-600 hover:bg-gray-200 dark:hover:bg-neutral-700"
            >
              Cancel
            </button>
          </div>
        )}
      </div>

      {/* Monaco Editor */}
      <div className="flex-1 min-h-0">
        <Editor
          height="100%"
          language={
            editorMode === "git" || editorMode === "flakehub_diff" || editorMode === "batch_diff"
              ? "diff"
              : editorMode === "flakehub_inspect"
              ? "markdown"
              : "nix"
          }
          theme={darkMode ? "vs-dark" : "vs"}
          value={editorContent}
          onChange={(v) => setEditorContent(v ?? "")}
          onMount={handleMount}
          options={{
            readOnly: editorMode !== "module" || (selectedMod ? !selectedMod.writable : false),
            minimap: { enabled: false },
            fontSize: 12,
            lineNumbers: "on",
            scrollBeyondLastLine: false,
            automaticLayout: true,
            tabSize: 2,
          }}
        />
      </div>

      {/* Compact Footer */}
      <div className="h-6 bg-[#f3f3f3] dark:bg-[#252526] border-t border-gray-300 dark:border-neutral-700 px-3 flex items-center justify-between text-[11px] text-gray-600 dark:text-neutral-400 select-none">
        <span>
          Changes: {editorDirty ? "Unsaved (modified)" : "Saved"}
        </span>
        <div className="flex items-center gap-3">
          <span>Lines: {lineCount}</span>
          <span>Syntax: {editorMode === "git" ? "Diff" : "Nix"}</span>
        </div>
      </div>
    </div>
  );
};
