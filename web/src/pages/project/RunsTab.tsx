import { useState } from "react";
import { useRuns } from "../../api/queries";
import type { Project } from "../../api/types";
import { Empty } from "../../components/ui";
import { commandLine, duration } from "../../lib/format";

const reasonCls: Record<string, string> = {
  stopped: "text-muted",
  crashed: "text-red-600 dark:text-red-400",
  start_failed: "text-red-600 dark:text-red-400",
  lpm_restart: "text-amber-600",
};

/** Run history per service. */
export function RunsTab({ project }: { project: Project }) {
  const [sel, setSel] = useState(project.services[0]?.id);
  const { data } = useRuns(sel);
  if (!sel) return <Empty title="No services" />;
  return (
    <div className="flex flex-col gap-3">
      <select className="w-60 rounded-md border border-line bg-bg px-2 py-1.5 text-sm" value={sel} onChange={(e) => setSel(e.target.value)} aria-label="Service">
        {project.services.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
      </select>
      {!data || data.length === 0 ? (
        <Empty title="No runs yet" />
      ) : (
        <div className="card overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="border-b border-line text-left text-xs uppercase tracking-wide text-muted">
              <tr>
                <th className="px-3 py-2">Started</th>
                <th className="px-3 py-2">Duration</th>
                <th className="px-3 py-2">Port</th>
                <th className="px-3 py-2">Result</th>
                <th className="px-3 py-2">Command</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {data.map((r) => (
                <tr key={r.id}>
                  <td className="px-3 py-2 whitespace-nowrap">{new Date(r.started_at).toLocaleString()}</td>
                  <td className="px-3 py-2">{duration(r.started_at, r.ended_at)}</td>
                  <td className="px-3 py-2 font-mono">{r.port || "—"}</td>
                  <td className={`px-3 py-2 ${reasonCls[r.end_reason ?? ""] ?? "text-emerald-600"}`}>
                    {r.end_reason ?? "running"}
                    {r.exit_code != null && ` (exit ${r.exit_code})`}
                  </td>
                  <td className="max-w-md px-3 py-2 font-mono text-xs break-all">{commandLine(r.command)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
