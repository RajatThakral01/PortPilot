import { actions, useAction } from "../api/queries";
import { runner } from "../lib/runner";
import { useMetrics } from "../api/events";
import type { Service } from "../api/types";
import { formatBytes, frameworkLabel } from "../lib/format";
import { PortPill } from "./PortPill";
import { StatusBadge } from "./StatusBadge";
import { Button } from "./ui";

/** Compact service line used on dashboard cards. */
export function ServiceRow({ service, projectId }: { service: Service; projectId: string }) {
  const start = useAction(actions.startService, { projectId });
  const stop = useAction(actions.stopService, { projectId });
  const protect = useAction((v: boolean) => actions.setProtected(service.id, v), {
    projectId,
    success: service.protected ? `${service.name} is no longer protected` : `${service.name} is protected from Stop all`,
  });
  const m = useMetrics(service.id);
  const active = ["starting", "running", "unhealthy", "stopping"].includes(service.state);
  return (
    <div className="flex items-center gap-3 py-1.5 text-sm">
      <StatusBadge state={service.state} compact />
      <span className="w-24 truncate font-medium" title={service.name}>{service.name}</span>
      <span className="hidden w-28 truncate text-xs text-muted sm:inline">{frameworkLabel[service.framework]}</span>
      <PortPill port={service.port} url={service.url} state={service.state} />
      {active && m && (
        <span className="hidden whitespace-nowrap text-xs text-muted md:inline" title="CPU / memory">
          {m.cpu_percent.toFixed(0)}% · {formatBytes(m.memory_bytes)}
        </span>
      )}
      {service.missing && <span className="text-xs text-amber-600">missing</span>}
      <span className="flex-1" />
      <button
        className={`rounded px-1 text-xs ${service.protected ? "" : "opacity-30 grayscale hover:opacity-80"}`}
        onClick={() => protect.mutate(!service.protected)}
        aria-pressed={service.protected}
        aria-label={service.protected ? `Unprotect ${service.name}` : `Protect ${service.name} from Stop all`}
        title={service.protected ? "Protected: Stop all keeps it running. Click to remove protection." : "Protect from Stop all"}
      >
        🛡
      </button>
      {active && (
        <Button size="sm" variant="ghost" onClick={() => runner.open(service.id)} aria-label={`Show ${service.name} output`} title="Show live output in the runner">
          <span className="font-mono">›_</span>
        </Button>
      )}
      {active ? (
        <Button size="sm" variant="ghost" onClick={() => stop.mutate(service.id)} disabled={stop.isPending || service.state === "stopping"} aria-label={`Stop ${service.name}`}>
          ■
        </Button>
      ) : (
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            runner.pin([service.id]);
            runner.open(service.id);
            start.mutate(service.id);
          }}
          disabled={start.isPending || service.missing}
          aria-label={`Start ${service.name}`}
        >
          ▶
        </Button>
      )}
    </div>
  );
}
