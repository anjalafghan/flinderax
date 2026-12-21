# Backups

## Where they live

Backups are made on the owner's MacBook, not on the server. The server keeps no copy of its own
and offers nothing over the internet for backing up (no backup route, no token). Fly's daily
volume snapshots stay on as a second layer.

- **Database:** `~/joy-backups/db/next-YYYY-MM-DD.db`, one a day, the newest 30 kept.
- **Photos:** `~/joy-backups/photos/<couple id>/<file>`, the same layout as the volume
  (`/data/joy-photos`). A photo's name is never reused, so each file is fetched once; nothing in
  `photos/` is ever deleted by the job.
- **Log:** `~/Library/Logs/joy-backup.log`, one line per run (`<ISO time> ok: ...` or
  `failed: <reason>`), plus the last week's server-error counts after an `ok`.

## How a run works

`scripts/pull-backup.sh <folder>` uses flyctl's own sign-in (`fly auth login`, kept in `~/.fly`):

1. Wakes the app (`/healthz`).
2. `fly ssh console` runs `joy snapshot /tmp/joy-snapshot.db` on the machine through the image's
   entrypoint, so it runs as the `joy` user and leaves nothing root-owned beside the database. The
   command writes a `VACUUM INTO` copy of the live database (taken while the app keeps serving),
   checks it with `PRAGMA integrity_check` and fsyncs it.
3. `fly ssh sftp get` fetches it into `db/.next-YYYY-MM-DD.db.part`, the remote file is removed,
   the copy is checked again here, then renamed to `next-YYYY-MM-DD.db`.
4. Lists the photo files on the volume (`find`, with sizes) and fetches only the new or changed
   ones. Names with `..`, a leading `/` or more than one folder level are ignored.
5. Prints `joy errors --days 7`: 5xx and panic counts per day and route template, from the
   `server_errors` table (30 days kept; details are in `fly logs`).

Both `joy` commands only read the database named by `DATABASE_URL` (or `JOY_DB_FILE`): they need no
login key or other secret, run no migration and never create a database.

- `joy snapshot <path>`: a consistent, checked copy of the live database.
- `joy errors [--days N]`: the error counts (default 7, at most 30).

## The daily job on your Mac

A launchd agent, `dev.joy.backup`, runs at 10:30 every day; launchd runs a missed run after the
Mac wakes. It runs copies of the scripts kept in `~/Library/Application Support/joy-backup`, never
the repo (a background job cannot read `~/Documents`).

```sh
fly auth login                       # once, if flyctl is not signed in
bash scripts/backup-job/install.sh   # --dest DIR for another folder, --uninstall to remove it
```

The installer refuses to continue unless `fly` is on PATH and signed in, and writes the folder
`fly` is in into the job's PATH. Running it again refreshes the copies after the scripts change.

