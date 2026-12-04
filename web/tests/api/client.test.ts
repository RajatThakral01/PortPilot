import { ApiError, api, readToken, setToken } from "../../src/api/client";

describe("api client", () => {
  afterEach(() => vi.restoreAllMocks());

  it("reads the injected token but ignores the placeholder", () => {
    document.head.innerHTML = '<meta name="lpm-token" content="abc">';
    expect(readToken()).toBe("abc");
    document.head.innerHTML = '<meta name="lpm-token" content="__LPM_TOKEN__">';
    expect(readToken()).toBe("");
  });

  it("sends the token and parses JSON", async () => {
    setToken("tok");
    const f = vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response(JSON.stringify({ items: [] }), { status: 200 }));
    await expect(api("GET", "/projects")).resolves.toEqual({ items: [] });
    const [url, init] = f.mock.calls[0];
    expect(url).toBe("/api/v1/projects");
    expect((init!.headers as Record<string, string>)["X-LPM-Token"]).toBe("tok");
  });

  it("maps error bodies to ApiError", async () => {
    const body = { error: { code: "VALIDATION_ERROR", message: "bad", details: { fields: { name: "nope" } } } };
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response(JSON.stringify(body), { status: 422 }));
    const e = (await api("POST", "/x", {}).catch((x) => x)) as ApiError;
    expect(e).toBeInstanceOf(ApiError);
    expect(e.code).toBe("VALIDATION_ERROR");
    expect(e.fieldErrors).toEqual({ name: "nope" });
  });

  it("treats 401 as a plain error (bad token)", async () => {
    const body = { error: { code: "AUTH_REQUIRED", message: "missing or invalid token" } };
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response(JSON.stringify(body), { status: 401 }));
    const fired = vi.fn();
    window.addEventListener("lpm:auth-required", fired);
    const e = (await api("GET", "/projects").catch((x) => x)) as ApiError;
    window.removeEventListener("lpm:auth-required", fired);
    expect(e).toBeInstanceOf(ApiError);
    expect(e.status).toBe(401);
    expect(e.message).toBe("missing or invalid token");
    expect(fired).not.toHaveBeenCalled();
  });

  it("handles 204", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response(null, { status: 204 }));
    await expect(api("DELETE", "/x")).resolves.toBeUndefined();
  });
});
