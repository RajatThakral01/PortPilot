import { useId } from "react";
import type { HostListener } from "../api/types";
import { inputCls } from "./ui";

/** Dropdown label for a listening port: "node.exe · shop". */
export function portOptionLabel(l: Pick<HostListener, "process_name" | "container" | "project_root" | "cwd" | "managed_by">): string {
  const who = l.managed_by ? `PortPilot ${l.managed_by.project_name}/${l.managed_by.service_name}` : (l.container ?? l.process_name ?? "unknown process");
  const folder = l.project_root ?? l.cwd;
  const name = folder?.split(/[\\/]/).filter(Boolean).pop();
  return name && !l.managed_by ? `${who} · ${name}` : who;
}

/** Port number field with a dropdown of the ports currently in use (you can still type any port). */
export function PortInput({ value, onChange, listeners, label, className = "w-36", placeholder = "port" }: {
  value: string;
  onChange: (v: string) => void;
  listeners: HostListener[] | undefined;
  label: string;
  className?: string;
  placeholder?: string;
}) {
  const id = useId();
  return (
    <>
      <input
        className={`${inputCls} ${className}`}
        list={id}
        inputMode="numeric"
        value={value}
        onChange={(e) => onChange(e.target.value.replace(/\D/g, "").slice(0, 5))}
        placeholder={placeholder}
        aria-label={label}
        title="Type a port or pick one that is in use"
      />
      <datalist id={id}>
        {(listeners ?? []).map((l) => (
          <option key={l.port} value={String(l.port)} label={portOptionLabel(l)} />
        ))}
      </datalist>
    </>
  );
}
