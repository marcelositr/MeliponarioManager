import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useMemo, useState } from "react";
import { Dialog } from "./components/Dialog";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Icon } from "./components/Icon";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TopMenu } from "./components/TopMenu";
import { WorkspaceRouter } from "./components/WorkspaceRouter";
import { useAppData } from "./hooks/useAppData";
import { reconcileManualMeliponaryChange, toNavigationIntent, type Navigate, type NavigationIntent, type View } from "./lib/navigation";
import { normalizeActiveMeliponary, normalizeTheme, readSidebarCollapsed, readUiPreference, resolveTheme, UI_STORAGE, writeUiPreference, type ThemeMode } from "./lib/ui-preferences";

const COMPACT_VIEWPORT_WIDTH = 900;

const viewTitles: Record<View, string> = {
  dashboard: "Visão geral", agenda: "Agenda", meliponaries: "Meliponários", species: "Espécies", colonies: "Colônias", boxes: "Caixas", inspections: "Inspeções", feeding: "Alimentação", production: "Produção", history: "Histórico", alerts: "Alertas", genealogy: "Divisões e genealogia", movements: "Movimentações", assets: "Manutenção", lifecycle: "Ciclo de vida", reports: "Relatórios", data: "Dados",
};

function App() {
  const { data, stats, recordStateMap, connectionStatus, busy, feedback, setFeedback, refresh, actions } = useAppData();
  const [activeView, setActiveView] = useState<View>("dashboard");
  const [navigationIntent, setNavigationIntent] = useState<NavigationIntent>({ view: "dashboard" });
  const [appVersion, setAppVersion] = useState("...");
  const [theme, setTheme] = useState<ThemeMode>(() => normalizeTheme(readUiPreference(UI_STORAGE.theme)));
  const [sidebarCollapsed, setSidebarCollapsed] = useState(() => readSidebarCollapsed(readUiPreference(UI_STORAGE.sidebarCollapsed)));
  const [compactViewport, setCompactViewport] = useState(false);
  const [compactSidebarOverride, setCompactSidebarOverride] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [activeMeliponaryId, setActiveMeliponaryId] = useState(() => readUiPreference(UI_STORAGE.activeMeliponary) || "all");
  const [aboutOpen, setAboutOpen] = useState(false);

  useEffect(() => { getVersion().then(setAppVersion).catch(() => setAppVersion("dev")); }, []);

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => { document.documentElement.dataset.theme = resolveTheme(theme, media.matches); };
    apply();
    media.addEventListener("change", apply);
    writeUiPreference(UI_STORAGE.theme, theme);
    return () => media.removeEventListener("change", apply);
  }, [theme]);

  useEffect(() => {
    const update = () => {
      const compact = window.innerWidth < COMPACT_VIEWPORT_WIDTH;
      setCompactViewport(compact);
      if (!compact) setCompactSidebarOverride(false);
    };
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  useEffect(() => {
    const valid = normalizeActiveMeliponary(activeMeliponaryId, data.meliponaries.map((item) => item.id));
    if (valid !== activeMeliponaryId) setActiveMeliponaryId(valid);
  }, [activeMeliponaryId, data.meliponaries]);

  const activeMeliponary = useMemo(() => data.meliponaries.find((item) => item.id === activeMeliponaryId) ?? null, [activeMeliponaryId, data.meliponaries]);
  const activeMeliponaryLabel = activeMeliponary?.name ?? "Todos os meliponários";
  const scopedMeliponaryId = activeMeliponaryId === "all" ? "" : activeMeliponaryId;
  const effectiveCollapsed = sidebarCollapsed || (compactViewport && !compactSidebarOverride);

  function changeSidebar() {
    if (effectiveCollapsed) {
      if (sidebarCollapsed) {
        setSidebarCollapsed(false);
        writeUiPreference(UI_STORAGE.sidebarCollapsed, "0");
      }
      if (compactViewport) setCompactSidebarOverride(true);
      return;
    }

    setSidebarCollapsed(true);
    writeUiPreference(UI_STORAGE.sidebarCollapsed, "1");
    setCompactSidebarOverride(false);
  }

  async function handleRefresh() {
    if (refreshing) return;
    setRefreshing(true);
    try {
      await refresh();
      setFeedback({ kind: "success", text: "Dados atualizados." });
    } catch {
      setFeedback({ kind: "error", text: "Não foi possível atualizar os dados. Tente novamente." });
    } finally {
      setRefreshing(false);
    }
  }

  function changeMeliponary(value: string, source: "manual" | "navigation" = "manual") {
    setActiveMeliponaryId(value);
    writeUiPreference(UI_STORAGE.activeMeliponary, value);
    if (source === "manual") {
      setNavigationIntent((current) => reconcileManualMeliponaryChange(current));
    }
  }

  const navigate: Navigate = (target) => {
    const next = toNavigationIntent(target);
    if (next.meliponaryId) changeMeliponary(next.meliponaryId, "navigation");
    setNavigationIntent({ ...next });
    setActiveView(next.view);
  };

  const aboutFooter = <div className="dialog-actions"><button type="button" onClick={() => setAboutOpen(false)}>Fechar</button></div>;

  return <div className="application-shell">
    <TopMenu theme={theme} onThemeChange={setTheme} sidebarCollapsed={effectiveCollapsed} onToggleSidebar={changeSidebar} onNavigate={navigate} onRefresh={() => { void handleRefresh(); }} refreshDisabled={refreshing} onOpenAbout={() => setAboutOpen(true)} />
    <div className={effectiveCollapsed ? "shell-body sidebar-is-collapsed" : "shell-body"}>
      <Sidebar activeView={activeView} onNavigate={navigate} collapsed={effectiveCollapsed} onToggle={changeSidebar} />
      <main className="workspace">
        <header className="context-bar">
          <div className="context-title"><span className="topbar-context">Operação</span><strong>{viewTitles[activeView]}</strong></div>
          <div className="context-actions">
            <label className="meliponary-selector"><span>Meliponário</span><select value={activeMeliponaryId} onChange={(event) => changeMeliponary(event.target.value, "manual")}><option value="all">Todos os meliponários</option>{data.meliponaries.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}</select></label>
            <button className="icon-button" type="button" onClick={() => { void handleRefresh(); }} disabled={refreshing} aria-label={refreshing ? "Atualizando dados" : "Atualizar dados"} title={refreshing ? "Atualizando…" : "Atualizar"}><Icon name="refresh" /></button>
          </div>
        </header>
        {feedback && <div className={`feedback-banner ${feedback.kind}`} role={feedback.kind === "error" ? "alert" : "status"}><span>{feedback.text}</span><button className="icon-button" type="button" onClick={() => setFeedback(null)} aria-label="Fechar aviso"><Icon name="close" /></button></div>}
        <div className="workspace-content"><ErrorBoundary resetKey={activeView}><WorkspaceRouter activeView={activeView} navigationIntent={navigationIntent} activeMeliponaryId={scopedMeliponaryId} data={data} stats={stats} busy={busy} actions={actions} recordStateMap={recordStateMap} onNavigate={navigate} /></ErrorBoundary></div>
      </main>
    </div>
    <StatusBar connectionStatus={connectionStatus} activeMeliponaryLabel={activeMeliponaryLabel} appVersion={appVersion} />
    <Dialog open={aboutOpen} onClose={() => setAboutOpen(false)} title="Sobre o MeliponarioManager" description="Gestão local e rastreável do meliponário." size="small" footer={aboutFooter}><div className="about-dialog"><p>Aplicação desktop local-first para controle de plantel, manejo e histórico operacional.</p><dl><div><dt>Versão</dt><dd>v{appVersion}</dd></div><div><dt>Banco</dt><dd>SQLite local</dd></div></dl></div></Dialog>
  </div>;
}

export default App;
