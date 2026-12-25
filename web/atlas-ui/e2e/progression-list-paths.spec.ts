import { expect, test, type Page } from "@playwright/test";
import type {
  ProgressionRequest,
  ProgressionSubjectRequest,
} from "../src/generated/atlas";

const paragon = "feats-srd:m7KjpkAAh9PptJsY";
const ambition = "feats-srd:PodajLVxqYSAqVox";
const psi = "feats-srd:HkbP5zbN2meRiP7w";
const adopted = "feats-srd:ihN8gkHSdPG9Trte";

const list = (record: string) =>
  "/characters/progression?record=" + encodeURIComponent(record) + "&view=list";
const controls = (page: Page) =>
  page.getByRole("group", { name: "Current path", exact: true });
const link = (page: Page, name: string) =>
  page.getByRole("link", { name, exact: true });
const picker = (page: Page, name: string) =>
  controls(page).getByRole("combobox", { name, exact: true });
const options = (page: Page) => page.locator(".ant-select-dropdown:visible");
const total = (page: Page, n: number) =>
  expect(controls(page)).toContainText("Leads to " + n + " options");

async function select(page: Page, input: string, value: string) {
  const control = picker(page, input);
  await control.click();
  await control.fill(value);
  await options(page).getByText(value, { exact: true }).click();
}

test("Ancestral Paragon combines named access, restores each visit and clears back to the broad offer", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const input = "Ancestry feat access";
  await page.goto(list(paragon));
  await total(page, 531);
  await expect(controls(page)).toContainText("Any ancestry");
  await select(page, input, "Human");
  await total(page, 19);
  await expect(link(page, "Natural Ambition")).toBeVisible();
  const human = page.url();
  await select(page, input, "Elf");
  await total(page, 41);
  await expect(
    page.getByText(/Choose an applicable 1st-level ancestry feat/),
  ).toHaveCount(1);
  await expect(link(page, "View general progression")).toHaveCount(0);
  await expect(
    controls(page).locator("xpath=following-sibling::section[1]"),
  ).toContainText("Possible choices");
  const both = page.url();
  expect(human).not.toEqual(both);
  await expect(link(page, "Natural Ambition")).toBeVisible();
  await expect(link(page, "Elven Lore")).toBeVisible();
  await controls(page)
    .getByRole("button", { name: "Remove Human", exact: true })
    .click();
  await total(page, 22);
  await expect(link(page, "Natural Ambition")).toHaveCount(0);
  const elf = page.url();
  await page.goBack();
  await expect(page).toHaveURL(both);
  await total(page, 41);
  await page.goForward();
  await expect(page).toHaveURL(elf);
  await total(page, 22);
  await page.reload();
  await total(page, 22);
  await controls(page)
    .getByRole("button", { name: "Clear " + input })
    .press("Enter");
  await total(page, 531);
  await expect(page).not.toHaveURL(/scope=/);
});

test("Enter and Space remove only the focused access tag without opening the picker", async ({
  page,
}) => {
  const input = "Ancestry feat access";
  await page.goto(list(paragon));
  await select(page, input, "Human");
  await total(page, 19);
  await select(page, input, "Elf");
  await total(page, 41);
  await controls(page)
    .getByRole("button", { name: "Remove Human", exact: true })
    .press("Enter");
  await total(page, 22);
  await expect(picker(page, input)).toBeFocused();
  await expect(picker(page, input)).toHaveAttribute("aria-expanded", "false");
  await controls(page)
    .getByRole("button", { name: "Remove Elf", exact: true })
    .press("Space");
  await total(page, 531);
  await expect(picker(page, input)).toHaveAttribute("aria-expanded", "false");
  await expect(page).not.toHaveURL(/scope=/);
});

