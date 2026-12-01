import React, { useMemo, useState } from "react";
import { Brain, Check, ChevronDown, ChevronRight, Copy } from "lucide-react";
import { parseMarkdownBlocks, renderInlineMarkdown } from "../shared/markdown";

interface MarkdownViewProps {
  content: string;
  streaming?: boolean;
  reasoning?: string;
}

export const MarkdownView: React.FC<MarkdownViewProps> = ({
  content,
  streaming = false,
  reasoning = "",
}) => {
  const [reasoningOpen, setReasoningOpen] = useState(false);
  const [copiedCodeIdx, setCopiedCodeIdx] = useState<number | null>(null);

  const blocks = useMemo(() => parseMarkdownBlocks(content), [content]);

  const handleCopyCode = async (code: string, idx: number) => {
    try {
      await navigator.clipboard.writeText(code);
      setCopiedCodeIdx(idx);
      setTimeout(() => {
        setCopiedCodeIdx((cur) => (cur === idx ? null : cur));
      }, 1400);
    } catch {
      // 忽略剪贴板权限拒绝
    }
  };

  return (
    <div>
      {reasoning.trim().length > 0 && (
        <div className="reasoning-box">
          <button
            type="button"
            className="reasoning-trigger"
            onClick={() => setReasoningOpen((v) => !v)}
            aria-expanded={reasoningOpen}
          >
            <span className="reasoning-trigger-left">
              <Brain size={13} />
              <span>思考过程{streaming && !content ? "（生成中…）" : ""}</span>
            </span>
            {reasoningOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
          </button>
          {reasoningOpen && <div className="reasoning-content">{reasoning}</div>}
        </div>
      )}

      {blocks.length > 0 ? (
        <div className="md-prose">
          {blocks.map((block, idx) => {
            const isLast = idx === blocks.length - 1;
            switch (block.type) {
              case "heading": {
                const Tag = block.level === 1 ? "h1" : block.level === 2 ? "h2" : "h3";
                return (
                  <Tag key={idx}>
                    {renderInlineMarkdown(block.text)}
                    {streaming && isLast && <span className="stream-cursor" />}
                  </Tag>
                );
              }
              case "hr":
                return <hr key={idx} />;
              case "blockquote":
                return (
                  <blockquote key={idx}>
                    {block.lines.map((line, li) => (
                      <p key={li}>{renderInlineMarkdown(line)}</p>
                    ))}
                  </blockquote>
                );
              case "code":
                return (
                  <div className="md-code-block" key={idx}>
                    <div className="md-code-head">
                      <span>{block.lang || "code"}</span>
                      <button
                        type="button"
                        className="icon-btn sm"
                        onClick={() => void handleCopyCode(block.content, idx)}
                        title="复制代码"
                      >
                        {copiedCodeIdx === idx ? <Check size={12} /> : <Copy size={12} />}
                      </button>
                    </div>
                    <pre>
                      <code>{block.content}</code>
                    </pre>
                  </div>
                );
              case "list": {
                const ListTag = block.ordered ? "ol" : "ul";
                return (
                  <ListTag key={idx}>
                    {block.items.map((item, ii) => (
                      <li key={ii}>
                        {renderInlineMarkdown(item)}
                        {streaming && isLast && ii === block.items.length - 1 && (
                          <span className="stream-cursor" />
                        )}
                      </li>
                    ))}
                  </ListTag>
                );
              }
              case "table":
                return (
                  <div className="md-table-wrap" key={idx}>
                    <table className="md-table">
                      <thead>
                        <tr>
                          {block.headers.map((h, hi) => (
                            <th key={hi}>{renderInlineMarkdown(h)}</th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {block.rows.map((row, ri) => (
                          <tr key={ri}>
                            {row.map((cell, ci) => (
                              <td key={ci}>{renderInlineMarkdown(cell)}</td>
                            ))}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                );
              case "paragraph":
                return (
                  <p key={idx}>
                    {block.lines.map((line, li) => (
                      <React.Fragment key={li}>
                        {li > 0 && <br />}
                        {renderInlineMarkdown(line)}
                      </React.Fragment>
                    ))}
                    {streaming && isLast && <span className="stream-cursor" />}
                  </p>
                );
            }
          })}
        </div>
      ) : (
        streaming && <span className="stream-cursor" />
      )}
    </div>
  );
};
