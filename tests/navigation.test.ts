import assert from "node:assert/strict";
import test from "node:test";
import { reconcileManualMeliponaryChange, toNavigationIntent } from "../src/lib/navigation.ts";

test("a bare view name becomes an intent with only that view", () => {
  assert.deepEqual(toNavigationIntent("agenda"), { view: "agenda" });
  assert.deepEqual(toNavigationIntent("reports"), { view: "reports" });
});

test("a full intent passes through unchanged, keeping every target field", () => {
  const intent = {
    view: "colonies",
    taskId: "task-1",
    colonyId: "colony-1",
    boxId: "box-1",
    meliponaryId: "meliponary-1",
    action: "open",
  } as const;

  assert.equal(toNavigationIntent(intent), intent);
});

test("manual meliponary change keeps the view and drops stale deep-link targets", () => {
  const reconciled = reconcileManualMeliponaryChange({
    view: "agenda",
    taskId: "task-1",
    colonyId: "colony-1",
    boxId: "box-1",
    meliponaryId: "meliponary-1",
    action: "create",
  });

  assert.deepEqual(reconciled, { view: "agenda" });
});

test("manual meliponary change does not mutate the original intent", () => {
  const intent = { view: "boxes", boxId: "box-1", action: "open" } as const;

  reconcileManualMeliponaryChange(intent);

  assert.deepEqual(intent, { view: "boxes", boxId: "box-1", action: "open" });
});