test("a failed edited group leaves the old List and original answer intact through Retry", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const release = Promise.withResolvers<void>();
  const requests: ProgressionRequest[] = [];
  await page.route("**/api/records/progression", async (route) => {
    const request: ProgressionRequest = route.request().postDataJSON();
    if (
      request.record_key !== ambition ||
      !request.visit_scope ||
      request.read.kind !== "pool" ||
      request.read.pool.kind !== "access" ||
      request.read.pool.access_pool !== "selectable"
    )
      return route.continue();
    requests.push(request);
    if (requests.length !== 1) return route.continue();
    await release.promise;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Could not load options." },
    });
  });
  await page.goto(list(ambition));
  const current = page.url();
  await total(page, 212);
  try {
    await select(page, "Your class", "Wizard");
    await expect(
      page.getByRole("status").filter({ hasText: "Updating Your class" }),
    ).toBeVisible();
    await total(page, 212);
    await expect(page).toHaveURL(current);
    await expect(picker(page, "Your class")).toBeEnabled();
  } finally {
    release.resolve();
  }
  const error = controls(page).getByRole("alert");
  await expect(error).toContainText("Could not update Your class");
  await total(page, 212);
  await error.getByRole("button", { name: "Retry" }).click();
  await total(page, 5);
  await expect(picker(page, "Your class")).toBeFocused();
  await expect(link(page, "Reach Spell")).toBeVisible();
  expect(requests).toHaveLength(2);
  expect(requests[1]).toEqual(requests[0]);
  await page.goBack();
  await expect(page).toHaveURL(current);
  await total(page, 212);
});

test("Psychic Dedication carries the selected mind and prior cantrip into the later archetype feat", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(list("feats-srd:OW3W2vMARiojda7e"));
  const feats = page.getByRole("region", { name: "Archetype feats", exact: true });
  const later = feats.getByRole("link", { name: "Psi Development", exact: true });
  const row = later.locator("xpath=ancestor::li[1]");
  await expect(row).toContainText("Leads to 18 options");
  await select(page, "Mind at Psychic Dedication", "The Tangible Dream");
  await expect(row).toContainText("Leads to 3 options");
  const mindOnly = await later.getAttribute("href");
  expect(mindOnly).toMatch(/record=.+&scope=.+&view=list/);
  await select(page, "Cantrip chosen at dedication", "Shield");
  await expect(row).toContainText("Leads to 2 options");
  const destination = await later.getAttribute("href");
  expect(destination).toMatch(/record=.+&scope=.+&view=list/);
  expect(destination).not.toBe(mindOnly);
  const provider = page.url();
  await later.click();
  await expect(page).toHaveURL(destination!);
  await total(page, 2);
  await expect(controls(page)).toContainText("The Tangible Dream");
  await expect(controls(page)).toContainText("Shield");
  await expect(link(page, "Imaginary Weapon")).toBeVisible();
  await expect(link(page, "Figment")).toBeVisible();
  await expect(link(page, "Shield")).toHaveCount(0);
  await page.goBack();
  await expect(page).toHaveURL(provider);
  await expect(later).toBeFocused();
  await feats.getByRole("combobox", { name: "Offered feat level" }).click();
  await options(page).getByRole("option", { name: "Level 6", exact: true }).click();
  await expect(feats.getByRole("list", { name: /^Level / })).toHaveCount(1);
  await expect(later).toHaveAttribute("href", destination!);
  await expect(row).toContainText("Leads to 2 options");
  await feats.getByRole("link", { name: "Archetype feats", exact: true }).click();
  const member = page
    .getByRole("region", { name: "Options", exact: true })
    .getByRole("link", { name: "Psi Development", exact: true });
  await expect(member).toHaveAttribute("href", destination!);
  await expect(member.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 2 options",
  );
});

test("an earlier Psychic Dedication pick narrows the dependent choice and a mind change clears just that answer", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const mind = "Mind at Psychic Dedication",
    cantrip = "Cantrip chosen at dedication";
  await page.goto(list(psi));
  await total(page, 18);
  await select(page, mind, "The Tangible Dream");
  await total(page, 3);
  await picker(page, cantrip).click();
  await expect(options(page).getByText("Figment", { exact: true })).toBeVisible();
  await expect(
    options(page).getByText("Imaginary Weapon", { exact: true }),
  ).toHaveCount(0);
  await options(page).getByText("Shield", { exact: true }).click();
  await total(page, 2);
  await expect(
    controls(page).locator("xpath=following-sibling::section[1]"),
  ).toContainText("Spell choices");
  await expect(link(page, "Figment")).toBeVisible();
  await expect(link(page, "Imaginary Weapon")).toBeVisible();
  await expect(link(page, "Shield")).toHaveCount(0);
  await select(page, cantrip, "Figment");
  await expect(link(page, "Shield")).toBeVisible();
  await expect(link(page, "Figment")).toHaveCount(0);
  await select(page, mind, "The Distant Grasp");
  await total(page, 3);
  await expect(page.getByRole("status").filter({ hasText: "Figment" })).toBeVisible();
  await expect(controls(page)).not.toContainText("Figment");
  await page.goBack();
  await total(page, 2);
  await expect(controls(page)).toContainText("Figment");
});

