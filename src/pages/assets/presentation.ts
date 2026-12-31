// Shared helpers live in src/lib/presentation (finding 38); re-exported
// here so asset screens keep a single local import surface.
export {
  maintenanceLabel,
  maintenanceTypes,
  normalizeDateTime,
  toInputDateTime,
} from "../../lib/presentation";

export function formatBytes(value: number) {
  if (value < 1024) return `${value} B`;
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${(value / (1024 * 1024)).toFixed(1)} MB`;
}

export function fileNameFromPath(value: string) {
  return value.split(/[\\/]/).filter(Boolean).pop() || "Arquivo selecionado";
}
