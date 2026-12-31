import type { ScheduledTask, TaskType, TaskView } from "../../lib/agenda-types";

// Shared helpers live in src/lib/presentation (finding 38); re-exported
// here so agenda screens keep a single local import surface.
export {
  normalizeDateTime,
  priorityLabel,
  toInputDateTime,
} from "../../lib/presentation";

export const views: Array<[TaskView, string]> = [
  ["pending", "Pendentes"],
  ["overdue", "Atrasadas"],
  ["today", "Hoje"],
  ["upcoming", "Próximas"],
  ["completed", "Concluídas"],
  ["cancelled", "Canceladas"],
  ["rescheduled", "Reagendadas"],
  ["skipped", "Ignoradas"],
  ["all", "Todas"],
];

export const taskTypes: Array<[TaskType, string]> = [
  ["inspection", "Inspeção"],
  ["feeding", "Alimentação"],
  ["maintenance", "Manutenção"],
  ["generic", "Genérica"],
];

export function AgendaStat({ label, value, attention = false, onClick }: { label: string; value: number; attention?: boolean; onClick: () => void }) {
  return <button type="button" className={attention ? "stat-card attention stat-button" : "stat-card stat-button"} onClick={onClick}><span>{label}</span><strong>{value}</strong></button>;
}

export function taskTypeLabel(value: TaskType) {
  return taskTypes.find(([key]) => key === value)?.[1] || value;
}

export function statusLabel(value: ScheduledTask["status"]) {
  const labels = {
    pending: "Pendente",
    completed: "Concluída",
    cancelled: "Cancelada",
    rescheduled: "Reagendada",
    skipped: "Ignorada",
  };
  return labels[value];
}

export function viewLabel(value: TaskView) {
  return views.find(([key]) => key === value)?.[1] || "Agenda";
}
