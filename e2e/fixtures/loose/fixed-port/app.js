// Ignores $PORT on purpose: always listens on 4290.
require("http").createServer((q, r) => r.end("fixed")).listen(4290, "127.0.0.1", () => process.stdout.write("listening on 4290\n"));
