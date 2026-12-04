import { commandLine, duration, formatBytes, timeAgo } from "../../src/lib/format";

describe("format", () => {
  it("bytes", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(200 * 1024 * 1024)).toBe("200 MB");
  });
  it("relative time", () => {
    const now = Date.parse("2026-01-01T01:00:00Z");
    expect(timeAgo("2026-01-01T00:59:30Z", now)).toBe("30s ago");
    expect(timeAgo("2026-01-01T00:00:00Z", now)).toBe("1h ago");
    expect(timeAgo(null)).toBe("—");
  });
  it("durations", () => {
    expect(duration("2026-01-01T00:00:00Z", "2026-01-01T00:01:05Z")).toBe("1m 5s");
  });
  it("command lines quote spaces", () => {
    expect(commandLine({ program: "npm", args: ["run", "dev", "a b"] })).toBe('npm run dev "a b"');
  });
});
