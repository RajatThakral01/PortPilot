import { useState } from "react";
import type { Project } from "../../api/types";
import { LogViewer } from "../../components/LogViewer";
import { StatusBadge } from "../../components/StatusBadge";
import { Empty } from "../../components/ui";

/** Service selector + live log viewer. */
export function LogsTab({ project }: { project: Project }) {
  const [sel, setSel] = useState(project.services[0]?.id ?? "");
  const svc = project.services.find((s) => s.id === sel);
  if (!svc) return <Empty title="No services" />;
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        {project.services.map((s) => (
          <button
            key={s.id}
            onClick={() => setSel(s.id)}
            className={`flex items-center gap-2 rounded-md border px-2.5 py-1 text-sm ${s.id === sel ? "border-emerald-500 bg-emerald-500/10" : "border-line"}`}
          >
            <StatusBadge state={s.state} compact /> {s.name}
          </button>
        ))}
      </div>
      <LogViewer key={svc.id} serviceId={svc.id} serviceName={svc.name} />
    </div>
  );
}
