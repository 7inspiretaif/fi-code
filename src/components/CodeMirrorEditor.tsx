import { useEffect, useRef } from "react";
import { EditorState, Compartment } from "@codemirror/state";
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
} from "@codemirror/view";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from "@codemirror/commands";
import {
  bracketMatching,
  HighlightStyle,
  syntaxHighlighting,
} from "@codemirror/language";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { linter, lintGutter, type Diagnostic } from "@codemirror/lint";
import { tags } from "@lezer/highlight";
import { rust } from "@codemirror/lang-rust";
import { javascript } from "@codemirror/lang-javascript";
import { python } from "@codemirror/lang-python";
import { json } from "@codemirror/lang-json";
import { css } from "@codemirror/lang-css";
import { html } from "@codemirror/lang-html";
import { markdown } from "@codemirror/lang-markdown";

export interface EditorDiagnostic {
  line: number;
  column?: number;
  severity: "error" | "warning" | "info";
  message: string;
}

const darkEditorTheme = EditorView.theme(
  {
    "&": {
      color: "#ededed",
      backgroundColor: "#0f0f10",
      fontSize: "12.5px",
      fontFamily:
        '"JetBrains Mono", "Cascadia Code", "Fira Code", Consolas, monospace',
      height: "100%",
    },
    ".cm-content": {
      caretColor: "#5e97f6",
      padding: "10px 0",
    },
    ".cm-cursor, .cm-dropCursor": {
      borderLeftColor: "#5e97f6",
      borderLeftWidth: "2px",
    },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      {
        backgroundColor: "rgba(94, 151, 246, 0.28)",
      },
    ".cm-activeLine": {
      backgroundColor: "rgba(255, 255, 255, 0.03)",
    },
    ".cm-gutters": {
      backgroundColor: "#0f0f10",
      color: "#6b7078",
      borderRight: "1px solid rgba(237, 237, 237, 0.08)",
      paddingRight: "6px",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "rgba(255, 255, 255, 0.04)",
      color: "#ededed",
    },
    ".cm-scroller": {
      overflow: "auto",
      lineHeight: "1.6",
    },
    ".cm-panels": {
      backgroundColor: "#141415",
      color: "#ededed",
      borderBottom: "1px solid rgba(237, 237, 237, 0.08)",
    },
    ".cm-textfield": {
      backgroundColor: "#0f0f10",
      border: "1px solid rgba(237, 237, 237, 0.14)",
      color: "#ededed",
      borderRadius: "4px",
    },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "#232325",
      border: "1px solid rgba(237, 237, 237, 0.14)",
      color: "#ededed",
      borderRadius: "4px",
    },
    ".cm-tooltip": {
      backgroundColor: "#19191b",
      border: "1px solid rgba(237, 237, 237, 0.14)",
      color: "#ededed",
    },
  },
  { dark: true }
);

const lightEditorTheme = EditorView.theme(
  {
    "&": {
      color: "#171717",
      backgroundColor: "#ffffff",
      fontSize: "12.5px",
      fontFamily:
        '"JetBrains Mono", "Cascadia Code", "Fira Code", Consolas, monospace',
      height: "100%",
    },
    ".cm-content": {
      caretColor: "#2563eb",
      padding: "10px 0",
    },
    ".cm-cursor, .cm-dropCursor": {
      borderLeftColor: "#2563eb",
      borderLeftWidth: "2px",
    },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      {
        backgroundColor: "rgba(37, 99, 235, 0.18)",
      },
    ".cm-activeLine": {
      backgroundColor: "rgba(23, 23, 23, 0.03)",
    },
    ".cm-gutters": {
      backgroundColor: "#f7f7f8",
      color: "#737373",
      borderRight: "1px solid rgba(23, 23, 23, 0.09)",
      paddingRight: "6px",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "rgba(23, 23, 23, 0.04)",
      color: "#171717",
    },
    ".cm-scroller": {
      overflow: "auto",
      lineHeight: "1.6",
    },
    ".cm-panels": {
      backgroundColor: "#f4f4f5",
      color: "#171717",
      borderBottom: "1px solid rgba(23, 23, 23, 0.09)",
    },
    ".cm-textfield": {
      backgroundColor: "#ffffff",
      border: "1px solid rgba(23, 23, 23, 0.16)",
      color: "#171717",
      borderRadius: "4px",
    },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "#ececef",
      border: "1px solid rgba(23, 23, 23, 0.16)",
      color: "#171717",
      borderRadius: "4px",
    },
    ".cm-tooltip": {
      backgroundColor: "#ffffff",
      border: "1px solid rgba(23, 23, 23, 0.14)",
      color: "#171717",
    },
  },
  { dark: false }
);

const darkHighlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.controlKeyword, tags.operatorKeyword], color: "#c678dd" },
  { tag: [tags.string, tags.special(tags.string)], color: "#98c379" },
  { tag: [tags.number, tags.bool, tags.null], color: "#d19a66" },
  { tag: [tags.function(tags.variableName), tags.labelName], color: "#61afef" },
  { tag: [tags.typeName, tags.className, tags.namespace], color: "#e5c07b" },
  { tag: [tags.comment], color: "#6c727f", fontStyle: "italic" },
  { tag: [tags.propertyName, tags.attributeName], color: "#e06c75" },
  { tag: [tags.punctuation, tags.operator], color: "#abb2bf" },
]);

const lightHighlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.controlKeyword, tags.operatorKeyword], color: "#7c3aed" },
  { tag: [tags.string, tags.special(tags.string)], color: "#15803d" },
  { tag: [tags.number, tags.bool, tags.null], color: "#b45309" },
  { tag: [tags.function(tags.variableName), tags.labelName], color: "#1d4ed8" },
  { tag: [tags.typeName, tags.className, tags.namespace], color: "#0f766e" },
  { tag: [tags.comment], color: "#737373", fontStyle: "italic" },
  { tag: [tags.propertyName, tags.attributeName], color: "#be123c" },
  { tag: [tags.punctuation, tags.operator], color: "#525252" },
]);

