/** Renders a unified diff with +/- coloring. */
export function DiffView({ diff }: { diff: string }) {
  if (!diff.trim()) return <p className="text-sm text-muted">No changes.</p>;
  return (
    <pre className="overflow-auto rounded-md border border-line bg-bg p-3 font-mono text-xs leading-5" data-testid="diff">
      {diff.split("\n").map((line, i) => {
        const cls = line.startsWith("+++") || line.startsWith("---")
          ? "text-muted"
          : line.startsWith("+")
            ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
            : line.startsWith("-")
              ? "bg-red-500/10 text-red-700 dark:text-red-300"
              : line.startsWith("@@")
                ? "text-sky-600 dark:text-sky-400"
                : "";
        return (
          <div key={i} className={cls}>
            {line || " "}
          </div>
        );
      })}
    </pre>
  );
}
