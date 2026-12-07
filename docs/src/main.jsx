import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import './styles.css';

const repository = 'https://github.com/RajatThakral01/PortPilot';
const releases = repository + '/releases/latest';

const sections = [
  ['install', 'Install'], ['first-run', 'First run'], ['commands', 'Commands'],
  ['features', 'Features'], ['port-safety', 'Port safety'], ['stack', 'Tech stack'],
  ['contribute', 'Contribute'],
];

const operatingSystems = ['Windows', 'macOS', 'Linux'];
const packageName = '@rajatthakral01/portpilot';

function installMethods(os) {
  const windows = os === 'Windows';
  return {
    [windows ? 'PowerShell' : 'Shell script']: windows
      ? 'irm ' + releases + '/download/install.ps1 | iex'
      : 'curl -fsSL ' + releases + '/download/install.sh | sh',
    npm: 'npm install -g ' + packageName,
  };
}

const commands = [
  ['lpm', 'Open the live ports widget in the terminal.'],
  ['lpm ui', 'Open the full terminal UI for ports, projects, and logs.'],
  ['lpm daemon start', 'Start the background service.'],
  ['lpm daemon status', 'Show the active daemon address.'],
  ['lpm daemon logs', 'Read the daemon log when startup fails.'],
  ['lpm ports --all', 'List listening ports and their owners.'],
  ['lpm kill <port>', 'Stop the process holding the selected port.'],
  ['lpm config set port-range 4000-4999', 'Set the range used for automatic allocations (default 3100-3999).'],
  ['lpm daemon stop', 'Stop the daemon. Managed services stop by default.'],
];

const features = [
  ['scan', 'Find projects and services', 'Add a workspace root and run a scan to detect frameworks, commands, and services in monorepos. Rescans preserve service definitions you have edited. For a custom setup, save an explicit command from Projects.'],
  ['port', 'Keep service addresses predictable', 'PortPilot tries to reuse a service’s saved port. It checks existing allocations, the blocklist, and whether the port can be bound. An automatic assignment can move when there is a conflict. A pinned port must be available.'],
  ['link', 'Keep linked services connected', 'Accept a suggested link or define one yourself. PortPilot injects the provider’s current address into the consumer’s environment when it starts. For example, a frontend can receive VITE_API_URL from the API’s allocated port.'],
  ['pulse', 'See what happened after launch', 'The Projects card shows the service state and port. The Runner streams startup output and errors. Readiness checks distinguish a launched process from a service that is ready to use. Project starts follow dependency order.'],
  ['window', 'Handle a busy port', 'Use Ports to find the listener and its owner. For an eligible development server started outside PortPilot, Run in PortPilot asks before taking it over. You can also check a specific port, pin a stopped service, or block a port from future allocations.'],
  ['desktop', 'Open the right view for the job', 'Use the full window for projects, scans, and logs. The always-on-top desktop widget hides system listeners. Run lpm for the compact terminal widget, or lpm ui for the full terminal interface.'],
];

const stack = [
  ['Rust, Tokio & Axum', 'Coordinate long-lived processes, async I/O, and the local API in one daemon.'],
  ['React, TypeScript & Vite', 'Provide typed, responsive project and port views with fast frontend development.'],
  ['SQLite', 'Persist projects, allocations, settings, and run history in a workstation database.'],
  ['Tauri & Ratatui', 'Reuse the daemon from a desktop tray, a compact widget, and the terminal.'],
  ['Docker (optional)', 'Run services in containers when host language toolchains are unavailable.'],
];

