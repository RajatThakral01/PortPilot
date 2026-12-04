import { act, render, screen } from "@testing-library/react";
import { SectionHeader } from "../../src/components/SectionHeader";

describe("SectionHeader", () => {
  afterEach(() => document.documentElement.style.removeProperty("--app-header-h"));

  it("casts a shadow only once content scrolls under it", () => {
    document.documentElement.style.setProperty("--app-header-h", "50px");
    render(<SectionHeader><h2>Projects</h2></SectionHeader>);
    const bar = screen.getByText("Projects").parentElement!;
    const sentinel = bar.previousElementSibling as HTMLElement;
    const at = (top: number) => {
      sentinel.getBoundingClientRect = () => ({ top }) as DOMRect;
      act(() => {
        window.dispatchEvent(new Event("scroll"));
      });
    };
    at(120); // section below the app header
    expect(bar.dataset.stuck).toBe("false");
    at(10); // scrolled above the app header: stuck
    expect(bar.dataset.stuck).toBe("true");
    expect(bar.className).toContain("shadow");
    at(120); // back at the top
    expect(bar.dataset.stuck).toBe("false");
    expect(bar.className).not.toContain("shadow-[");
  });
});
