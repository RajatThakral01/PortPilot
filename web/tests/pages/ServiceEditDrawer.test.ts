import { envToLines, parseEnvLines } from "../../src/pages/project/ServiceEditDrawer";

describe("env override text format", () => {
  it("parses KEY=value lines with ! for force", () => {
    expect(parseEnvLines("A=1\n# comment\n!B=x=y\nnot a pair\n  C = spaced ")).toEqual([
      { key: "A", value: "1", force: false },
      { key: "B", value: "x=y", force: true },
      { key: "C", value: " spaced", force: false },
    ]);
  });
  it("round-trips", () => {
    const env = [
      { key: "A", value: "1", force: false },
      { key: "B", value: "2", force: true },
    ];
    expect(parseEnvLines(envToLines(env))).toEqual(env);
  });
});
