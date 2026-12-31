import { confirm, open } from "@tauri-apps/plugin-dialog";
import { useRef, useState } from "react";
import { Icon } from "../components/Icon";
import { createFullBackup, exportPortableJson, stageRestore } from "../lib/data-api";
import { diagnoseManagedFiles, type ManagedFilesDiagnostic } from "../lib/files-api";
import { errorCode, publicError } from "../lib/presentation";

type ResultState = { kind: "success" | "error"; text: string } | null;

export function DataManagementPage() {
  const [busy, setBusy] = useState("");
  const [restorePath, setRestorePath] = useState("");
  const [result, setResult] = useState<ResultState>(null);
  const [diagnostic, setDiagnostic] = useState<ManagedFilesDiagnostic | null>(null);
  const [diagnosticError, setDiagnosticError] = useState("");
  const actionInFlight = useRef(false);

  async function generate(kind: "backup" | "json") {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy(kind); setResult(null);
    try {
      const artifact = kind === "backup" ? await createFullBackup() : await exportPortableJson();
      setResult({ kind: "success", text: `${kind === "backup" ? "Backup" : "Exportação"} criado em: ${artifact.path}` });
    } catch (error) {
      setResult({ kind: "error", text: publicError(error) });
    } finally { actionInFlight.current = false; setBusy(""); }
  }

  async function selectRestoreSource(kind: "directory" | "database") {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy("picker"); setResult(null);
    try {
      const selected = kind === "directory"
        ? await open({ directory: true, multiple: false, title: "Selecionar backup completo" })
        : await open({ multiple: false, directory: false, title: "Selecionar banco para restauração", filters: [{ name: "Banco SQLite", extensions: ["db"] }] });
      if (typeof selected === "string") setRestorePath(selected);
    } catch (error) {
      setResult({ kind: "error", text: publicError(error, "Não foi possível abrir o seletor de backup.") });
    } finally {
      actionInFlight.current = false;
      setBusy("");
    }
  }

  async function prepareRestore() {
    if (!restorePath.trim() || actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy("restore"); setResult(null);
    try {
      const approved = await confirm("Preparar esta restauração? Ela só será aplicada na próxima abertura do aplicativo e o estado atual será salvo antes da troca.", { title: "Preparar restauração", kind: "warning" });
      if (!approved) return;
      let staged;
      try {
        staged = await stageRestore(restorePath, false, approved);
      } catch (error) {
        // Backup sem manifest (legado/incompleto) só entra com confirmação
        // explícita: sem hash de integridade, a garantia é menor.
        if (errorCode(error) !== "legacy_confirmation_required") throw error;
        const legacyApproved = await confirm("Este backup não possui manifest de integridade (formato legado ou incompleto). Sem os hashes, não é possível garantir que banco e arquivos estão íntegros. Preparar a restauração mesmo assim?", { title: "Backup legado sem manifest", kind: "warning" });
        if (!legacyApproved) return;
        staged = await stageRestore(restorePath, true, legacyApproved);
      }
      setResult({ kind: "success", text: `${staged.message}${staged.includesMedia ? " O backup inclui a pasta de mídia." : " O backup não inclui mídia; a mídia atual será guardada no backup de segurança e a área de arquivos começará vazia."}` });
    } catch (error) {
      setResult({ kind: "error", text: publicError(error, "Não foi possível validar e preparar a restauração.") });
    } finally { actionInFlight.current = false; setBusy(""); }
  }

  async function runDiagnostic() {
    if (actionInFlight.current) return;
    actionInFlight.current = true;
    setBusy("diagnostic");
    setDiagnosticError("");
    try {
      setDiagnostic(await diagnoseManagedFiles());
    } catch (error) {
      setDiagnostic(null);
      setDiagnosticError(publicError(error, "Não foi possível verificar os arquivos gerenciados."));
    } finally {
      actionInFlight.current = false;
      setBusy("");
    }
  }

  return <div className="page-stack">
    <section className="page-heading"><div><span className="eyebrow">Dados locais</span><h1>Backup, restauração e exportação</h1><p>Administre cópias de segurança, arquivos gerenciados e a exportação estrutural do sistema. Relatórios operacionais ficam na área própria de Relatórios.</p></div></section>
    {result && <div className={`feedback-banner ${result.kind}`} role={result.kind === "error" ? "alert" : "status"}><span>{result.text}</span><button className="icon-button" type="button" onClick={() => setResult(null)} aria-label="Fechar aviso"><Icon name="close" /></button></div>}
    <div className="content-grid">
      <section className="panel"><div className="panel-heading"><h2>Backup completo</h2><p>Cria uma cópia consistente do SQLite, manifest versionado e todos os arquivos gerenciados.</p></div><div className="form-actions"><button type="button" onClick={() => void generate("backup")} disabled={Boolean(busy)}>{busy === "backup" ? "Criando backup..." : "Criar backup completo"}</button></div></section>
      <section className="panel">
      <div className="panel-heading">
      <h2>Exportação portátil</h2>
      <p>Gera JSON estrutural versionado com IDs, relações e metadados. Os binários de fotos e anexos não são incorporados.</p>
      </div>
      <div className="form-actions">
      <button type="button" onClick={() => void generate("json")} disabled={Boolean(busy)}>{busy === "json" ? "Exportando..." : "Exportar JSON"}</button>
      </div>
      </section>
    </div>
    <section className="panel form-panel"><div className="panel-heading"><h2>Preparar restauração</h2><p>Selecione uma pasta de backup completo ou um arquivo meliponario.db legado compatível. A integridade e o schema são validados antes de qualquer troca.</p></div><div className="form-grid"><label className="field full"><span>Backup selecionado</span><input value={restorePath} readOnly placeholder="Nenhum backup selecionado" /></label><div className="workspace-actions field full" aria-label="Selecionar origem da restauração"><button type="button" className="button-secondary" onClick={() => void selectRestoreSource("directory")} disabled={Boolean(busy)}>Selecionar pasta…</button><button type="button" className="button-secondary" onClick={() => void selectRestoreSource("database")} disabled={Boolean(busy)}>Selecionar meliponario.db…</button></div><div className="inline-notice field full" role="status">A restauração preparada só entra em vigor quando o aplicativo for fechado e aberto novamente. Antes da troca, o estado atual recebe um backup de segurança automático.</div><div className="form-actions full"><button type="button" onClick={() => void prepareRestore()} disabled={Boolean(busy) || !restorePath.trim()}>{busy === "restore" ? "Validando..." : "Validar e preparar restauração"}</button></div></div></section>
    <section className="panel files-diagnostic-panel">
      <div className="panel-heading"><h2>Diagnóstico de arquivos</h2><p>Confere se fotos e anexos registrados no SQLite ainda existem no armazenamento gerenciado e aponta arquivos físicos sem registro.</p></div>
      <div className="workspace-actions"><button type="button" className="button-secondary" onClick={() => void runDiagnostic()} disabled={Boolean(busy)}>{busy === "diagnostic" ? "Verificando..." : "Verificar arquivos"}</button></div>
      {diagnosticError && <div className="inline-notice section-gap" role="alert">{diagnosticError}</div>}
      {diagnostic && <div className="files-diagnostic-results section-gap" role="status" aria-live="polite">
        <div className="summary-grid files-summary-grid">
        <div className="summary-item">
        <span>Registrados</span>
        <strong>{diagnostic.expectedFiles}</strong>
        </div>
        <div className="summary-item">
        <span>Encontrados</span>
        <strong>{diagnostic.presentFiles}</strong>
        </div>
        <div className="summary-item">
        <span>Ausentes</span>
        <strong>{diagnostic.missingFiles.length}</strong>
        </div>
        <div className="summary-item">
        <span>Sem registro</span>
        <strong>{diagnostic.orphanFiles.length}</strong>
        </div>
        </div>
        {diagnostic.missingFiles.length === 0 && diagnostic.orphanFiles.length === 0 ? <div className="inline-notice diagnostic-ok">Nenhuma inconsistência de arquivos foi encontrada.</div> : <div className="diagnostic-groups">
          {diagnostic.missingFiles.length > 0 && <div><h3>Arquivos ausentes</h3><ul className="diagnostic-list">{diagnostic.missingFiles.map((item) => <li key={`${item.kind}:${item.recordId}`}><strong>{item.label}</strong><span>{item.kind} · o registro foi preservado</span></li>)}</ul></div>}
          {diagnostic.orphanFiles.length > 0 && <div><h3>Arquivos sem registro</h3><ul className="diagnostic-list">{diagnostic.orphanFiles.map((path) => <li key={path}><strong>{fileName(path)}</strong><span>Arquivo físico não referenciado pelo SQLite</span></li>)}</ul></div>}
        </div>}
      </div>}
    </section>
  </div>;
}

function fileName(path: string) {
  return path.split(/[\\/]/).filter(Boolean).at(-1) || "Arquivo";
}
