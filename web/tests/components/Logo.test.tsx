import { render, screen } from "@testing-library/react";
import { APP_NAME, Logo } from "../../src/components/Logo";

describe("Logo", () => {
  it("is labelled with the product name and sized as asked", () => {
    render(<Logo size={20} />);
    const svg = screen.getByRole("img", { name: `${APP_NAME} logo` });
    expect(APP_NAME).toBe("PortPilot");
    expect(svg).toHaveAttribute("width", "20");
  });

  it("gives every copy its own gradient id", () => {
    render(
      <>
        <Logo />
        <Logo />
      </>,
    );
    const ids = Array.from(document.querySelectorAll("linearGradient")).map((g) => g.id);
    expect(ids).toHaveLength(2);
    expect(new Set(ids).size).toBe(2);
  });
});
