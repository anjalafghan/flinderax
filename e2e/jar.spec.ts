import { expect, test } from "./fixtures";
import { openEnvelope, register, startJar, uniqueName, writeSlip } from "./helpers";

test("add a slip, draw it, keep it, rate it, and it shows in Kept", async ({ page }) => {
  await register(page, uniqueName("jar"));
  await startJar(page);
  await writeSlip(page, "Sunset at the sea face");
  await expect(page.getByText("Sunset at the sea face").first()).toBeVisible();

  // With one slip in the jar it is the one that comes out.
  await page.goto("/joy");
  await page.getByRole("button", { name: "Draw a slip" }).click();
  await expect(page.getByText("Sunset at the sea face").first()).toBeVisible();
  // Wait for the keep to be saved before leaving: going straight to Kept could cancel it.
  const [kept] = await Promise.all([
    page.waitForResponse((r) => r.url().includes("/api/dates/accept/") && r.request().method() === "POST"),
    page.getByRole("button", { name: "It's a date" }).click(),
  ]);
  expect(kept.ok(), await kept.text()).toBe(true);

  // Kept lists it; four hearts are saved as you go.
  await page.goto("/joy/kept");
  await expect(page.getByText("Sunset at the sea face").first()).toBeVisible();
  const [saved] = await Promise.all([
    page.waitForResponse((r) => /\/api\/dates\/history\/\d+$/.test(r.url()) && r.request().method() === "POST"),
    page.locator("label.k-heart[data-n='4']").first().click(),
  ]);
  expect(saved.ok(), await saved.text()).toBe(true);
  await page.reload();
  await expect(page.locator("input.k-heart-in[value='4']").first()).toBeChecked();
});

test("a surprise made by one partner is invisible to the other", async ({ page, partner }) => {
  // A starts the jar and asks for a code; B signs up and joins with it.
  await register(page, uniqueName("planner"));
  await startJar(page);
  const invite = await page.request.post("/api/couple/invite", { headers: { "X-Joy": "1" } });
  expect(invite.ok(), await invite.text()).toBe(true);
  const { code } = (await invite.json()) as { code: string };

  await register(partner, uniqueName("partner"));
  await partner.goto("/joy");
  await partner.getByRole("button", { name: "Join with a code" }).click();
  await partner.locator("#join-code").fill(code);
  await partner.getByRole("button", { name: "Join", exact: true }).click();
  await expect(partner.getByRole("button", { name: "Join with a code" })).toHaveCount(0);

  // A writes a slip, draws it and keeps it as a surprise.
  await writeSlip(page, "Secret rooftop supper");
  await page.goto("/joy");
  await page.getByRole("button", { name: "Draw a slip" }).click();
  await expect(page.getByText("Secret rooftop supper").first()).toBeVisible();
  const [kept] = await Promise.all([
    page.waitForResponse((r) => r.url().includes("/api/dates/accept/") && r.request().method() === "POST"),
    page.getByRole("button", { name: /Keep it a surprise for/ }).click(),
  ]);
  expect(kept.ok(), await kept.text()).toBe(true);
  // Read now: the answer is gone once the page moves on.
  const { share_text } = (await kept.json()) as { share_text: string };
  await page.goto("/joy/kept");
  await expect(page.getByText("Secret rooftop supper").first()).toBeVisible();

  // B sees a sealed surprise, never its name, on any page.
  await partner.goto("/joy/kept");
  await expect(partner.getByRole("heading", { name: /^A surprise (for you|from )/ })).toBeVisible();
  for (const path of ["/joy", "/joy/slips", "/joy/kept", "/joy/museum", "/joy/calendar", "/joy/year"]) {
    await partner.goto(path);
    await partner.waitForLoadState("networkidle");
    await expect(partner.getByText("Secret rooftop supper")).toHaveCount(0);
  }
  // And the slip itself is not there for them.
  const slips = await partner.request.get("/api/dates/slips");
  expect(slips.ok()).toBe(true);
  expect(await slips.text()).not.toContain("Secret rooftop supper");

  // The envelope they are sent holds hints under foil, never the date itself.
  await partner.goto(new URL(share_text.match(/https?:\/\/\S+/)![0]).pathname);
  await openEnvelope(partner);
  const foil = partner.getByRole("button", { name: /^Hint 1, under foil/ });
  await expect(foil).toBeVisible();
  await expect(partner.getByText(/^Keep .* free$/)).toHaveCount(0);
  await foil.press("Enter");
  await expect(partner.getByText(/^Keep .* free$/)).toBeVisible();
  await expect(partner.getByText("Secret rooftop supper")).toHaveCount(0);
});

