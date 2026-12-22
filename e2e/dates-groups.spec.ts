import { expect, test } from "./fixtures";
import { register, startJar, uniqueName } from "./helpers";

// A statement fills in each payment's UPI note; two "DATE FOOD" payments on days in a row become one
// "Was this one date?" question on Money, and "Yes, one date" makes a date in Kept that cost their sum.
// Everything here is synthetic: payee, VPA, references and round amounts.

const IST = "Asia/Kolkata";
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** The day `back` days ago in India. */
function daysAgo(back: number) {
  const d = new Date(Date.now() - back * 86_400_000);
  const [y, m, day] = new Intl.DateTimeFormat("en-CA", { timeZone: IST, year: "numeric", month: "2-digit", day: "2-digit" }).format(d).split("-").map(Number);
  return { y: y!, m: m!, day: day!, mon: MONTHS[m! - 1]!, slash: `${String(day).padStart(2, "0")}/${String(m).padStart(2, "0")}/${String(y! % 100).padStart(2, "0")}` };
}

/** The bank's Delimited export (the layout the server's tests use): a blank line, the header, then rows. */
const HEADER = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n";

/** One UPI debit of `rupees` to the example cafe, with the person's own note. */
function line(day: string, reference: string, note: string, rupees: string, closing: string) {
  return `${day},UPI-CAFE EXAMPLE-cafe.example@okbank-EXMP0000001-${reference}-${note},${day},${rupees},,0000${reference},${closing}`;
}

test("a statement's DATE notes become one date, linked in Kept with its cost", async ({ page, partner }) => {
  // Dates exist once a jar is started and the partner has joined it.
  await register(page, uniqueName("groups"));
  await startJar(page);
  const invite = await page.request.post("/api/couple/invite", { headers: { "X-Joy": "1" } });
  expect(invite.ok(), await invite.text()).toBe(true);
  const { code } = (await invite.json()) as { code: string };
  await register(partner, uniqueName("groupsb"));
  const joined = await partner.request.post("/api/couple/join", { data: { code }, headers: { "X-Joy": "1" } });
  expect(joined.ok(), await joined.text()).toBe(true);

  const made = await page.request.post("/api/account/create", {
    data: { name: "Example Bank", kind: "bank", role: "spending", last_4_digits: "1111", balance: "10,000" },
    headers: { "X-Joy": "1" },
  });
  expect(made.ok(), await made.text()).toBe(true);

  const booking = daysAgo(17);
  const first = daysAgo(3);
  const second = daysAgo(2);
  const statement =
    HEADER +
    [
      line(booking.slash, "612345670000", "DATE BOOKING", "4012.23", "10000.00"),
      line(first.slash, "612345670001", "DATE FOOD", "4000.00", "6000.00"),
      line(second.slash, "612345670002", "DATE FOOD", "1500.00", "4500.00"),
    ].join("\r\n");

  await page.goto("/money/accounts");
  const panel = page.locator('section[aria-labelledby="statement-h"]');
  await expect(panel.getByRole("option", { name: "Example Bank" })).toBeAttached();
  await panel.getByLabel("Statement file").setInputFiles({ name: "statement.txt", mimeType: "text/plain", buffer: Buffer.from(statement) });
  const [uploaded] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/ingest/statement/upload")),
    panel.getByRole("button", { name: "Import" }).click(),
  ]);
  expect(uploaded.ok(), await uploaded.text()).toBe(true);
  expect(uploaded.request().headers()["idempotency-key"]).toBeTruthy();
  await expect(panel.getByText("3 new, 0 matched to bank texts, 0 already here")).toBeVisible();
  await expect(panel.getByText("3 notes added, 3 filed as Dates by their note")).toBeVisible();

  // The two payments are asked about as one date.
  const days = first.mon === second.mon ? `${first.day}–${second.day} ${second.mon}` : `${first.day} ${first.mon} – ${second.day} ${second.mon}`;
  await page.goto("/money");
  const groups = page.locator('section[aria-labelledby="date-groups-h"]');
  await expect(groups.getByRole("heading", { name: "Was this one date?" })).toBeVisible();
  // One question shows at a time, and the advance is one of its own.
  const more = groups.getByRole("button", { name: /^Show \d+ more/ });
  if (await more.isVisible()) await more.click();
  await expect(groups.getByText(`2 Dates payments on ${days}, ₹5,500`)).toBeVisible();
  const [confirmed] = await Promise.all([
    page.waitForResponse((r) => r.url().endsWith("/api/dates/groups/confirm")),
    groups.getByRole("article").filter({ hasText: "2 Dates payments" }).getByRole("button", { name: "Yes, one date" }).click(),
  ]);
  expect(confirmed.ok(), await confirmed.text()).toBe(true);
  expect(confirmed.request().headers()["idempotency-key"]).toBeTruthy();
  const title = `A date on ${days}`;
  await expect(groups.getByText(`Linked 2 payments to “${title}”. Date total ₹5,500.`)).toBeVisible();
  // The advance was paid two weeks earlier. Add it to that same date on a phone.
  const { history_id } = (await confirmed.json()) as { history_id: number };
  await page.setViewportSize({ width: 375, height: 812 });
  await groups.getByRole("button", { name: "Show dates on other days" }).click();
  await groups.getByRole("radio", { name: /Part of/ }).check();
  await groups.getByRole("button", { name: "Yes, one date" }).click();
  await expect(groups.getByText(`Linked 1 payment to “${title}”. Date total ₹9,512.23.`)).toBeVisible();
  await expect(groups.getByRole("button", { name: "Yes, one date" })).toHaveCount(0);

  // Kept shows the original outing with all three payments.
  await groups.getByRole("link", { name: "See it in Kept" }).click();
  await expect(page).toHaveURL(new RegExp(`/joy/kept#k${history_id}$`));
  const kept = page.locator(`#k${history_id}`);
  await expect(kept.getByText(title).first()).toBeVisible();
  await expect(kept.getByText("₹9,512.23").first()).toBeVisible();
});
