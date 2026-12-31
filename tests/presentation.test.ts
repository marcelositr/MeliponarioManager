import assert from "node:assert/strict";
import test from "node:test";
import {
  alertTypeLabel,
  boxStatusLabel,
  colonyStatusLabel,
  documentLabel,
  errorCode,
  formatDateTimeBr,
  linkedFactLabel,
  maintenanceLabel,
  maintenanceTypes,
  movementLabel,
  normalizeDateTime,
  priorityLabel,
  productLabel,
  productOptions,
  publicError,
  recommendedActionLabel,
  severityLabel,
  strengthLabel,
  strengthOptions,
  toInputDateTime,
} from "../src/lib/presentation.ts";

test("formatDateTimeBr renders persisted timestamps as dd/mm/yyyy hh:mm", () => {
  assert.equal(formatDateTimeBr("2026-12-31 17:05:09"), "31/12/2026 17:05");
  assert.equal(formatDateTimeBr("2026-01-02T03:04:05"), "02/01/2026 03:04");
  assert.equal(formatDateTimeBr("2026-01-02 03:04"), "02/01/2026 03:04");
  assert.equal(formatDateTimeBr("2026-01-02T03:04:05.123"), "02/01/2026 03:04");
});

test("formatDateTimeBr shows a dash for missing values and passes unknown shapes through", () => {
  assert.equal(formatDateTimeBr(null), "—");
  assert.equal(formatDateTimeBr(undefined), "—");
  assert.equal(formatDateTimeBr(""), "—");
  assert.equal(formatDateTimeBr("2026-12-31"), "2026-12-31");
  assert.equal(formatDateTimeBr("not a date"), "not a date");
});

test("normalizeDateTime converts datetime-local values to the canonical persisted form", () => {
  assert.equal(normalizeDateTime("2026-12-31T17:05"), "2026-12-31 17:05:00");
  assert.equal(normalizeDateTime("2026-12-31T17:05:09"), "2026-12-31 17:05:09");
  assert.equal(normalizeDateTime("2026-12-31 17:05"), "2026-12-31 17:05:00");
  assert.equal(normalizeDateTime(""), undefined);
  assert.equal(normalizeDateTime(undefined), undefined);
});

test("toInputDateTime is the inverse of normalizeDateTime for minute precision", () => {
  assert.equal(toInputDateTime("2026-12-31 17:05:09"), "2026-12-31T17:05");
  assert.equal(normalizeDateTime(toInputDateTime("2026-12-31 17:05:00")), "2026-12-31 17:05:00");
});

test("errorCode accepts only the structured IPC codes", () => {
  for (const code of ["validation", "not_found", "database", "operation", "legacy_confirmation_required"]) {
    assert.equal(errorCode({ code, message: "x" }), code);
  }
  assert.equal(errorCode({ code: "unknown_code", message: "x" }), null);
  assert.equal(errorCode({ code: 42, message: "x" }), null);
  assert.equal(errorCode({ message: "x" }), null);
  assert.equal(errorCode(new Error("boom")), null);
  assert.equal(errorCode("validation"), null);
  assert.equal(errorCode(null), null);
  assert.equal(errorCode(undefined), null);
});

test("publicError shows the backend wording for domain errors", () => {
  assert.equal(
    publicError({ code: "validation", message: "Nome já existe." }),
    "Nome já existe.",
  );
  assert.equal(
    publicError({ code: "not_found", message: "Colônia não encontrada." }, "fallback"),
    "Colônia não encontrada.",
  );
  assert.equal(
    publicError({ code: "legacy_confirmation_required", message: "Confirme para continuar." }),
    "Confirme para continuar.",
  );
});

test("publicError never leaks database or unstructured errors", () => {
  const fallback = "Não foi possível concluir a operação.";
  assert.equal(
    publicError({ code: "database", message: "sqlite error at /home/user/app.db" }),
    fallback,
  );
  assert.equal(publicError("/home/user/app.db is locked"), fallback);
  assert.equal(publicError(new Error("disk full at /home/user")), fallback);
  assert.equal(publicError(null), fallback);
  assert.equal(publicError(undefined, "Tente de novo."), "Tente de novo.");
});

test("publicError falls back when a domain error carries no usable message", () => {
  assert.equal(publicError({ code: "operation" }, "fallback"), "fallback");
  assert.equal(publicError({ code: "operation", message: "   " }, "fallback"), "fallback");
  assert.equal(publicError({ code: "operation", message: 42 }, "fallback"), "fallback");
});

test("linkedFactLabel names each fact type and defaults for missing or unknown types", () => {
  assert.equal(linkedFactLabel("inspection"), "Inspeção vinculada");
  assert.equal(linkedFactLabel("feeding"), "Alimentação vinculada");
  assert.equal(linkedFactLabel("maintenance"), "Manutenção vinculada");
  assert.equal(linkedFactLabel("production"), "Produção vinculada");
  assert.equal(linkedFactLabel("event"), "Evento vinculado");
  assert.equal(linkedFactLabel(null), "Registro operacional vinculado");
  assert.equal(linkedFactLabel(undefined), "Registro operacional vinculado");
  assert.equal(linkedFactLabel("division"), "Registro operacional vinculado");
});

