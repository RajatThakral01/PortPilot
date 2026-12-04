import { filterLines, mergeLines } from "../../src/components/LogViewer";
import type { LogLine } from "../../src/api/types";

const l = (seq: number, text = `line ${seq}`): LogLine => ({ seq, ts: "2026-01-01T00:00:00Z", stream: "stdout", text });

describe("log merging", () => {
  it("appends only newer lines", () => {
    expect(mergeLines([l(1), l(2)], [l(2), l(3)]).map((x) => x.seq)).toEqual([1, 2, 3]);
  });
  it("caps the buffer", () => {
    const out = mergeLines([], Array.from({ length: 10 }, (_, i) => l(i + 1)), 4);
    expect(out.map((x) => x.seq)).toEqual([7, 8, 9, 10]);
  });
  it("returns the same array when nothing is new", () => {
    const a = [l(5)];
    expect(mergeLines(a, [l(4)])).toBe(a);
  });
  it("filters case-insensitively", () => {
    expect(filterLines([l(1, "Hello"), l(2, "world")], "HELLO")).toHaveLength(1);
    expect(filterLines([l(1)], "")).toHaveLength(1);
  });
});
