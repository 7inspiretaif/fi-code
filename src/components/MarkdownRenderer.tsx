import React, { memo, useMemo, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import hljs from "highlight.js";
import { Check, Copy } from "lucide-react";

const REMARK_PLUGINS = [remarkGfm];

export const DiffViewer = memo(function DiffViewer({ diff }: { diff: string }) {
  const lines = useMemo(() => (diff.trim() ? diff.split("\n") : []), [diff]);
  if (lines.length === 0) {
    return (
      <div className="diff-view" style={{ color: "var(--text-muted)" }}>
        (No diff lines)
      </div>
    );
  }
  return (
    <div className="diff-view">
      {lines.map((line, i) => {
        let cls = "";
        if (line.startsWith("+") && !line.startsWith("+++")) cls = "diff-line-add";
        else if (line.startsWith("-") && !line.startsWith("---"))
          cls = "diff-line-del";
        else if (line.startsWith("@@")) cls = "diff-line-hunk";
        return (
          <span key={i} className={cls}>
            {line || " "}
          </span>
        );
      })}
    </div>
  );
});

const CodeBlock = memo(function CodeBlock({
  className,
  children,
}: {
  className?: string;
  children: React.ReactNode;
}) {
  const [copied, setCopied] = useState(false);
  const raw = String(children).replace(/\n$/, "");
  const isMultiline = raw.includes("\n");
  const lang = useMemo(() => {
    const match = /language-(\w+)/.exec(className || "");
    return match?.[1];
  }, [className]);

  const highlighted = useMemo(() => {
    if (!className && !isMultiline) return raw;
    try {
      if (lang && hljs.getLanguage(lang)) {
        return hljs.highlight(raw, { language: lang }).value;
      }
      if (isMultiline) {
        return hljs.highlightAuto(raw).value;
      }
    } catch {
      // fall through
    }
    return raw;
  }, [raw, lang, className, isMultiline]);

  const copy = () => {
    void navigator.clipboard.writeText(raw);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  if (!className && !isMultiline) {
    return <code>{raw}</code>;
  }

  return (
    <div className="code-block-wrap">
      <div className="code-block-header">
        <span>{lang || "text"}</span>
        <button className="btn-icon" onClick={copy} title="Copy code">
          {copied ? <Check size={13} /> : <Copy size={13} />}
        </button>
      </div>
      <pre>
        <code
          className="hljs"
          dangerouslySetInnerHTML={{ __html: highlighted }}
        />
      </pre>
    </div>
  );
});

const MARKDOWN_COMPONENTS = {
  code({
    className,
    children,
  }: {
    className?: string;
    children?: React.ReactNode;
  }) {
    return <CodeBlock className={className}>{children}</CodeBlock>;
  },
};

export const MarkdownRenderer = memo(function MarkdownRenderer({
  content,
}: {
  content: string;
}) {
  return (
    <div className="markdown-body">
      <ReactMarkdown
        remarkPlugins={REMARK_PLUGINS}
        components={MARKDOWN_COMPONENTS}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
});