function getIsLightTheme() {
  return document.documentElement.dataset.theme === "light";
}

function buildThemeExtensions(isLight: boolean) {
  return isLight
    ? [lightEditorTheme, syntaxHighlighting(lightHighlight)]
    : [darkEditorTheme, syntaxHighlighting(darkHighlight)];
}

function languageForPath(path: string) {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "rs":
      return rust();
    case "ts":
    case "tsx":
      return javascript({ typescript: true, jsx: ext === "tsx" });
    case "js":
    case "jsx":
    case "mjs":
    case "cjs":
      return javascript({ jsx: ext === "jsx" });
    case "py":
      return python();
    case "json":
      return json();
    case "css":
      return css();
    case "html":
    case "htm":
    case "xml":
    case "svg":
      return html();
    case "md":
    case "markdown":
      return markdown();
    default:
      return [];
  }
}

export function CodeMirrorEditor({
  path,
  value,
  onChange,
  onSave,
  diagnostics,
  jumpToLine,
}: {
  path: string;
  value: string;
  onChange: (next: string) => void;
  onSave: (content: string) => void;
  diagnostics?: EditorDiagnostic[];
  jumpToLine?: { line: number; ts: number } | null;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  const onSaveRef = useRef(onSave);
  const diagCompartmentRef = useRef(new Compartment());
  const themeCompartmentRef = useRef(new Compartment());
  const internalUpdateRef = useRef(false);

  onChangeRef.current = onChange;
  onSaveRef.current = onSave;

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const buildLintExt = (diags?: EditorDiagnostic[]) =>
      linter((view) => {
        if (!diags || diags.length === 0) return [];
        const docLines = view.state.doc.lines;
        const out: Diagnostic[] = [];
        for (const d of diags) {
          const lineNo = Math.min(Math.max(1, d.line), docLines);
          const line = view.state.doc.line(lineNo);
          const from = Math.min(
            line.from + Math.max(0, (d.column ?? 1) - 1),
            line.to
          );
          const to = Math.max(from, line.to);
          out.push({
            from,
            to,
            severity: d.severity,
            message: d.message,
          });
        }
        return out;
      });

    const state = EditorState.create({
      doc: value,
      extensions: [
        lineNumbers(),
        highlightActiveLine(),
        highlightActiveLineGutter(),
        drawSelection(),
        history(),
        bracketMatching(),
        highlightSelectionMatches(),
        lintGutter(),
        diagCompartmentRef.current.of(buildLintExt(diagnostics)),
        themeCompartmentRef.current.of(buildThemeExtensions(getIsLightTheme())),
        languageForPath(path),
        keymap.of([
          {
            key: "Mod-s",
            preventDefault: true,
            run: (view) => {
              onSaveRef.current(view.state.doc.toString());
              return true;
            },
          },
          indentWithTab,
          ...searchKeymap,
          ...historyKeymap,
          ...defaultKeymap,
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            internalUpdateRef.current = true;
            onChangeRef.current(update.state.doc.toString());
          }
        }),
      ],
    });

    const view = new EditorView({ state, parent: host });
    viewRef.current = view;

    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, [path]);

  // Sync external updates (e.g., checkpoint restore or reload)
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    if (internalUpdateRef.current) {
      internalUpdateRef.current = false;
      return;
    }
    const current = view.state.doc.toString();
    if (current !== value) {
      view.dispatch({
        changes: { from: 0, to: current.length, insert: value },
      });
    }
  }, [value]);

  // Live-react to data-theme changes (System / Light / Dark)
  useEffect(() => {
    const observer = new MutationObserver(() => {
      const view = viewRef.current;
      if (!view) return;
      view.dispatch({
        effects: themeCompartmentRef.current.reconfigure(
          buildThemeExtensions(getIsLightTheme())
        ),
      });
    });
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    return () => observer.disconnect();
  }, []);

  // Update diagnostics compartment dynamically
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const diags = diagnostics;
    view.dispatch({
      effects: diagCompartmentRef.current.reconfigure(
        linter((v) => {
          if (!diags || diags.length === 0) return [];
          const docLines = v.state.doc.lines;
          const out: Diagnostic[] = [];
          for (const d of diags) {
            const lineNo = Math.min(Math.max(1, d.line), docLines);
            const line = v.state.doc.line(lineNo);
            const from = Math.min(
              line.from + Math.max(0, (d.column ?? 1) - 1),
              line.to
            );
            const to = Math.max(from, line.to);
            out.push({
              from,
              to,
              severity: d.severity,
              message: d.message,
            });
          }
          return out;
        })
      ),
    });
  }, [diagnostics]);

  // Jump to requested line (e.g. from Problems panel)
  useEffect(() => {
    const view = viewRef.current;
    if (!view || !jumpToLine) return;
    const lineNo = Math.min(Math.max(1, jumpToLine.line), view.state.doc.lines);
    const line = view.state.doc.line(lineNo);
    view.dispatch({
      selection: { anchor: line.from },
      effects: EditorView.scrollIntoView(line.from, { y: "center" }),
    });
    view.focus();
  }, [jumpToLine?.ts, jumpToLine?.line]);

  return (
    <div
      ref={hostRef}
      style={{
        height: "100%",
        minHeight: 360,
        borderRadius: 10,
        overflow: "hidden",
        border: "1px solid var(--border-subtle)",
        background: "var(--bg-card)",
      }}
    />
  );
}