const shots = [
  { id: 'projects', label: 'Projects', file: 'projects.png', width: 1240, height: 780, alt: 'PortPilot Projects dashboard with the shop-api and shop-web sample services running', caption: 'The main view shows running projects, assigned ports, and service actions.' },
  { id: 'runner', label: 'Runner', file: 'runner.png', width: 1240, height: 780, alt: 'The PortPilot dashboard with the Runner panel open and the sample API startup log visible', caption: 'The Runner shows the selected service’s state, port, and live output.' },
  { id: 'ports-all', label: 'All ports', file: 'ports-all.png', width: 1240, height: 780, alt: 'Ports view with Windows system listeners alongside the two sample services. The system rows have an Open action and no Kill action.', caption: 'All shows system and development listeners. System rows are marked and omit the Kill action.' },
  { id: 'ports-managed', label: 'Managed ports', file: 'ports-managed.png', width: 1240, height: 780, alt: 'The PortPilot filter limits the Ports table to the two managed sample services', caption: 'The PortPilot filter shows only services started by PortPilot, even when many other ports are listening.' },
  { id: 'widget', label: 'Desktop widget', file: 'widget.png', width: 400, height: 520, fit: true, alt: 'The fixed-size desktop Ports widget shows only the two sample listeners', caption: 'The 400 × 520 desktop widget hides system listeners. Toggle it with Ctrl + Alt + L, or Cmd + Option + L on macOS.' },
  { id: 'terminal', label: 'Terminal widget', file: 'terminal.png', width: 808, height: 226, fit: true, alt: 'Compact terminal widget filtered to the two managed services, with keyboard shortcuts in the footer', caption: 'Run lpm for the compact terminal view. Use t to cycle filters, including the managed-only view shown here.' },
  { id: 'stop-all', label: 'Stop all', file: 'stop-all.png', width: 512, height: 432, fit: true, alt: 'Stop all confirmation lists a service to stop and a protected service to keep running', caption: 'Stop all previews the affected services and requires you to type STOP.' },
];

function Icon({ name, size = 20 }) {
  const paths = {
    external: 'M7 17 17 7M7 7h10v10',
    scan: 'M8 4H5a1 1 0 0 0-1 1v3m12-4h3a1 1 0 0 1 1 1v3M4 16v3a1 1 0 0 0 1 1h3m12-4v3a1 1 0 0 1-1 1h-3M8 12h8',
    port: 'M7 4v5m10-5v5M4 9h16m-2 0v3a6 6 0 0 1-12 0V9m6 9v3',
    pulse: 'M2 12h5l3-7 4 14 3-7h5',
    window: 'M3 5h18v14H3zM3 9h18m-13 4 2 2-2 2m5 0h3',
    link: 'm10 13 4-4m-6 6-2 2a3 3 0 0 1-4-4l5-5a3 3 0 0 1 4 0m2 1 2-2a3 3 0 0 1 4 4l-5 5a3 3 0 0 1-4 0',
    desktop: 'M3 4h18v13H3zM8 21h8m-4-4v4',
    copy: 'M8 8h12v12H8zM16 4H4v12',
    check: 'm5 12 4 4L19 6',
  };
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>;
}

function CodeBlock({ label, code }) {
  const [message, setMessage] = useState('');

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      setMessage('Copied');
    } catch {
      setMessage('Select the command to copy');
    }
    setTimeout(() => setMessage(''), 2500);
  }

  return (
    <div className="code-block">
      <div className="code-toolbar">
        <span>{label}</span>
        <button type="button" onClick={copy}>
          <Icon name={message === 'Copied' ? 'check' : 'copy'} size={14} />
          <span aria-live="polite">{message || 'Copy'}</span>
        </button>
      </div>
      <pre><code>{code}</code></pre>
    </div>
  );
}

function Preview({ selection, setSelection }) {
  const shot = shots.find(({ id }) => id === selection);

  return (
    <figure id="screenshots" className="preview" aria-label="PortPilot screenshots">
      <div className="preview-bar">
        <div className="view-options" role="group" aria-label="Select an app screenshot">
          {shots.map(({ id, label }) => (
            <button type="button" key={id} aria-pressed={id === selection} onClick={() => setSelection(id)}>{label}</button>
          ))}
        </div>
      </div>
      <div className={'preview-image' + (shot.fit ? ' contain' : '')}>
        <img src={'/screenshots/' + shot.file} width={shot.width} height={shot.height} alt={shot.alt} />
      </div>
      <figcaption>
        <span aria-live="polite">{shot.caption}</span>
        <a href={'/screenshots/' + shot.file}>Full size <Icon name="external" size={13} /></a>
      </figcaption>
    </figure>
  );
}

function Header() {
  return (
    <header className="masthead">
      <div className="container topbar">
        <a className="brand" href="#top"><img src="/portpilot.svg" alt="" width="34" height="34" />PortPilot</a>
        <nav aria-label="Primary navigation">
          <a href="#install">Install</a><a href="#commands">Commands</a><a href="#features">Features</a><a href="#contribute">Contribute</a>
        </nav>
        <a className="source-link" href={repository}>Source <Icon name="external" size={15} /></a>
      </div>
    </header>
  );
}

