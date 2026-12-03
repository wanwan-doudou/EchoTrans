import React, { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown } from "lucide-react";

export interface SelectOption {
  value: string;
  label: string;
  description?: string;
}

interface SelectProps {
  value: string;
  onChange: (value: string) => void;
  options: SelectOption[];
  id?: string;
  "aria-label"?: string;
  disabled?: boolean;
  placeholder?: string;
  className?: string;
  style?: React.CSSProperties;
  size?: "regular" | "compact";
}

const HIDDEN_POSITION: React.CSSProperties = {
  position: "fixed",
  top: -9999,
  left: -9999,
  width: "max-content",
  visibility: "hidden",
};

export const Select: React.FC<SelectProps> = ({
  value,
  onChange,
  options,
  id,
  "aria-label": ariaLabel,
  disabled = false,
  placeholder = "请选择",
  className = "",
  style,
  size = "regular",
}) => {
  const generatedId = useId().replace(/:/g, "");
  const listId = `${generatedId}-listbox`;
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popupRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(() => Math.max(0, options.findIndex((o) => o.value === value)));
  const [position, setPosition] = useState(HIDDEN_POSITION);
  const selected = options.find((option) => option.value === value);

  const placePopup = useCallback(() => {
    const trigger = triggerRef.current;
    const popup = popupRef.current;
    if (!trigger || !popup) return;
    const rect = trigger.getBoundingClientRect();
    const margin = 8;
    const below = window.innerHeight - rect.bottom - margin - 4;
    const above = rect.top - margin - 4;
    const getVerticalPlacement = (height: number) => {
      const flip = below < Math.min(height, 180) && above > below;
      return { flip, maxHeight: Math.min(300, Math.max(120, flip ? above : below)) };
    };

    // 临时解除限高以测量自然宽度，并保留列表的滚动位置。
    const scrollTop = popup.scrollTop;
    popup.style.maxHeight = "";
    popup.style.width = "max-content";
    let naturalWidth = Math.ceil(popup.getBoundingClientRect().width);
    const contentHeight = popup.scrollHeight;
    const initialMaxHeight = getVerticalPlacement(contentHeight).maxHeight;
    if (contentHeight > initialMaxHeight) {
      popup.style.maxHeight = `${initialMaxHeight}px`;
      const cs = getComputedStyle(popup);
      const borderX = (parseFloat(cs.borderLeftWidth) || 0) + (parseFloat(cs.borderRightWidth) || 0);
      const scrollbarWidth = Math.max(8, popup.offsetWidth - popup.clientWidth - borderX);
      naturalWidth += scrollbarWidth;
    }
    const maxAllowedWidth = Math.min(
      size === "compact" ? 240 : Math.max(rect.width, 320),
      window.innerWidth - margin * 2,
    );
    const width = Math.min(Math.max(rect.width, naturalWidth), maxAllowedWidth);
    const left = Math.max(margin, Math.min(rect.left, window.innerWidth - width - margin));

    // 按最终宽度排版后，再用换行后的内容高度判断展开方向。
    popup.style.width = `${width}px`;
    const { flip, maxHeight } = getVerticalPlacement(popup.scrollHeight);
    popup.style.maxHeight = `${maxHeight}px`;
    if (scrollTop) popup.scrollTop = scrollTop;
    setPosition({
      position: "fixed",
      left,
      width,
      maxHeight,
      ...(flip ? { bottom: window.innerHeight - rect.top + 4 } : { top: rect.bottom + 4 }),
      visibility: "visible",
    });
  }, [size]);

  useLayoutEffect(() => {
    if (open) placePopup();
    else setPosition(HIDDEN_POSITION);
  }, [open, options, value, placePopup]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!triggerRef.current?.contains(target) && !popupRef.current?.contains(target)) setOpen(false);
    };
    const onWindowKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      triggerRef.current?.focus();
    };
    const onViewportChange = (event: Event) => {
      if (event.target !== popupRef.current) placePopup();
    };
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onWindowKeyDown, true);
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onWindowKeyDown, true);
      window.removeEventListener("resize", onViewportChange);
      window.removeEventListener("scroll", onViewportChange, true);
    };
  }, [open, placePopup]);

  useEffect(() => {
    if (!open) return;
    (popupRef.current?.children.item(activeIndex) as HTMLElement | null)?.scrollIntoView?.({ block: "nearest" });
  }, [activeIndex, generatedId, open]);

  const openAt = (index = options.findIndex((option) => option.value === value)) => {
    setActiveIndex(index >= 0 ? index : 0);
    setOpen(true);
  };

  const choose = (option: SelectOption) => {
    onChange(option.value);
    setOpen(false);
    triggerRef.current?.focus();
  };

  const onKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "Tab" && open) {
      setOpen(false);
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (options.length === 0) return;
      event.preventDefault();
      if (!open) openAt();
      else {
        const step = event.key === "ArrowDown" ? 1 : -1;
        setActiveIndex((current) => (current + step + options.length) % options.length);
      }
      return;
    }
    if (event.key === "Home" || event.key === "End") {
      if (options.length === 0) return;
      event.preventDefault();
      const index = event.key === "Home" ? 0 : options.length - 1;
      if (!open) openAt(index);
      else setActiveIndex(index);
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (!open) openAt();
      else if (options[activeIndex]) choose(options[activeIndex]);
    }
  };

  return (
    <>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-expanded={open}
        aria-controls={listId}
        aria-haspopup="listbox"
        aria-activedescendant={open && options[activeIndex] ? `${generatedId}-option-${activeIndex}` : undefined}
        disabled={disabled}
        className={`select-trigger ${size === "compact" ? "compact" : ""} ${className}`.trim()}
        style={style}
        onClick={() => (open ? setOpen(false) : openAt())}
        onKeyDown={onKeyDown}
      >
        <span className={`select-trigger-label ${selected ? "" : "placeholder"}`}>{selected?.label ?? placeholder}</span>
        <ChevronDown className={`select-chevron ${open ? "open" : ""}`} size={15} aria-hidden="true" />
      </button>
      {open && createPortal(
        <div
          ref={popupRef}
          id={listId}
          role="listbox"
          aria-label={ariaLabel}
          className="select-popover"
          data-placement={position.bottom !== undefined ? "top" : "bottom"}
          style={position}
          onMouseDown={(event) => event.preventDefault()}
        >
          {options.map((option, index) => {
            const isSelected = option.value === value;
            return (
              <div
                key={option.value}
                id={`${generatedId}-option-${index}`}
                role="option"
                aria-selected={isSelected}
                className={`select-option ${activeIndex === index ? "active" : ""} ${isSelected ? "selected" : ""}`}
                onMouseEnter={() => setActiveIndex(index)}
                onClick={() => choose(option)}
              >
                <span className="select-option-copy">
                  <span className="select-option-label">{option.label}</span>
                  {option.description && <span className="select-option-description">{option.description}</span>}
                </span>
                {isSelected && <Check className="select-option-check" size={15} aria-hidden="true" />}
              </div>
            );
          })}
        </div>,
        document.body,
      )}
    </>
  );
};