test("a focused Psi Development link cannot reintroduce an earlier cantrip after reload", async ({
  page,
}) => {
  await page.goto(list(psi));
  await select(page, "Mind at Psychic Dedication", "The Tangible Dream");
  await total(page, 3);
  const shield = link(page, "Shield");
  const href = await shield.getAttribute("href");
  const decision = await page
    .locator("[data-decision]")
    .filter({ has: shield })
    .getAttribute("data-decision");
  expect(decision).toMatch(/^feats-srd:HkbP5zbN2meRiP7w:\//);
  const focused = new URL(page.url());
  focused.searchParams.set("decision", decision!.slice(psi.length + 1));
  focused.searchParams.set("contributor", "classfeatures:8dAm3ULUqaK4N5a7");
  focused.searchParams.set("role", "offers");
  focused.searchParams.set(
    "target",
    new URL(href!, page.url()).searchParams.get("record")!,
  );
  await page.goto(focused.href);
  await expect(shield).toBeFocused();
  await select(page, "Cantrip chosen at dedication", "Shield");
  await total(page, 2);
  await expect(shield).toHaveCount(0);
  const scope = new URL(page.url()).searchParams.get("scope");
  expect(scope).toBeTruthy();
  focused.searchParams.set("scope", scope!);
  const response = page.waitForResponse(
    (r) =>
      r.url().endsWith("/api/records/progression") &&
      r.request().postDataJSON()?.read.kind === "contribution",
  );
  await page.goto(focused.href);
  const unavailable = await response;
  expect(unavailable.status()).toBe(400);
  expect(unavailable.request().postDataJSON().visit_scope).toBe(
    Buffer.from(scope!, "base64url").toString(),
  );
  await expect(page.getByRole("alert")).toContainText(
    "This progression path is no longer available",
  );
  await expect(shield).toHaveCount(0);
  await expect(
    link(page, "Open progression without the selected path"),
  ).toHaveAttribute("href", list(psi));
});

test("Explore restores the scoped pool after losing its canvas and keeps both exits separate", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(
    "/records/" + adopted + "?record_view=explore&record_tab=progression",
  );
  const reader = page.url();
  const transfer = link(page, "Open this path in Characters");
  const choice = link(page, "Elf");
  const path = await choice.getAttribute("href");
  expect(path).toMatch(/pool=.+&scope=.+&view=list/);
  await choice.press("Enter");
  await expect(transfer).toHaveAttribute("href", path!);
  await expect(page).toHaveURL(reader);
  await expect(link(page, "Browse all Elf feats")).toHaveAttribute(
    "href",
    /pool=[^&]+&view=list/,
  );
  await expect(link(page, "View full Elf progression")).toHaveAttribute(
    "href",
    /record=ancestries%3A[^&]+&view=list/,
  );
  await page.getByText("Graph", { exact: true }).click();
  await expect(transfer).toHaveAttribute(
    "href",
    path!.replace("view=list", "view=graph"),
  );
  await page.reload();
  await expect(
    page.getByRole("status").filter({ hasText: "Reopened this path" }),
  ).toBeVisible();
  await expect(transfer).toHaveAttribute(
    "href",
    path!.replace("view=list", "view=graph"),
  );
  await page.getByText("List", { exact: true }).click();
  await expect(transfer).toHaveAttribute("href", path!);
  await transfer.click();
  await expect(page).toHaveURL(path!);
  await page.goBack();
  await expect(page).toHaveURL(reader);
  await expect(transfer).toBeFocused();
});

test("an option search retries the failed query with pointer or keyboard", async ({
  page,
}) => {
  const requests: string[] = [];
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind !== "input_options" || !["Wizard", "Fighter"].includes(read.query))
      return route.continue();
    requests.push(read.query);
    if (requests.length % 2 === 0) return route.continue();
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Could not load options." },
    });
  });
  await page.goto(list(ambition));
  const field = picker(page, "Your class");
  const current = page.url();
  for (const name of ["Wizard", "Fighter"]) {
    await field.click();
    await field.fill(name);
    const retry = page.getByRole("button", { name: "Retry", exact: true });
    await expect(retry).toBeVisible();
    await expect(page.getByText("No matching options")).toHaveCount(0);
    if (name === "Wizard") {
      await retry.click();
    } else {
      await field.press("Escape");
      const inlineRetry = controls(page).getByRole("button", { name: "Retry" });
      await expect(inlineRetry).toBeVisible();
      await field.press("Tab");
      await expect(inlineRetry).toBeFocused();
      await inlineRetry.press("Enter");
    }
    await expect(field).toBeFocused();
    await expect(options(page).getByText(name, { exact: true })).toBeVisible();
    await field.press("Escape");
    await expect(page).toHaveURL(current);
  }
  expect(requests).toEqual(["Wizard", "Wizard", "Fighter", "Fighter"]);
});

