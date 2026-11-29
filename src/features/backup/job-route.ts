// Tek örnekli araç diyaloğunun kip yönlendirmesi (Plan 33b): `BackupDialogs` bu saf işlevle hangi diyaloğun açık olduğunu bulur.
import type { ToolDialogMode } from "../explorer/actions";

export type CsvJob = { mode: "csvImport" | "csvExport"; nodeId: string };

export type JobRoute = { backup: string | null; restore: string | null; csv: CsvJob | null };

/** Tam olarak bir alan dolu ya da hepsi `null`. */
export function routeJob(job: { mode: ToolDialogMode; nodeId: string } | null): JobRoute {
  const out: JobRoute = { backup: null, restore: null, csv: null };
  if (job?.mode === "backup") out.backup = job.nodeId;
  else if (job?.mode === "restore") out.restore = job.nodeId;
  else if (job) out.csv = { mode: job.mode, nodeId: job.nodeId };
  return out;
}
