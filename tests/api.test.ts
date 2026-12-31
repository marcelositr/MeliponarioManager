import assert from "node:assert/strict";
import test from "node:test";
import {
  deleteBox,
  deleteColony,
  deleteMeliponary,
  deleteSpecies,
  listColonyInspections,
  loadCoreData,
  loadCoreDataPartial,
  loadDashboardStats,
  loadDashboardStatsPartial,
} from "../src/lib/api.ts";
import { completeGenericTask, listBoxOccupancies, listTasks } from "../src/lib/agenda-api.ts";
import { loadDashboardOverview } from "../src/lib/dashboard-api.ts";
import { createFullBackup, exportPortableJson, stageRestore } from "../src/lib/data-api.ts";
import { importMeliponaryAttachment, listMeliponaryAttachments } from "../src/lib/files-api.ts";
import { exportReportCsv, getProductionReport } from "../src/lib/reports-api.ts";
import { analyzeSpeciesCsv, importSpeciesCsv } from "../src/lib/species-import.ts";
import { listTransportReturns } from "../src/lib/transport-api.ts";

// The *-api modules are thin wrappers over Tauri's `invoke`, which resolves
// `window.__TAURI_INTERNALS__.invoke` at call time. Stubbing that one seam
// exercises the real wrapper code (command names, argument mapping, safety
// defaults and the partial-load logic) without a mocking framework.
type InvokeCall = { cmd: string; args: Record<string, unknown> };
type InvokeHandler = (cmd: string, args: Record<string, unknown>) => unknown;

function installInvoke(handler: InvokeHandler): InvokeCall[] {
  const calls: InvokeCall[] = [];
  (globalThis as { window?: unknown }).window = {
    __TAURI_INTERNALS__: {
      invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
        calls.push({ cmd, args });
        return handler(cmd, args);
      },
    },
  };
  return calls;
}

test("loadCoreDataPartial forwards the page to every list command", async () => {
  const calls = installInvoke((cmd) => [`${cmd}-row`]);

  const { value, failures } = await loadCoreDataPartial({ limit: 5, offset: 10 });

  assert.deepEqual(failures, []);
  assert.deepEqual(value, {
    meliponaries: ["list_meliponaries-row"],
    species: ["list_species-row"],
    colonies: ["list_colonies-row"],
    boxes: ["list_boxes-row"],
  });
  assert.deepEqual(
    calls.map(({ cmd }) => cmd).sort(),
    ["list_boxes", "list_colonies", "list_meliponaries", "list_species"],
  );
  for (const call of calls) assert.deepEqual(call.args, { limit: 5, offset: 10 });
});

test("loadCoreDataPartial keeps the fields that loaded when one list fails", async () => {
  const failure = new Error("colonies unavailable");
  installInvoke((cmd) => {
    if (cmd === "list_colonies") throw failure;
    return [];
  });

  const { value, failures } = await loadCoreDataPartial();

  assert.deepEqual(failures, [failure]);
  assert.deepEqual(value.meliponaries, []);
  assert.deepEqual(value.species, []);
  assert.deepEqual(value.boxes, []);
  assert.equal(value.colonies, undefined);
});

test("loadCoreData throws the first failure instead of returning partial data", async () => {
  const speciesFailure = new Error("species unavailable");
  installInvoke((cmd) => {
    if (cmd === "list_species") throw speciesFailure;
    if (cmd === "list_boxes") throw new Error("boxes unavailable");
    return [];
  });

  await assert.rejects(loadCoreData(), (error: unknown) => error === speciesFailure);
});

const summary = { meliponaries: 2, species: 3, colonies: 4, boxes: 5 };

test("loadDashboardStatsPartial merges the summary with every counter", async () => {
  installInvoke((cmd) => (cmd === "get_core_summary" ? summary : 7));

  const { value, failures } = await loadDashboardStatsPartial();

  assert.deepEqual(failures, []);
  assert.equal(value.meliponaries, 2);
  assert.equal(value.colonies, 4);
  assert.equal(value.inspections, 7);
  assert.equal(value.alerts, 7);
});

test("loadDashboardStatsPartial survives a failing summary or counter", async () => {
  const summaryFailure = new Error("summary unavailable");
  const counterFailure = new Error("alerts unavailable");
  installInvoke((cmd) => {
    if (cmd === "get_core_summary") throw summaryFailure;
    if (cmd === "get_alert_count") throw counterFailure;
    return 1;
  });

  const { value, failures } = await loadDashboardStatsPartial();

  assert.deepEqual(failures, [summaryFailure, counterFailure]);
  assert.equal(value.meliponaries, undefined);
  assert.equal(value.alerts, undefined);
  assert.equal(value.inspections, 1);
  assert.equal(value.lifecycle, 1);
});