test("paging and typing in a picker never commits a hypothetical answer", async ({
  page,
}) => {
  const requests: ProgressionSubjectRequest[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/api/progression/subject")
      requests.push(request.postDataJSON());
  });
  await page.goto(list(paragon));
  await total(page, 531);
  const current = page.url();
  const field = picker(page, "Ancestry feat access");
  await expect(field).toHaveAttribute("autocomplete", "off");
  await expect(field).toHaveAttribute("autocorrect", "off");
  await expect(field).toHaveAttribute("spellcheck", "false");
  await field.click();
  await options(page).getByRole("button", { name: "Show more" }).click();
  await expect
    .poll(() =>
      requests.some(({ read }) => read.kind === "input_options" && read.offset === 12),
    )
    .toBe(true);
  await field.fill("Elf");
  await expect(options(page).getByText("Elf", { exact: true })).toBeVisible();
  await field.press("Escape");
  await total(page, 531);
  await expect(page).toHaveURL(current);
  expect(requests.some(({ read }) => read.kind === "path_context" && read.edit)).toBe(
    false,
  );
});

test("only distinct daily feat paths need labels, and shared conditions appear once", async ({
  page,
}) => {
  await page.goto(list("classfeatures:8g6HzARbhfcgilP8"));
  const offers = page.getByRole("region", { name: "Possible choices", exact: true });
  await expect(
    offers.getByRole("link", { name: "Agile Shield Grip", exact: true }),
  ).toBeVisible();
  await expect(offers).toContainText("until your next daily preparations");
  await expect(offers).not.toContainText(
    /Choice 1|First daily feat|Eligibility depends/,
  );
  await page.goto(list("classfeatures:W2rwudMNcAxs8VoX"));
  const first = link(page, "Agile Shield Grip · First daily feat · Level 8 or lower");
  const second = link(
    page,
    "Agile Shield Grip · Second daily feat · Level 14 or lower",
  );
  await expect(first).toBeVisible();
  await expect(second).toBeVisible();
  expect(await first.getAttribute("href")).not.toBe(await second.getAttribute("href"));
  await expect(offers).not.toContainText("No additional requirements");
});

test("Shadow Illusion uses its offered level in each archetype collection while retaining its printed level", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(list("feats-srd:C4m59yjuDmZLnTqu"));
  const memberships = page.getByRole("region", { name: "Belongs to", exact: true });
  for (const [name, level] of [
    ["Shadowcaster", 14],
    ["Shadowdancer", 12],
  ] as const) {
    const path = memberships.getByRole("link", {
      name: name + " archetype feats",
      exact: true,
    });
    await path.press("Enter");
    const members = page.getByRole("region", { name: "Options", exact: true });
    const group = members.getByRole("list", { name: "Level " + level, exact: true });
    const illusion = group.getByRole("link", { name: "Shadow Illusion", exact: true });
    await expect(illusion).toBeVisible();
    const row = illusion.locator("xpath=ancestor::li[1]");
    await expect(row).toHaveAttribute("aria-current", "true");
    if (level === 14) {
      await expect(row).toContainText("Offered level 14");
      await expect(row).toContainText("Printed level 12");
    } else {
      await expect(row).toContainText("Level 12");
      await expect(row).not.toContainText("Printed level");
    }
    const heading = members.getByRole("heading", { name: "Options", exact: true });
    const filter = members.getByRole("combobox", { name: "Option level" });
    const title = await heading.boundingBox();
    const box = await filter.boundingBox();
    expect(box!.x).toBeGreaterThan(title!.x + title!.width);
    expect(
      Math.abs(box!.y + box!.height / 2 - title!.y - title!.height / 2),
    ).toBeLessThan(6);
    await filter.click();
    await options(page)
      .getByRole("option", { name: "Level " + level, exact: true })
      .click();
    await expect(members.getByRole("list", { name: /^Level / })).toHaveCount(1);
    await expect(illusion).toBeVisible();
    await page.goBack();
    await expect(path).toBeFocused();
  }
});

