import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { Select } from "../components/Select";

const options = [
  { value: "one", label: "One", description: "First choice" },
  { value: "two", label: "Two" },
  { value: "three", label: "Three" },
];

describe("Select", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("opens and selects an option with the mouse", () => {
    const onChange = vi.fn();
    render(<Select aria-label="Choice" value="one" options={options} onChange={onChange} />);
    fireEvent.click(screen.getByRole("combobox", { name: "Choice" }));
    expect(fireEvent.mouseDown(screen.getByRole("listbox", { name: "Choice" }))).toBe(false);
    fireEvent.click(screen.getByRole("option", { name: "Two" }));
    expect(onChange).toHaveBeenCalledWith("two");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("supports keyboard navigation and selection", () => {
    const onChange = vi.fn();
    render(<Select aria-label="Choice" value="one" options={options} onChange={onChange} />);
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    fireEvent.keyDown(trigger, { key: "ArrowDown" });
    fireEvent.keyDown(trigger, { key: "ArrowDown" });
    expect(trigger.getAttribute("aria-activedescendant")).toBeTruthy();
    fireEvent.keyDown(trigger, { key: "Enter" });
    expect(onChange).toHaveBeenCalledWith("two");
  });

  it("closes on Escape without bubbling to a parent popup", () => {
    const parentKeyDown = vi.fn();
    render(
      <div onKeyDown={parentKeyDown}>
        <Select aria-label="Choice" value="one" options={options} onChange={() => undefined} />
      </div>,
    );
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    fireEvent.click(trigger);
    fireEvent.keyDown(trigger, { key: "Escape" });
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(parentKeyDown).not.toHaveBeenCalled();
  });

  it("handles Escape before the window shortcut even when focus has left the trigger", () => {
    const windowKeyDown = vi.fn();
    window.addEventListener("keydown", windowKeyDown);
    try {
      render(
        <>
          <Select aria-label="Choice" value="one" options={options} onChange={vi.fn()} />
          <button type="button">Outside</button>
        </>,
      );
      const trigger = screen.getByRole("combobox", { name: "Choice" });
      const outside = screen.getByRole("button", { name: "Outside" });
      trigger.focus();
      fireEvent.click(trigger);
      outside.focus();
      expect(fireEvent.keyDown(outside, { key: "Escape" })).toBe(false);
      expect(screen.queryByRole("listbox")).toBeNull();
      expect(document.activeElement).toBe(trigger);
      expect(windowKeyDown).not.toHaveBeenCalled();

      fireEvent.keyDown(trigger, { key: "Escape" });
      expect(windowKeyDown).toHaveBeenCalledOnce();
    } finally {
      window.removeEventListener("keydown", windowKeyDown);
    }
  });

  it("ignores navigation keys with no options and keeps a valid index when options arrive", () => {
    const props = { "aria-label": "Choice", value: "", onChange: vi.fn() };
    const { rerender } = render(<Select {...props} options={[]} />);
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    const keys = ["Home", "End", "ArrowUp", "ArrowDown"];
    for (const key of keys) fireEvent.keyDown(trigger, { key });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");

    fireEvent.click(trigger);
    for (const key of keys) {
      fireEvent.keyDown(trigger, { key });
      expect(trigger.hasAttribute("aria-activedescendant")).toBe(false);
    }
    rerender(<Select {...props} options={options} />);
    expect(trigger.getAttribute("aria-activedescendant")).toBe(screen.getAllByRole("option")[0].id);
  });

  it.each([
    ["compact", 460, 240],
    ["regular", 980, 320],
  ] as const)("bounds and remeasures the %s popover", (size, viewportWidth, limit) => {
    vi.stubGlobal("innerWidth", viewportWidth);
    render(<Select aria-label="Choice" value="one" options={options} size={size} onChange={vi.fn()} />);
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    vi.spyOn(trigger, "getBoundingClientRect").mockReturnValue(new DOMRect(viewportWidth - 88, 20, 80, 26));
    vi.spyOn(HTMLDivElement.prototype, "scrollWidth", "get").mockReturnValue(viewportWidth);
    let naturalWidth: number = viewportWidth;
    vi.spyOn(HTMLDivElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLDivElement) {
      const width = this.style.width === "max-content" ? naturalWidth : parseFloat(this.style.width) || viewportWidth;
      return new DOMRect(0, 0, width, 100);
    });

    fireEvent.click(trigger);
    const list = screen.getByRole("listbox", { name: "Choice" });
    expect(list.style.width).toBe(`${limit}px`);
    expect(list.style.left).toBe(`${viewportWidth - limit - 8}px`);
    fireEvent.resize(window);
    expect(list.style.width).toBe(`${limit}px`);

    naturalWidth = 148.5;
    fireEvent.resize(window);
    expect(list.style.width).toBe("149px");
  });

  it.each([
    { naturalWidth: 200, contentHeight: 202, scrollbarWidth: 0, expectedWidth: 200 },
    { naturalWidth: 200, contentHeight: 340, scrollbarWidth: 6, expectedWidth: 208 },
    { naturalWidth: 200, contentHeight: 340, scrollbarWidth: 15, expectedWidth: 215 },
    { naturalWidth: 232, contentHeight: 340, scrollbarWidth: 15, expectedWidth: 240 },
  ])("sizes a $naturalWidth px popover to $expectedWidth px with a $scrollbarWidth px scrollbar", ({
    naturalWidth, contentHeight, scrollbarWidth, expectedWidth,
  }) => {
    vi.stubGlobal("innerWidth", 460);
    render(<Select aria-label="Choice" value="one" options={options} size="compact" onChange={vi.fn()} />);
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    vi.spyOn(trigger, "getBoundingClientRect").mockReturnValue(new DOMRect(372, 200, 80, 26));
    fireEvent.click(trigger);
    const list = screen.getByRole("listbox", { name: "Choice" });
    list.style.border = "1px solid";
    vi.spyOn(list, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, naturalWidth, contentHeight));
    vi.spyOn(list, "scrollHeight", "get").mockReturnValue(contentHeight);
    vi.spyOn(list, "offsetWidth", "get").mockReturnValue(naturalWidth);
    vi.spyOn(list, "clientWidth", "get").mockImplementation(() =>
      naturalWidth - 2 - (list.style.maxHeight === "202px" ? scrollbarWidth : 0),
    );

    vi.stubGlobal("innerHeight", 440);
    fireEvent.resize(window);
    expect(list.style.width).toBe(`${expectedWidth}px`);
    expect(list.style.left).toBe(`${460 - expectedWidth - 8}px`);
    expect(list.style.maxHeight).toBe("202px");
  });

  it("reserves the trigger gap on either side when the popover flips", () => {
    vi.stubGlobal("innerHeight", 240);
    render(<Select aria-label="Choice" value="one" options={options} onChange={vi.fn()} />);
    const trigger = screen.getByRole("combobox", { name: "Choice" });
    const bounds = vi.spyOn(trigger, "getBoundingClientRect").mockReturnValue(new DOMRect(8, 20, 80, 26));
    vi.spyOn(HTMLDivElement.prototype, "scrollHeight", "get").mockReturnValue(350);

    fireEvent.click(trigger);
    const list = screen.getByRole("listbox", { name: "Choice" });
    expect(list.dataset.placement).toBe("bottom");
    expect(list.style.top).toBe("50px");
    expect(list.style.maxHeight).toBe("182px");

    bounds.mockReturnValue(new DOMRect(8, 190, 80, 26));
    fireEvent.resize(window);
    expect(list.dataset.placement).toBe("top");
    expect(list.style.bottom).toBe("54px");
    expect(list.style.maxHeight).toBe("178px");
  });

  it("closes when the user clicks outside", () => {
    render(
      <>
        <Select aria-label="Choice" value="one" options={options} onChange={() => undefined} />
        <button type="button">Outside</button>
      </>,
    );
    fireEvent.click(screen.getByRole("combobox", { name: "Choice" }));
    fireEvent.pointerDown(screen.getByRole("button", { name: "Outside" }));
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});
