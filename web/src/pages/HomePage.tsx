import { useEffect } from "react";
import { useLocation } from "react-router-dom";
import { ProjectsSection } from "./DashboardPage";
import { PortsSection } from "./PortsPage";
import { ScanSection } from "./ScanPage";

/** Section anchors on the home page, in order. */
export const SECTIONS = [
  { id: "projects", label: "Projects" },
  { id: "ports", label: "Ports" },
  { id: "scan", label: "Scan" },
] as const;

/** The whole tool on one page: Projects, Ports, Scan. */
export function HomePage() {
  const { hash } = useLocation();
  useEffect(() => {
    if (!hash) return;
    const t = window.setTimeout(() => document.getElementById(hash.slice(1))?.scrollIntoView?.({ block: "start", behavior: "smooth" }), 50);
    return () => window.clearTimeout(t);
  }, [hash]);
  return (
    <div className="flex flex-col gap-10">
      <section id="projects" className="scroll-mt-16" aria-label="Projects">
        <ProjectsSection />
      </section>
      <section id="ports" className="scroll-mt-16" aria-label="Ports">
        <PortsSection />
      </section>
      <section id="scan" className="scroll-mt-16" aria-label="Scan">
        <ScanSection />
      </section>
    </div>
  );
}
