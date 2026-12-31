import { invoke } from "@tauri-apps/api/core";
import type { GeneratedArtifact, RestoreStageResult } from "../data-types";

export const createFullBackup = () => invoke<GeneratedArtifact>("create_full_backup");
export const exportPortableJson = () => invoke<GeneratedArtifact>("export_portable_json");
export const generateManagementReport = () => invoke<GeneratedArtifact>("generate_management_report");
// Finding 9: the backend refuses to stage a restore without explicit
// confirmation; callers only pass `confirm: true` after the user approves
// the confirmation dialog.
export const stageRestore = (backupPath: string, allowLegacy = false, confirm = false) =>
  invoke<RestoreStageResult>("stage_restore", { backupPath, allowLegacy, confirm });
