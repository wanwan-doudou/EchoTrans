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

  it("syncs bound routing model when updating a provider default model and offers one-click sync on mismatch", async () => {
    render(<StudioApp />);
    fireEvent.click(screen.getByRole("button", { name: "模型与服务商" }));
    expect(await screen.findByRole("heading", { name: "服务商与模型角色路由" })).toBeTruthy();

    const routeTextModel = screen.getByLabelText("文本翻译模型名") as HTMLInputElement;
    const defaultModelInput = screen.getByLabelText("默认模型") as HTMLInputElement;
    expect(routeTextModel.value).toBe("deepseek-v4-flash");
    expect(defaultModelInput.value).toBe("deepseek-v4-flash");

    fireEvent.change(defaultModelInput, { target: { value: "deepseek-v4-pro" } });
    fireEvent.click(screen.getByRole("button", { name: "保存服务商" }));
    expect(await screen.findByText("服务商与凭据已安全保存，并已同步更新路由模型")).toBeTruthy();
    expect(routeTextModel.value).toBe("deepseek-v4-pro");

    // 路由被单独改成其他模型后，服务商区会提示并提供一键同步回默认模型
    fireEvent.change(routeTextModel, { target: { value: "deepseek-legacy" } });
    fireEvent.click(screen.getByRole("button", { name: "应用路由" }));
    expect(await screen.findByText("模型角色路由已保存")).toBeTruthy();
    const syncBtn = await screen.findByRole("button", { name: "同步为 deepseek-v4-pro" });
    fireEvent.click(syncBtn);
    expect(await screen.findByText("模型角色路由已保存")).toBeTruthy();
    expect(routeTextModel.value).toBe("deepseek-v4-pro");
  });
});
