import assert from "node:assert/strict";
import test from "node:test";
import {
  defaultReportPeriod,
  formatBrl,
  formatReportNumber,
  nextReportTabIndex,
  reportFilename,
  sanitizeReportFilename,
} from "../src/lib/report-presentation.ts";

test("report tabs wrap with horizontal arrow keys", () => {
  assert.equal(nextReportTabIndex(0, "ArrowRight", 6), 1);
  assert.equal(nextReportTabIndex(5, "ArrowRight", 6), 0);
  assert.equal(nextReportTabIndex(5, "ArrowLeft", 6), 4);
  assert.equal(nextReportTabIndex(0, "ArrowLeft", 6), 5);
});

test("report tabs support Home and End", () => {
  assert.equal(nextReportTabIndex(3, "Home", 6), 0);
  assert.equal(nextReportTabIndex(2, "End", 6), 5);
});

test("report tab navigation ignores unrelated or invalid input", () => {
  assert.equal(nextReportTabIndex(2, "Tab", 6), null);
  assert.equal(nextReportTabIndex(-1, "ArrowRight", 6), null);
  assert.equal(nextReportTabIndex(6, "ArrowLeft", 6), null);
  assert.equal(nextReportTabIndex(0, "ArrowRight", 0), null);
});

test("default report period runs from the first of the month to today", () => {
  assert.deepEqual(defaultReportPeriod(new Date(2026, 11, 31)), {
    startDate: "2026-12-01",
    endDate: "2026-12-31",
  });
  assert.deepEqual(defaultReportPeriod(new Date(2026, 0, 5)), {
    startDate: "2026-01-01",
    endDate: "2026-01-05",
  });
  assert.deepEqual(defaultReportPeriod(new Date(2026, 1, 1)), {
    startDate: "2026-02-01",
    endDate: "2026-02-01",
  });
});

test("report filename sanitization strips accents, unsafe characters and spacing", () => {
  assert.equal(sanitizeReportFilename("Produção de Mel"), "producao-de-mel");
  assert.equal(sanitizeReportFilename('relatório: "custos"/2026'), "relatorio-custos-2026");
  assert.equal(sanitizeReportFilename("  agenda   --  tarefas  "), "agenda-tarefas");
  assert.equal(sanitizeReportFilename("a<b>c|d?e*f\\g"), "a-b-c-d-e-f-g");
  assert.equal(sanitizeReportFilename("çãõé"), "caoe");
  assert.equal(sanitizeReportFilename("///"), "");
});

test("report filename joins kind, context and period with a csv extension", () => {
  assert.equal(
    reportFilename("producao", "2026-12-01", "2026-12-31"),
    "producao-2026-12-01-a-2026-12-31.csv",
  );
  assert.equal(
    reportFilename("producao", "2026-12-01", "2026-12-31", "Meliponário Central"),
    "producao-meliponario-central-2026-12-01-a-2026-12-31.csv",
  );
  assert.equal(
    reportFilename("custos", "2026-01-01", "2026-01-31", ""),
    "custos-2026-01-01-a-2026-01-31.csv",
  );
});

test("report numbers use pt-BR grouping with at most three fraction digits", () => {
  assert.equal(formatReportNumber(1234.5678), "1.234,568");
  assert.equal(formatReportNumber(42), "42");
  assert.equal(formatReportNumber(0.5), "0,5");
  assert.equal(formatReportNumber(-1234.5), "-1.234,5");
});

test("report currency formats as Brazilian real", () => {
  // Intl separates the symbol with a non-breaking space; normalize it so the
  // assertion pins the digits, grouping and symbol, not the space flavor.
  const normalize = (value: string) => value.replace(/\u00A0/g, " ");
  assert.equal(normalize(formatBrl(1234.5)), "R$ 1.234,50");
  assert.equal(normalize(formatBrl(0)), "R$ 0,00");
});
