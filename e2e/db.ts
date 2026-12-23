import { execFileSync } from "node:child_process";
import { join } from "node:path";

// An e2e-only fixture (F-I10): writes straight into the throw-away server's database (serve.sh's
// e2e/.tmp/e2e.db) what the app can't be made to do without moving its clock: a decided week, the
// jar's start. Never a production code path.
const DB = join(__dirname, ".tmp", "e2e.db");

export function sql(statement: string) {
  execFileSync("sqlite3", ["-cmd", ".timeout 5000", DB, statement]);
}

/** The user id of a signed-up name. */
export function userId(name: string): string {
  return execFileSync("sqlite3", [DB, `SELECT user_id FROM users WHERE user_name = '${name.replace(/'/g, "''")}'`]).toString().trim();
}

/** The one kept date of a signed-up person's couple. */
export function keptId(name: string): number {
  const q = `SELECT h.id FROM joy_history h JOIN couples c ON c.couple_id = h.couple_id WHERE c.user_0 = '${userId(name)}'`;
  return Number(execFileSync("sqlite3", ["-cmd", ".timeout 5000", DB, q]).toString().trim());
}

/** Puts a 3D keepsake on a date the way the owner's Mac does: the server's own `joy keepsake`. */
export function putKeepsake(date: number, folder: string) {
  const target = process.env.CARGO_TARGET_DIR ?? join(__dirname, "..", "target");
  execFileSync(join(target, "debug", "joy"), ["keepsake", String(date), folder], { env: { ...process.env, DATABASE_URL: `sqlite://${DB}`, JOY_PHOTOS_DIR: join(__dirname, ".tmp", "photos") } });
}
