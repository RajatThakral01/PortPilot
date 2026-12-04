// Tiny HTTP server used by the e2e fixtures. Listens on $PORT, or on the
// port given as the first argument, and answers with the project name.
const http = require("http");
const name = process.env.FIXTURE_NAME || require("path").basename(process.cwd());
const port = Number(process.argv[2] || process.env.PORT || 0);
http
  .createServer((req, res) => {
    res.writeHead(200, { "content-type": "text/plain" });
    res.end(`hello from ${name}`);
  })
  .listen(port, "127.0.0.1", () => process.stdout.write(`${name} listening on ${port}\n`));
