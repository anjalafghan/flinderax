# joy — security and privacy audit, 10 Nov 2026

Five parallel code reviews (sign-in and sessions; who can see what; public links and headers; input
handling; privacy and data lifecycle) plus passive checks of https://joy.fly.dev. Detailed reports:
`scratchpad/audit/1-auth.md` … `5-privacy.md` (session scratchpad). This file stays local: the repo is public.

## Verdict

No cross-user data leak between accounts was found: every Money, Health, People, check-in, export and
calendar query is scoped to the signed-in user, and Dates to the couple. The production signing key
is **not** one of the keys in git history (checked by fingerprint), so tokens can't be forged.
The real risks were: anyone could sign up, a few ways to freeze or crash the small server, partner
glimpses of surprise slips, secret links in logs, a too-chatty calendar feed, and missing account
controls. All of those are fixed in the security PR. A few items need your decision (below).

## Fixed (security PR, branch fix/security-audit)

| Severity | Finding                                                                           | Fix                                                                     |
| -------- | --------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| High     | Anyone on the internet could register                                             | Sign-up needs the `SIGNUP_CODE` secret; closed when unset               |
| High     | Login limiter kept raw usernames → a 2 MB "username" could exhaust memory         | Hashed, capped keys; long names refused first                           |
| High     | Payee matching was quadratic: one long statement line froze the server            | Linear matching, 200-char cap                                           |
| Medium   | Anyone knowing a username could lock that user out                                | Only failed sign-ins count per username                                 |
| Medium   | Tokens couldn't be revoked; no password change                                    | Token versions; change password; sign out everywhere                    |
| Medium   | Surprise slips readable by the partner on 5 Dates paths                           | One "visible slips" rule everywhere; sealed = 404                       |
| Medium   | Calendar feed sent bank/card names, amounts, health text to the calendar provider | Private by default: "A money task in joy" + link                        |
| Medium   | Secret links (feed tokens, envelope tokens, photo signatures) written to Fly logs | Logs record route templates only                                        |
| Medium   | No Content-Security-Policy                                                        | Strict CSP (verified on every page locally)                             |
| Medium   | "Connect to Joy" could make the server fetch internal hosts                       | Outbound fetch removed (feature obsolete)                               |
| Medium   | Photo uploads could run the 512 MB VM out of memory                               | Shrink before rotate, one decode at a time                              |
| Medium   | No self-service account deletion; admin delete left couple data and photos        | Delete my account (password + typed confirm); full cleanup incl. photos |
| Medium   | Export missed many tables and leaked envelope share tokens                        | Complete export, secrets stripped                                       |
| Medium   | Google Fonts sent every visitor's IP to Google                                    | Fonts self-hosted                                                       |
| Low      | Offline money data left in browser caches after a session expired                 | Purged on every session end; old caches swept                           |
| Low      | Bad tokens echoed library errors; x-forwarded-for trusted; join codes unlimited   | Plain 401; Fly header only, IPv6 /64; 5 joins/min                       |
| Low      | Bank-alert hook parsed 2 MB before checking the key                               | 16 KB limit                                                             |
| Low      | Night photos cached a year; search engines allowed; stray font zip public         | 7-day cache; noindex + Disallow; removed                                |
| Low      | joy-jar redirect had no HSTS                                                      | Added (move PR #19)                                                     |

## Needs your decision

1. **A database file is in the public git history.** An early dev copy of the database was
   committed a dozen times between Feb and Oct 2026. The newest copy holds 2 users' password
   hashes, 4 cards and about 40 card payments with amounts. Removing it means rewriting history
   and force-pushing (e.g. `git filter-repo --path flinderax.db --invert-paths`). It would also be
   wise to change any password that was in use back then. `.env` (key names only seen) and two old
   PASETO keys are also in history. The production key differs, but treat those keys as burned.
2. **Rotate keys anyway (recommended).** The staged secrets from earlier (PASETO_KEY, BACKUP_KEY,
   DATES_URL_KEY in scratchpad/secrets) were never set. BACKUP_KEY also turns on encrypted
   off-site backups. Setting PASETO_KEY signs everyone out once (the security deploy does that
   anyway).
3. **Sign-up code.** After the security deploy, sign-up is closed until you set `SIGNUP_CODE`. Set
   it only when your partner needs to register: `fly secrets set -a joy SIGNUP_CODE=<something>`.
4. **Surprise amounts in the budget.** A surprise's amount still counts in the shared Dates budget
   and your share (its title and day are hidden). Hiding the amount too would make the budget wrong
   until it's revealed. Say if you'd prefer that.
5. **Old joy-jar volume.** It still holds a copy of the data from the move. Delete it once you
   trust the new app (`fly volumes destroy vol_rkgoqokj8d5ml324 -a joy-jar`).

## Still open (lower priority)

- Photos aren't backed up anywhere (only the database is). Local backups on the volume are
  plaintext copies (7 days); off-site needs BACKUP_KEY.
- The envelope (shared date link) tokens never expire.
- Finance-side amounts and many text fields have no upper bound (only your own data is affected).
- The partner can see your total of transactions you categorised as "dates" (settle-up), and
  either partner can record a repayment with no undo.
- Weather lookups send the couple's home midpoint (about 110 m precision) to Open-Meteo.
- The public repo contains personal details (first names, home and office coordinates, monthly
  figures, your username) in code, docs and fixtures, and `load-test.js` has a hard-coded password.

## Done well

Argon2id passwords; signed links checked in constant time with expiry; strong ingest and feed
tokens, hashed at rest; photos re-encoded so GPS is stripped; HSTS, nosniff, frame-deny,
no-referrer, no-store on the API; 5xx bodies hidden; every data route behind the sign-in check.