test("the big moments: the envelope opens, the gallery walks, the year plays", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await register(page, uniqueName("show"));
  await startJar(page);
  // A slip with a keepsake of its own.
  await writeSlip(page, "Cat café");
  await page.goto("/joy");
  await page.getByRole("button", { name: "Draw a slip" }).click();
  const [kept] = await Promise.all([
    page.waitForResponse((r) => r.url().includes("/api/dates/accept/") && r.request().method() === "POST"),
    page.getByRole("button", { name: "It's a date" }).click(),
  ]);
  const card = (await kept.json()) as { share_text: string };
  // The keepsake is shown off, then leaves the page usable.
  await expect(page.getByText("You’ll bring this home")).toBeVisible();
  await expect(page.getByText("You’ll bring this home")).toHaveCount(0);

  await page.getByRole("navigation", { name: "Us pages" }).or(page.getByRole("navigation", { name: "Main" })).getByRole("link", { name: "Museum" }).first().click();
  await page.getByRole("button", { name: "Walk the gallery" }).click();
  const gallery = page.getByRole("dialog", { name: "Walk the gallery" });
  await expect(gallery.getByText("Cat café", { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(gallery).toHaveCount(0);

  await page.goto("/joy/year");
  await page.getByRole("button", { name: "Play our year" }).click();
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect(page.getByRole("button", { name: "Play our year" })).toBeVisible();

  // The partner's side, signed in or not.
  await page.goto(new URL(card.share_text.match(/https?:\/\/\S+/)![0]).pathname);
  await openEnvelope(page);
  await expect(page.locator("#letter").getByRole("heading", { name: "Cat café" })).toBeVisible();
  expect(errors).toEqual([]);
});

test("an open kept date stays on a phone's screen, however tall and whichever way it leans", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await register(page, uniqueName("lean"));
  await startJar(page);
  const today = new Date(Date.now() + 5.5 * 3_600_000).toISOString().slice(0, 10);
  const made = await page.request.post("/api/dates/history/custom", {
    headers: { "X-Joy": "1" }, data: { title: "A long evening", on: today, place: "", note: "", setting: "" },
  });
  expect(made.ok(), await made.text()).toBe(true);
  const id = ((await made.json()) as { to: string }).to.split("#k").pop();
  const happened = await page.request.post(`/api/dates/history/${id}/happened`, { headers: { "X-Joy": "1" }, data: { happened: "1" } });
  expect(happened.ok(), await happened.text()).toBe(true);
  await page.goto(`/joy/kept#k${id}`);
  const card = page.locator(`#k${id}`);
  await expect(card).toBeVisible();
  // The lean comes from the date's id, so try both ends of it, on a card as tall as many photos make it.
  for (const r of ["0", "6"]) {
    const edges = await card.evaluate(async (el, r) => {
      el.style.setProperty("--r", r);
      el.style.minHeight = "4000px";
      await Promise.all(el.getAnimations().map((a) => a.finished.catch(() => null)));
      const b = el.getBoundingClientRect();
      return { left: b.left, right: b.right };
    }, r);
    expect(edges.left).toBeGreaterThanOrEqual(0);
    expect(edges.right).toBeLessThanOrEqual(375);
  }
});