const contributionChecks = {
  'Rust core': ['Use the stable Rust toolchain set in rust-toolchain.toml.', 'cargo fmt --all --check\ncargo clippy --workspace --all-targets -- -D warnings\ncargo build -p lpm-testbin\ncargo test --workspace'],
  'Web UI': ['Use Node.js 22. Check types, console usage, tests, and the production bundle.', 'cd web\nnpm ci\nnpm run typecheck\nnpm run lint:console\nnpm test\nnpm run build'],
  'Documentation': ['Use Node.js 18 or later. Preview the production build and review your change on desktop and mobile.', 'cd docs\nnpm ci\nnpm run build\nnpm run preview'],
};

function ContributionGuide() {
  const [area, setArea] = useState('Rust core');
  const [detail, commands] = contributionChecks[area];
  return (
    <section id="contribute" aria-labelledby="contribute-title">
      <div className="contribution-intro">
        <h2 id="contribute-title">Contribute to PortPilot</h2>
        <p>Pick an issue or propose a change. Work on a focused branch and include a test when you change behavior.</p>
        <a href={repository + '/issues'}>Browse open issues <Icon name="external" size={15} /></a>
      </div>
      <div className="contribution-checks">
        <h3>Verify your change</h3>
        <div className="os-switch" role="group" aria-label="Component checks">
          {Object.keys(contributionChecks).map(name => <button key={name} type="button" aria-pressed={area === name} onClick={() => setArea(name)}>{name}</button>)}
        </div>
        <p>{detail}</p>
        <CodeBlock key={area} label="From the repository root" code={commands} />
      </div>
      <div className="contribution-submit">
        <div><h3>Submit for review</h3><p>Push your branch and describe what changed, why, and which checks passed.</p></div>
        <a href={repository + '/compare/main...'}>Open a pull request <Icon name="external" size={16} /></a>
      </div>
      <p className="contribution-security">Found a security issue? <a href={repository + '/security/policy'}>Read the private reporting instructions</a>.</p>
    </section>
  );
}

