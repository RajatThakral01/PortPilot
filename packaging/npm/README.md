# PortPilot (`lpm` command)

Run your local projects without port clashes, and see or kill whatever is
holding a port, from the terminal. The web UI is built in.

```sh
npm install -g {{NPM_NAME}}
lpm                 # live ports widget: x kill, f full view, q quit
lpm ui              # full terminal UI: ports, projects, logs
lpm daemon start    # background service; open http://127.0.0.1:7878
lpm help
```

On install, the package downloads the prebuilt `lpm` binary for your OS and
CPU from the project's GitHub release and verifies its SHA-256 checksum.
To download from somewhere else, set `LPM_DOWNLOAD_URL` to a URL or folder
that holds the release files.

Project home: {{HOMEPAGE}}
