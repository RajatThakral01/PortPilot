import { render, screen } from "@testing-library/react";
import { StatusBadge } from "../../src/components/StatusBadge";
import { PortPill } from "../../src/components/PortPill";
import { DiffView } from "../../src/components/DiffView";

describe("StatusBadge", () => {
  it("shows labels for states", () => {
    render(<StatusBadge state="running" />);
    expect(screen.getByText("Running")).toBeInTheDocument();
  });
  it("compact mode keeps an accessible label", () => {
    render(<StatusBadge state="crashed" compact />);
    expect(screen.getByText("Crashed")).toHaveClass("sr-only");
  });
});

describe("PortPill", () => {
  it("links to the URL only while running", () => {
    const { rerender } = render(<PortPill port={3101} url="http://localhost:3101" state="running" />);
    expect(screen.getByRole("link")).toHaveAttribute("href", "http://localhost:3101");
    rerender(<PortPill port={3101} url="http://localhost:3101" state="stopped" />);
    expect(screen.queryByRole("link")).toBeNull();
    expect(screen.getByText(":3101")).toBeInTheDocument();
  });
  it("handles portless services", () => {
    render(<PortPill port={null} url={null} state="running" />);
    expect(screen.getByText("no port")).toBeInTheDocument();
  });
});

describe("DiffView", () => {
  it("colors added and removed lines", () => {
    render(<DiffView diff={"--- a/.env\n+++ b/.env\n-OLD=1\n+NEW=2\n"} />);
    expect(screen.getByText("+NEW=2").className).toContain("emerald");
    expect(screen.getByText("-OLD=1").className).toContain("red");
  });
  it("shows an empty state", () => {
    render(<DiffView diff="" />);
    expect(screen.getByText("No changes.")).toBeInTheDocument();
  });
});
