import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { PopupApp } from "../popup/PopupApp";
import { StudioApp } from "../studio/StudioApp";

describe("EchoTrans 2.0 primary UI surfaces", () => {
  it("renders PopupApp with dual-channel demo snapshot and interactive controls", async () => {
    render(<PopupApp />);
    expect(await screen.findByText("微软翻译")).toBeTruthy();
    expect(screen.getByText(/DeepSeek/)).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "目标语言" })).toBeTruthy();
  });

  it("renders StudioApp and navigates across workbench, history, and providers tabs", async () => {
    render(<StudioApp />);
    expect(await screen.findByRole("heading", { name: "翻译工作台" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "历史与生词本" }));
    expect(await screen.findByRole("heading", { name: "历史记录与生词本" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "模型与服务商" }));
    expect(await screen.findByRole("heading", { name: "服务商与模型角色路由" })).toBeTruthy();
    expect(screen.getByText("模型角色路由")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "翻译场景" }));
    expect(await screen.findByRole("heading", { name: "翻译场景与提示词" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "新建场景" }));
    expect(screen.getByDisplayValue("自定义场景")).toBeTruthy();
  });
});
