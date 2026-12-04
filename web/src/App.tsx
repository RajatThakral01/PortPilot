import { Navigate, Route, Routes } from "react-router-dom";
import { useSettings } from "./api/queries";
import { Layout } from "./components/Layout";
import { Empty } from "./components/ui";
import { useTheme } from "./hooks/useTheme";
import { HomePage } from "./pages/HomePage";
import { ProjectPage } from "./pages/ProjectPage";
import { WidgetPage } from "./pages/WidgetPage";

/** Top-level routes: the compact widget, or everything else inside the app shell. */
export function App() {
  return <Routes>
    <Route path="/widget" element={<WidgetPage />} />
    <Route path="*" element={<Shell />} />
  </Routes>;
}

/** App shell with the theme applied and the page routes. */
function Shell() {
  const { data } = useSettings();
  useTheme(data?.theme);
  return (
    <Layout>
      <Routes>
        <Route path="/" element={<HomePage />} />
        <Route path="/projects/:id" element={<ProjectPage />} />
        <Route path="/ports" element={<Navigate to="/#ports" replace />} />
        <Route path="/scan" element={<Navigate to="/#scan" replace />} />
        <Route path="/settings" element={<Navigate to="/" replace />} />
        <Route path="*" element={<Empty title="Page not found" />} />
      </Routes>
    </Layout>
  );
}
