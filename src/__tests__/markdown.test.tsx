import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/react";
import { parseMarkdownBlocks } from "../shared/markdown";
import { MarkdownView } from "../components/MarkdownView";

describe("safe markdown parser & renderer", () => {
  it("parses headings, lists, code blocks, tables, and blockquotes", () => {
    const md = [
      "### 标题",
      "",
      "n. 检查，核对 **重点** 与 `code`",
      "",
      "- 第一项",
      "- 第二项",
      "",
      "| 通道 | 耗时 |",
      "| --- | --- |",
      "| 机翻 | 120ms |",
      "",
      "```rust",
      "fn main() {}",
      "```",
    ].join("\n");

    const blocks = parseMarkdownBlocks(md);
    expect(blocks.map((b) => b.type)).toEqual([
      "heading",
      "paragraph",
      "list",
      "table",
      "code",
    ]);
  });

  it("renders raw HTML tags safely as text without executing scripts", () => {
    const { container } = render(
      <MarkdownView content={'<img src=x onerror="alert(1)" /> **safe**'} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(container.textContent).toContain('<img src=x onerror="alert(1)" />');
    expect(container.querySelector("strong")?.textContent).toBe("safe");
  });

  it("renders collapsible reasoning panel when reasoning text is present", () => {
    const { getByRole, queryByText } = render(
      <MarkdownView content="译文内容" reasoning="第一步分析语境" />,
    );
    expect(queryByText("第一步分析语境")).toBeNull();
    fireEvent.click(getByRole("button", { name: /思考过程/ }));
    expect(queryByText("第一步分析语境")).not.toBeNull();
  });

  it("terminates safely on partial streaming headings and code fences with extra info strings", () => {
    expect(parseMarkdownBlocks("### ")).toEqual([]);
    expect(parseMarkdownBlocks("##")).toEqual([]);
    const blocks = parseMarkdownBlocks('```ts title="demo.ts"\nconst x = 1;\n```\n### \n正文');
    expect(blocks).toEqual([
      { type: "code", lang: "ts", content: "const x = 1;" },
      { type: "paragraph", lines: ["正文"] },
    ]);
  });
});