To check it: `tail ~/Library/Logs/joy-backup.log` (the newest line should be today's `ok`), and
`ls ~/joy-backups/db`. To run it now: `bash ~/Library/Application\ Support/joy-backup/joy-backup.sh`.
If runs fail with a sign-in error, run `fly auth login` again.

By hand, without the job: `bash scripts/pull-backup.sh ~/joy-backups`. For the two commands alone:

```sh
fly ssh console -a joy -C "env DATABASE_URL=sqlite:///data/next.db /usr/local/bin/docker-entrypoint.sh errors --days 7"
```

## Check a copy (safe, scratch only)

```sh
scripts/restore-drill.sh ~/joy-backups/db/next-YYYY-MM-DD.db
```

It copies the file to a temp folder, then runs `integrity_check`, `SELECT 1` (what `/healthz`
runs), compares applied migrations with `migrations/`, prints row counts and checks foreign keys.
It never touches Fly or a running database. Run it now and then on a real copy, and after any
change to the backup scripts or the `snapshot` command.

## Restoring production

Use this when the live database is damaged or a bad write has to be undone. The copy you restore
loses everything written after it was taken, so pick the newest good one.

1. **Pick a copy.** The newest good file in `~/joy-backups/db/` (or take a fresh one first with
   `bash scripts/pull-backup.sh ~/joy-backups`, if the app still runs). If the volume itself is
   gone, Fly's own volume snapshots are the other source (`fly volumes snapshots list`).
2. **Check it with the drill.** `scripts/restore-drill.sh ~/joy-backups/db/next-YYYY-MM-DD.db`. Stop
   here if it fails and try an older copy. The drill works on a scratch copy and never touches Fly.
3. **Stage it on the volume, beside the live file.** While a machine is up:
   `fly ssh sftp shell -a joy`, then `put ~/joy-backups/db/next-YYYY-MM-DD.db /data/next-restore.db`. This does not touch the
   running database. (Check the size with `ls -l /data` afterwards.)
4. **Stop the app so nothing writes.** `fly machine list -a joy` for the machine id, then
   `fly machine stop <id> -a joy`.
5. **Swap the file and remove the stale WAL.** With the app stopped, on the volume:
   `mv /data/next.db /data/next.db.bad`, `mv /data/next-restore.db /data/next.db`,
   `rm -f /data/next.db-wal /data/next.db-shm`. (The live file is `/data/next.db`; `/data/joy-app.db`
   is the old app's frozen file, kept only for the rollback: never restore into it.) The old WAL must go: replayed over the restored
   file it would corrupt it. Keep the `.bad` file until you are sure.
   *Uncertain:* a stopped machine has no shell, so this step needs a way to reach the volume while the
   app is not running. The usual route is a one-off machine that mounts `joy_data`
   (`fly machine run <image> --volume joy_data:/data -a joy`, with an image that has a shell, then
   `fly ssh console` into it and stop it afterwards); check the current `fly machine run` flags before
   relying on this. If that is not workable, do steps 5 and 6 on the running machine and restart it
   immediately: `fly ssh console -a joy`, run the three commands, `exit`, then
   `fly machine restart <id> -a joy`.
6. **Start.** `fly machine start <id> -a joy` (after a one-off machine, stop that one first so two
   machines never share the volume). The app applies any migrations newer than the copy at start.
7. **Verify.** `curl -fsS https://joy.fly.dev/healthz` (it runs `SELECT 1`), then sign in and look at the
   dashboard and the Dates page. If they look right, delete `/data/next.db.bad` later.

## After a restore: things to know

- **Secrets are not in the database.** `PASETO_KEY` (login tokens) and `DATES_URL_KEY` (photo,
  calendar and envelope links; without it the key derives from `PASETO_KEY`) are Fly secrets. If a
  secret is missing or changed, everyone is signed out (`PASETO_KEY`) or every signed link already
  sent stops working (`DATES_URL_KEY`). Set the same values as before; also `PUSH_RUN_TOKEN`
  for the scheduled notifications.
- **Photos are files, not rows.** `JOY_PHOTOS_DIR` (`/data/joy-photos`) is on the volume and is not
  part of the SQLite copy. They are in `~/joy-backups/photos/<couple id>/`; put them back with
  `fly ssh sftp shell -a joy` (`put -r`) into `/data/joy-photos/`, then make them the `joy` user's:
  `fly ssh console -a joy -C "chown -R joy:joy /data/joy-photos"` (the entrypoint also does this at
  every start).
- **`unrecognized_alerts` keeps 30 days.** Bank texts the parser could not read are purged after 30
  days on the next ingest. A restored copy holds only those it had at snapshot time, and older rows
  in it are purged again once a text arrives. Anything received after the snapshot is lost; texts
  from that window may be re-sent from the phone if still needed.
- **Idempotency keys and offline outboxes.** Writes after the snapshot are gone; a client outbox
  replaying a request whose key predates the snapshot will simply be applied again.
- **Push subscriptions** are in the database; browsers keep their end, so notifications resume.