test("an earlier class excludes its own dedication across a copied path and both views", async ({
  page,
}) => {
  await page.goto(list("heritages:Nd9hdX8rdYyRozw8"));
  await total(page, 29);
  const rule = page.getByText(/^Choose a multiclass dedication for a different class/);
  await expect(rule).toHaveCount(1);
  await expect(link(page, "Wizard Dedication")).toBeVisible();
  await select(page, "Your class", "Wizard");
  await total(page, 28);
  await expect(link(page, "Wizard Dedication")).toHaveCount(0);
  await expect(link(page, "Fighter Dedication")).toBeVisible();
  const selected = page.url();
  await page.goto("about:blank");
  await page.goto(selected);
  await total(page, 28);
  await expect(link(page, "Wizard Dedication")).toHaveCount(0);
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    inspector.getByRole("button", { name: "Draw Fighter Dedication in graph" }),
  ).toBeVisible();
  await expect(
    inspector.getByRole("button", { name: "Draw Wizard Dedication in graph" }),
  ).toHaveCount(0);
  await expect(rule).toHaveCount(1);
  await select(page, "Your class", "Fighter");
  await expect(
    inspector.getByRole("button", { name: "Draw Wizard Dedication in graph" }),
  ).toBeVisible();
  await expect(
    inspector.getByRole("button", { name: "Draw Fighter Dedication in graph" }),
  ).toHaveCount(0);
});

test("Through the Gate keeps independent options and both elements on reload", async ({
  page,
}) => {
  await page.goto(list("feats-srd:6tDIVv2gafdO6GV4"));
  await total(page, 31);
  await select(page, "Your kinetic elements", "Air Gate");
  await total(page, 11);
  await select(page, "Your kinetic elements", "Water Gate");
  await total(page, 15);
  await expect(link(page, "Tidal Hands")).toBeVisible();
  const current = controls(page);
  await expect(
    current.getByRole("button", { name: "Remove Water Gate", exact: true }),
  ).toBeVisible();
  await page.reload();
  await total(page, 15);
  await expect(
    current.getByRole("button", { name: "Remove Air Gate", exact: true }),
  ).toBeVisible();
  await current.getByRole("button", { name: "Remove Water Gate", exact: true }).click();
  await total(page, 11);
});

test("a copied member restores both earlier implements on the right benefit and the exact choice in reverse", async ({
  page,
}) => {
  await page.goto(list("classfeatures:Z8WpDAdAXyefLB7Q"));
  await select(page, "Earlier implements", "Amulet");
  await total(page, 10);
  await link(page, "Bell").click();
  await expect(page.getByRole("heading", { name: "Bell", level: 1 })).toBeVisible();
  const back = link(page, "Choose an implement");
  await expect(back).toBeVisible();
  const member = page.url();
  await page.reload();
  await expect(
    page.getByText(/^Choose a different option from the ones you already have/),
  ).toHaveCount(1);
  await back.click();
  await total(page, 10);
  await expect(link(page, "Amulet")).toHaveCount(0);
  await expect(link(page, "Bell")).toBeVisible();
  await page.goto(member);
  await link(page, "Implement Adept").first().click();
  await total(page, 2);
  for (const name of ["Amulet", "Bell"])
    await expect(link(page, "Adept Benefit (" + name + ")")).toBeVisible();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  for (const name of ["Amulet", "Bell"])
    await expect(
      inspector.getByText("Adept Benefit (" + name + ")", { exact: true }).first(),
    ).toBeVisible();
});

test("an adopted ancestry pool can return to the provider's restricted choice", async ({
  page,
}) => {
  await page.goto(list(adopted));
  await select(page, "Your ancestry", "Human");
  await expect(link(page, "Human")).toHaveCount(0);
  await link(page, "Elf").click();
  const general = link(page, "View full Elf progression");
  await expect(general).toBeVisible();
  await page.reload();
  await expect(general).toBeVisible();
  await controls(page)
    .getByRole("link", { name: "Choose an ancestry", exact: true })
    .click();
  await expect(controls(page)).toContainText("Human");
  await expect(link(page, "Elf")).toBeVisible();
  await expect(link(page, "Human")).toHaveCount(0);
});
