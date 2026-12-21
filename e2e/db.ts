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