function App() {
  const [platform, setPlatform] = useState('Windows');
  const [method, setMethod] = useState('PowerShell');
  const [preview, setPreview] = useState('projects');
  const methods = installMethods(platform);
  const selected = Object.hasOwn(methods, method) ? method : Object.keys(methods)[0];

  return (
    <>
      <a className="skip" href="#content">Skip to content</a>
      <div id="top"><Header /></div>
      <main id="content" tabIndex={-1}>
        <section className="container hero" aria-labelledby="title">
          <div className="hero-copy">
            <p className="eyebrow">Developer guide <span>v1.1.0</span></p>
            <h1 id="title">Run and monitor<br className="wide-break" /> local projects.</h1>
            <p>PortPilot discovers development services, assigns ports, and manages their lifecycle from one workstation.</p>
            <section className="quick-install" aria-labelledby="quick-install-title">
              <div className="install-heading">
                <h2 id="quick-install-title"><Icon name="window" size={19} /> Install the CLI</h2>
                <a href={repository}>GitHub <Icon name="external" size={14} /></a>
              </div>
              <div className="install-picker">
                <div className="os-switch" role="group" aria-label="Operating system">
                  {operatingSystems.map(os => <button type="button" key={os} aria-pressed={os === platform} onClick={() => setPlatform(os)}>{os}</button>)}
                </div>
                <select aria-label="Installation method" value={selected} onChange={event => setMethod(event.target.value)}>
                  {Object.keys(methods).map(name => <option key={name}>{name}</option>)}
                </select>
              </div>
              <CodeBlock key={platform + selected} label={platform + ' / ' + selected} code={methods[selected]} />
            </section>
          </div>
          <Preview selection={preview} setSelection={setPreview} />
        </section>

        <div className="container document">
          <aside className="contents">
            <nav aria-label="On this page">
              <p>On this page</p>
              {sections.map(([id, heading]) => <a key={id} href={'#' + id}>{heading}</a>)}
            </nav>
          </aside>

          <div className="sections">
            <section id="install" aria-labelledby="install-title">
              <h2 id="install-title">Install</h2>
              <p>For the tray and widget, download the <a href={releases}>desktop installer</a> for Windows, Linux, or an Apple silicon Mac. On an Intel Mac, use the CLI. For the terminal and local web UI, use the <a href="#top">CLI install command above</a>.</p>

              <p className="note">Native services use the language toolchains installed on your workstation. See the <a href={repository + '/blob/main/INSTALL.md'}>installation reference</a> for offline and package-manager options.</p>
            </section>

            <section id="first-run" aria-labelledby="first-run-title">
              <h2 id="first-run-title">Run your first project</h2>
              <ol className="steps">
                <li><strong>Start PortPilot.</strong> Open the desktop app, or run <code>lpm daemon start</code> and open <code>http://127.0.0.1:7878</code>. If the port is busy, <code>lpm daemon status</code> shows the address in use.</li>
                <li><strong>Choose a folder.</strong> In Projects, select <strong>Run a folder</strong>. For a custom entry point, use <strong>Run with a command</strong> and put <code>{'{port}'}</code> where the command expects the allocated port.</li>
                <li><strong>Check the result.</strong> The project card shows the port and service state. The Runner displays live output. Choose <strong>Open</strong> to visit the service or <strong>Stop</strong> to end it.</li>
              </ol>
              <div className="tip"><Icon name="window" /><p>Press <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>L</kbd> (<kbd>Cmd</kbd> + <kbd>Option</kbd> + <kbd>L</kbd> on macOS) for the <a href="#screenshots" onClick={() => setPreview('widget')}>desktop widget</a>. Run <code>lpm</code> for the <a href="#screenshots" onClick={() => setPreview('terminal')}>compact terminal widget</a>.</p></div>
            </section>

            <section id="commands" aria-labelledby="commands-title">
              <h2 id="commands-title">Command reference</h2>
              <table>
                <thead><tr><th scope="col">Command</th><th scope="col">Purpose</th></tr></thead>
                <tbody>{commands.map(([command, purpose]) => <tr key={command}><th scope="row"><code>{command}</code></th><td>{purpose}</td></tr>)}</tbody>
              </table>
            </section>

            <section id="features" aria-labelledby="features-title">
              <h2 id="features-title">Features</h2>
              <div className="feature-grid">
                {features.map(([icon, title, detail]) => (
                  <article className="feature" key={title}>
                    <span className="feature-icon"><Icon name={icon} /></span>
                    <h3>{title}</h3><p>{detail}</p>
                  </article>
                ))}
              </div>
              <p className="note"><strong>Local control.</strong> On a native installation, the daemon binds to loopback and protects the API with a per-install token. Projects, logs, and settings live in the local data directory.</p>
            </section>

            <section id="port-safety" aria-labelledby="port-safety-title">
              <h2 id="port-safety-title">System ports and safe stops</h2>
              <p>The <strong>All</strong> view lists every TCP listener the scanner finds. On a busy machine, switch to <strong>Dev servers</strong> to focus on likely development listeners, or <strong>PortPilot</strong> to show only managed services. You can also search by port, process, or folder. The desktop widget always hides system listeners. The terminal widget starts on the dev-server filter; press <kbd>t</kbd> to cycle to all listeners or to managed services only.</p>
              <dl className="stack safety">
                <div><dt>System listeners</dt><dd>The full Ports table marks recognized system rows and omits their Kill action. The daemon rescans before acting and refuses unmanaged targets on ports below 1024, known OS processes and system PIDs, its own process, and outside Docker containers. It also refuses when it cannot identify the owning PID.</dd></div>
                <div><dt>Kill a port</dt><dd>The UI asks for confirmation. A managed listener is force-stopped through PortPilot’s supervisor. An eligible outside process can be stopped with its process tree. PortPilot then checks whether the port is free.</dd></div>
                <div><dt>Stop all</dt><dd>Type <code>STOP</code> to gracefully stop running managed services in reverse dependency order. Services marked with the shield keep running unless selected in the dialog. Outside processes stay running.</dd></div>
              </dl>
              <div className="safety-links">
                <a className="text-link" href="#screenshots" onClick={() => setPreview('ports-all')}>See system listeners <Icon name="external" size={15} /></a>
                <a className="text-link" href="#screenshots" onClick={() => setPreview('stop-all')}>See the Stop all preview <Icon name="external" size={15} /></a>
              </div>
            </section>

            <section id="stack" aria-labelledby="stack-title">
              <h2 id="stack-title">Tech stack</h2>
              <p>The daemon owns runtime state so browser, desktop, and terminal clients can control the same services. Runtime adapters handle OS and Docker differences while the core owns allocation and lifecycle policy.</p>
              <dl className="stack">
                {stack.map(([name, rationale]) => <div key={name}><dt>{name}</dt><dd>{rationale}</dd></div>)}
              </dl>
            </section>

            <ContributionGuide />
          </div>
        </div>
      </main>
      <footer className="container footer">
        <a className="brand" href="#top"><img src="/portpilot.svg" alt="" width="26" height="26" />PortPilot</a>
        <a href={repository + '/blob/main/LICENSE'}>MIT License <Icon name="external" size={14} /></a>
      </footer>
    </>
  );
}

createRoot(document.getElementById('root')).render(<App />);
