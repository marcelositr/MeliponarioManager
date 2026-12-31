// Shared helpers live in src/lib/presentation (finding 38); re-exported
// here so movement screens keep a single local import surface.
export {
  documentLabel,
  movementLabel,
  normalizeDateTime,
  toInputDateTime,
} from "../../lib/presentation";

export function DocumentTypeOptions() {
  return <>
    <option value="gta">GTA</option>
    <option value="authorization">Autorização</option>
    <option value="invoice">Nota fiscal</option>
    <option value="receipt">Recibo</option>
    <option value="declaration">Declaração</option>
    <option value="protocol">Protocolo</option>
    <option value="certificate">Certificado</option>
    <option value="other">Outro</option>
  </>;
}