test("severity and priority labels degrade to the least alarming wording", () => {
  assert.equal(severityLabel("critical"), "Crítico");
  assert.equal(severityLabel("attention"), "Atenção");
  assert.equal(severityLabel("info"), "Informativo");
  assert.equal(severityLabel("whatever"), "Informativo");
  assert.equal(priorityLabel("critical"), "Crítica");
  assert.equal(priorityLabel("attention"), "Atenção");
  assert.equal(priorityLabel("normal"), "Normal");
  assert.equal(priorityLabel("whatever"), "Normal");
});

test("alert and recommended-action labels cover the known kinds", () => {
  assert.equal(alertTypeLabel("inspection_due"), "Inspeção pendente");
  assert.equal(alertTypeLabel("feeding_due"), "Alimentação pendente");
  assert.equal(alertTypeLabel("maintenance_due"), "Manutenção pendente");
  assert.equal(alertTypeLabel("weak_colony"), "Colônia fraca");
  assert.equal(alertTypeLabel("new_kind"), "new_kind");
  assert.equal(recommendedActionLabel("register_feeding"), "Registrar alimentação");
  assert.equal(recommendedActionLabel("register_maintenance"), "Registrar manutenção");
  assert.equal(recommendedActionLabel("register_inspection"), "Registrar inspeção");
  assert.equal(recommendedActionLabel("anything_else"), "Registrar inspeção");
});

test("colony and box status labels pass unknown statuses through", () => {
  assert.equal(colonyStatusLabel("active"), "Ativa");
  assert.equal(colonyStatusLabel("weak"), "Fraca (legado)");
  assert.equal(colonyStatusLabel("recovering"), "Em recuperação (legado)");
  assert.equal(colonyStatusLabel("lost"), "Perdida");
  assert.equal(colonyStatusLabel("inactive"), "Inativa");
  assert.equal(colonyStatusLabel("transferred"), "Transferida");
  assert.equal(colonyStatusLabel("archived"), "archived");
  assert.equal(boxStatusLabel("active"), "Ativa");
  assert.equal(boxStatusLabel("maintenance"), "Manutenção");
  assert.equal(boxStatusLabel("retired"), "Aposentada");
  assert.equal(boxStatusLabel("stored"), "stored");
});

test("strengthLabel resolves known strengths and honors the unknown label", () => {
  assert.equal(strengthLabel("strong"), "Forte");
  assert.equal(strengthLabel("medium"), "Média");
  assert.equal(strengthLabel("weak"), "Fraca");
  assert.equal(strengthLabel("unknown"), "Não avaliada");
  assert.equal(strengthLabel(null), "Não avaliada");
  assert.equal(strengthLabel(undefined, "Sem avaliação"), "Sem avaliação");
  assert.equal(strengthLabel("unknown", "Sem avaliação"), "Sem avaliação");
  assert.equal(strengthLabel("huge"), "huge");
});

test("product, maintenance, document and movement labels resolve and pass through", () => {
  assert.equal(productLabel("honey"), "Mel");
  assert.equal(productLabel("propolis"), "Própolis");
  assert.equal(productLabel("other"), "Outro produto");
  assert.equal(productLabel("royal_jelly"), "royal_jelly");
  assert.equal(maintenanceLabel("cleaning"), "Limpeza");
  assert.equal(maintenanceLabel("waterproofing"), "Impermeabilização");
  assert.equal(maintenanceLabel("inspection"), "Revisão da caixa");
  assert.equal(maintenanceLabel("painting"), "Pintura");
  assert.equal(documentLabel("gta"), "GTA");
  assert.equal(documentLabel("authorization"), "Autorização");
  assert.equal(documentLabel("invoice"), "Nota fiscal");
  assert.equal(documentLabel("other"), "Outro");
  assert.equal(documentLabel("passport"), "passport");
  assert.equal(movementLabel("internal_transfer"), "Transferência interna");
  assert.equal(movementLabel("external_transfer"), "Transferência externa");
  assert.equal(movementLabel("temporary_transport"), "Transporte temporário");
});

test("option lists have unique keys and agree with their label helpers", () => {
  for (const options of [strengthOptions, productOptions, maintenanceTypes]) {
    const keys = options.map(([key]) => key);
    assert.equal(new Set(keys).size, keys.length);
  }
  for (const [key, label] of strengthOptions) assert.equal(strengthLabel(key), label);
  for (const [key, label] of productOptions) assert.equal(productLabel(key), label);
  for (const [key, label] of maintenanceTypes) assert.equal(maintenanceLabel(key), label);
});
