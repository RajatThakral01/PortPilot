import { QueryClient } from "@tanstack/react-query";
import { invalidateRuntime, qk } from "../../src/api/queries";

describe("invalidateRuntime", () => {
  it("also refreshes the listening ports, so the Ports section follows service changes", () => {
    const qc = new QueryClient();
    const spy = vi.spyOn(qc, "invalidateQueries");
    invalidateRuntime(qc, "p1");
    const keys = spy.mock.calls.map((c) => JSON.stringify(c[0]?.queryKey));
    expect(keys).toEqual(expect.arrayContaining([JSON.stringify(qk.projects), JSON.stringify(qk.listeners), JSON.stringify(qk.project("p1"))]));
  });
});