test("loadDashboardStats throws when any part fails", async () => {
  const failure = new Error("photos unavailable");
  installInvoke((cmd) => {
    if (cmd === "get_inspection_photo_count") throw failure;
    return cmd === "get_core_summary" ? summary : 0;
  });

  await assert.rejects(loadDashboardStats(), (error: unknown) => error === failure);
});

test("destructive wrappers default confirm to false and forward an explicit true", async () => {
  const calls = installInvoke(() => undefined);
  const input = { id: "entity-1", reason: "duplicado" };

  await deleteMeliponary(input);
  await deleteSpecies(input);
  await deleteBox(input);
  await deleteColony(input);
  await deleteColony(input, true);

  assert.deepEqual(calls, [
    { cmd: "delete_meliponary", args: { input, confirm: false } },
    { cmd: "delete_species", args: { input, confirm: false } },
    { cmd: "delete_box", args: { input, confirm: false } },
    { cmd: "delete_colony", args: { input, confirm: false } },
    { cmd: "delete_colony", args: { input, confirm: true } },
  ]);
});

test("stageRestore defaults to no legacy allowance and no confirmation", async () => {
  const calls = installInvoke(() => ({ staged: true }));

  await stageRestore("/backups/full.zip");
  await stageRestore("/backups/legacy.zip", true, true);

  assert.deepEqual(calls, [
    {
      cmd: "stage_restore",
      args: { backupPath: "/backups/full.zip", allowLegacy: false, confirm: false },
    },
    {
      cmd: "stage_restore",
      args: { backupPath: "/backups/legacy.zip", allowLegacy: true, confirm: true },
    },
  ]);
});

test("paged list wrappers flatten limit and offset, undefined without a page", async () => {
  const calls = installInvoke(() => []);

  await listColonyInspections("colony-1", { limit: 20, offset: 40 });
  await listBoxOccupancies("box-1");
  await listTransportReturns("colony-1", { limit: 3 });
  await listMeliponaryAttachments("meliponary-1", { offset: 9 });

  assert.deepEqual(calls, [
    { cmd: "list_colony_inspections", args: { colonyId: "colony-1", limit: 20, offset: 40 } },
    { cmd: "list_box_occupancies", args: { boxId: "box-1", limit: undefined, offset: undefined } },
    { cmd: "list_transport_returns", args: { colonyId: "colony-1", limit: 3, offset: undefined } },
    {
      cmd: "list_meliponary_attachments",
      args: { meliponaryId: "meliponary-1", limit: undefined, offset: 9 },
    },
  ]);
});

test("input-object wrappers pass the payload through under the expected key", async () => {
  const calls = installInvoke(() => undefined);
  const query = { view: "overdue", meliponaryId: "meliponary-1" } as const;
  const attachment = { meliponaryId: "meliponary-1", sourcePath: "/docs/nota.pdf" };
  const reportInput = {
    filter: { startDate: "2026-12-01", endDate: "2026-12-31" },
    speciesId: "species-1",
  };
  const csvInput = {
    kind: "production",
    path: "/exports/producao.csv",
    filter: { startDate: "2026-12-01", endDate: "2026-12-31" },
  } as const;

  await listTasks(query);
  await completeGenericTask("task-1");
  await importMeliponaryAttachment(attachment);
  await getProductionReport(reportInput);
  await exportReportCsv(csvInput);
  await analyzeSpeciesCsv("/imports/especies.csv");
  await importSpeciesCsv("/imports/especies.csv");

  assert.deepEqual(calls, [
    { cmd: "list_tasks", args: { query } },
    { cmd: "complete_generic_task", args: { taskId: "task-1" } },
    { cmd: "import_meliponary_attachment", args: { input: attachment } },
    { cmd: "get_production_report", args: { input: reportInput } },
    { cmd: "export_report_csv", args: { input: csvInput } },
    { cmd: "analyze_species_csv", args: { sourcePath: "/imports/especies.csv" } },
    { cmd: "import_species_csv", args: { sourcePath: "/imports/especies.csv" } },
  ]);
});

test("no-argument wrappers invoke their command and return the backend value", async () => {
  const sentinel = { ok: true };
  const calls = installInvoke(() => sentinel);

  assert.equal(await loadDashboardOverview(), sentinel);
  assert.equal(await createFullBackup(), sentinel);
  assert.equal(await exportPortableJson(), sentinel);

  assert.deepEqual(calls, [
    { cmd: "get_dashboard_overview", args: {} },
    { cmd: "create_full_backup", args: {} },
    { cmd: "export_portable_json", args: {} },
  ]);
});
