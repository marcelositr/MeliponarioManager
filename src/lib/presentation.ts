// Shared presentation helpers (finding 38): date/time conversion and
// domain labels live here once instead of being redefined per page.
// Visible text stays in Portuguese; identifiers stay in English.

export function formatDateTimeBr(value?: string | null) {
  if (!value) return "—";
  const normalized = value.replace("T", " ").slice(0, 19);
  const match = normalized.match(/^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2})(?::\d{2})?$/);
  if (!match) return value;
  const [, year, month, day, hour, minute] = match;
  return `${day}/${month}/${year} ${hour}:${minute}`;
}

/** `datetime-local` input value -> canonical persisted `YYYY-MM-DD HH:MM:SS`. */
export function normalizeDateTime(value?: string) {
  if (!value) return undefined;
  const normalized = value.replace("T", " ");
  return normalized.length === 16 ? `${normalized}:00` : normalized;
}

/** Canonical persisted timestamp -> `datetime-local` input value. */
export function toInputDateTime(value: string) {
  return value.replace(" ", "T").slice(0, 16);
}

// Finding 35: the backend emits structured IPC errors
// `{ code, message }` with a stable code. The UI translates by code and
// never displays a raw error string, so internal paths or driver
// details cannot leak through a message heuristic. Domain messages
// (validation / not-found / operation / legacy confirmation) keep the
// backend's Portuguese wording; database failures and anything
// unstructured collapse to the caller's contextual fallback.
export type IpcErrorCode =
  | "validation"
  | "not_found"
  | "database"
  | "operation"
  | "legacy_confirmation_required";

const ipcErrorCodes: ReadonlySet<string> = new Set([
  "validation",
  "not_found",
  "database",
  "operation",
  "legacy_confirmation_required",
]);

export function errorCode(error: unknown): IpcErrorCode | null {
  if (!error || typeof error !== "object") return null;
  const code = (error as { code?: unknown }).code;
  return typeof code === "string" && ipcErrorCodes.has(code)
    ? (code as IpcErrorCode)
    : null;
}

export function publicError(error: unknown, fallback = "Não foi possível concluir a operação.") {
  const code = errorCode(error);
  if (!code || code === "database") return fallback;
  const message = (error as { message?: unknown }).message;
  return typeof message === "string" && message.trim() ? message : fallback;
}

export function linkedFactLabel(type?: string | null) {
  if (!type) return "Registro operacional vinculado";
  const labels: Record<string, string> = {
    inspection: "Inspeção vinculada",
    feeding: "Alimentação vinculada",
    maintenance: "Manutenção vinculada",
    production: "Produção vinculada",
    event: "Evento vinculado",
  };
  return labels[type] ?? "Registro operacional vinculado";
}

export function severityLabel(value: string) {
  return value === "critical" ? "Crítico" : value === "attention" ? "Atenção" : "Informativo";
}

export function alertTypeLabel(value: string) {
  const labels: Record<string, string> = {
    inspection_due: "Inspeção pendente",
    feeding_due: "Alimentação pendente",
    maintenance_due: "Manutenção pendente",
    weak_colony: "Colônia fraca",
  };
  return labels[value] || value;
}

export function recommendedActionLabel(value: string) {
  if (value === "register_feeding") return "Registrar alimentação";
  if (value === "register_maintenance") return "Registrar manutenção";
  return "Registrar inspeção";
}

export function colonyStatusLabel(value: string) {
  const labels: Record<string, string> = {
    active: "Ativa",
    weak: "Fraca (legado)",
    recovering: "Em recuperação (legado)",
    lost: "Perdida",
    inactive: "Inativa",
    transferred: "Transferida",
  };
  return labels[value] || value;
}

export function boxStatusLabel(value: string) {
  const labels: Record<string, string> = {
    active: "Ativa",
    maintenance: "Manutenção",
    retired: "Aposentada",
  };
  return labels[value] || value;
}

export const strengthOptions = [
  ["strong", "Forte"],
  ["medium", "Média"],
  ["weak", "Fraca"],
  ["unknown", "Não avaliada"],
] as const;

export function strengthLabel(value?: string | null, unknownLabel = "Não avaliada") {
  if (!value || value === "unknown") return unknownLabel;
  return strengthOptions.find(([key]) => key === value)?.[1] || value;
}

export const productOptions = [
  ["honey", "Mel"],
  ["pollen", "Pólen"],
  ["propolis", "Própolis"],
  ["wax", "Cera"],
  ["cerumen", "Cerume"],
  ["other", "Outro produto"],
] as const;

export function productLabel(value: string) {
  return productOptions.find(([key]) => key === value)?.[1] || value;
}

export const maintenanceTypes = [
  ["cleaning", "Limpeza"],
  ["repair", "Reparo"],
  ["painting", "Pintura"],
  ["waterproofing", "Impermeabilização"],
  ["roof", "Cobertura"],
  ["entrance", "Entrada"],
  ["internal_structure", "Estrutura interna"],
  ["inspection", "Revisão da caixa"],
  ["other", "Outro"],
] as const;

export function maintenanceLabel(value: string) {
  return maintenanceTypes.find(([key]) => key === value)?.[1] || value;
}

export function movementLabel(value: string) {
  return value === "internal_transfer"
    ? "Transferência interna"
    : value === "external_transfer"
      ? "Transferência externa"
      : "Transporte temporário";
}

export function documentLabel(value: string) {
  const labels: Record<string, string> = {
    gta: "GTA",
    authorization: "Autorização",
    invoice: "Nota fiscal",
    receipt: "Recibo",
    declaration: "Declaração",
    protocol: "Protocolo",
    certificate: "Certificado",
    other: "Outro",
  };
  return labels[value] || value;
}

export function priorityLabel(value: string) {
  return value === "critical" ? "Crítica" : value === "attention" ? "Atenção" : "Normal";
}
