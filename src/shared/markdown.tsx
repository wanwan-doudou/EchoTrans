import React from "react";

export type MarkdownBlock =
  | { type: "heading"; level: 1 | 2 | 3; text: string }
  | { type: "code"; lang: string; content: string }
  | { type: "blockquote"; lines: string[] }
  | { type: "list"; ordered: boolean; items: string[] }
  | { type: "table"; headers: string[]; rows: string[][] }
  | { type: "hr" }
  | { type: "paragraph"; lines: string[] };

const TABLE_SEP_RE = /^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$/;
const FENCE_RE = /^```(.*)$/;
const HEADING_RE = /^(#{1,3})(?:\s+(.*)|\s*)$/;
const HR_RE = /^\s*([-*_])\1{2,}\s*$/;
const BLOCKQUOTE_RE = /^\s*>\s?/;
const UL_RE = /^\s*[-*•]\s+/;
const OL_RE = /^\s*\d+\.\s+/;

function splitTableCells(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());
}

function isTableStart(lines: string[], idx: number): boolean {
  return (
    lines[idx].includes("|") &&
    idx + 1 < lines.length &&
    TABLE_SEP_RE.test(lines[idx + 1])
  );
}

/** 统一块起始判定：确保普通段落循环与外层分派共享同一条件，绝不出现零消费死循环 */
function isSpecialBlockStart(lines: string[], idx: number): boolean {
  const line = lines[idx];
  return (
    FENCE_RE.test(line) ||
    HR_RE.test(line) ||
    HEADING_RE.test(line) ||
    BLOCKQUOTE_RE.test(line) ||
    UL_RE.test(line) ||
    OL_RE.test(line) ||
    isTableStart(lines, idx)
  );
}

/**
 * 零外部依赖、无 dangerouslySetInnerHTML 的轻量安全 Markdown 解析器。
 * 专为流式翻译输出、词典释义、代码解释和视觉 OCR 表格优化；保证任意流式半截输入 O(n) 终止。
 */
export function parseMarkdownBlocks(input: string): MarkdownBlock[] {
  const normalized = input.replace(/\r\n?/g, "\n");
  const lines = normalized.split("\n");
  const blocks: MarkdownBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i += 1;
      continue;
    }

    // 围栏代码块（接受任意信息串，例如 ```ts title="demo.ts"）
    const fenceMatch = line.match(FENCE_RE);
    if (fenceMatch) {
      const info = (fenceMatch[1] ?? "").trim();
      const lang = info.split(/\s+/)[0] ?? "";
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].startsWith("```")) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length && lines[i].startsWith("```")) {
        i += 1;
      }
      blocks.push({ type: "code", lang, content: codeLines.join("\n") });
      continue;
    }

    // 分割线
    if (HR_RE.test(line)) {
      blocks.push({ type: "hr" });
      i += 1;
      continue;
    }

    // 标题（流式半截仅出现 "### " 时也安全消费，不卡死）
    const headingMatch = line.match(HEADING_RE);
    if (headingMatch) {
      const text = (headingMatch[2] ?? "").trim();
      if (text) {
        blocks.push({
          type: "heading",
          level: headingMatch[1].length as 1 | 2 | 3,
          text,
        });
      }
      i += 1;
      continue;
    }

    // 表格
    if (isTableStart(lines, i)) {
      const headers = splitTableCells(line);
      const rows: string[][] = [];
      i += 2;
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
        rows.push(splitTableCells(lines[i]));
        i += 1;
      }
      blocks.push({ type: "table", headers, rows });
      continue;
    }

    // 引用块
    if (BLOCKQUOTE_RE.test(line)) {
      const quoteLines: string[] = [];
      while (i < lines.length && BLOCKQUOTE_RE.test(lines[i])) {
        quoteLines.push(lines[i].replace(BLOCKQUOTE_RE, ""));
        i += 1;
      }
      blocks.push({ type: "blockquote", lines: quoteLines });
      continue;
    }

    // 无序列表
    if (UL_RE.test(line)) {
      const items: string[] = [];
      while (i < lines.length && UL_RE.test(lines[i])) {
        items.push(lines[i].replace(UL_RE, ""));
        i += 1;
      }
      blocks.push({ type: "list", ordered: false, items });
      continue;
    }

    // 有序列表
    if (OL_RE.test(line)) {
      const items: string[] = [];
      while (i < lines.length && OL_RE.test(lines[i])) {
        items.push(lines[i].replace(OL_RE, ""));
        i += 1;
      }
      blocks.push({ type: "list", ordered: true, items });
      continue;
    }

    // 普通段落：保证至少消费首行，绝对不会零步进死循环
    const paraLines: string[] = [lines[i]];
    i += 1;
    while (i < lines.length && lines[i].trim() && !isSpecialBlockStart(lines, i)) {
      paraLines.push(lines[i]);
      i += 1;
    }
    blocks.push({ type: "paragraph", lines: paraLines });
  }

  return blocks;
}

const INLINE_TOKEN_RE = /(`[^`\n]+`|\*\*[^*\n]+\*\*|\*[^*\n]+\*)/g;
const POS_PREFIX_RE = /^(n\.|v\.|vt\.|vi\.|adj\.|adv\.|prep\.|conj\.|pron\.|int\.)\s+/;

export function renderInlineMarkdown(text: string): React.ReactNode[] {
  const nodes: React.ReactNode[] = [];
  let remaining = text;

  const posMatch = remaining.match(POS_PREFIX_RE);
  if (posMatch) {
    nodes.push(
      <span className="md-pos" key="pos">
        {posMatch[1]}
      </span>,
    );
    remaining = remaining.slice(posMatch[0].length);
  }

  let lastIndex = 0;
  let match: RegExpExecArray | null;
  INLINE_TOKEN_RE.lastIndex = 0;

  while ((match = INLINE_TOKEN_RE.exec(remaining)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(remaining.slice(lastIndex, match.index));
    }
    const token = match[0];
    const key = `${match.index}-${token.length}`;
    if (token.startsWith("`") && token.endsWith("`")) {
      nodes.push(
        <code className="md-inline-code" key={key}>
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith("**") && token.endsWith("**")) {
      nodes.push(<strong key={key}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith("*") && token.endsWith("*")) {
      nodes.push(<em key={key}>{token.slice(1, -1)}</em>);
    } else {
      nodes.push(token);
    }
    lastIndex = match.index + token.length;
  }

  if (lastIndex < remaining.length) {
    nodes.push(remaining.slice(lastIndex));
  }
  return nodes;
}
