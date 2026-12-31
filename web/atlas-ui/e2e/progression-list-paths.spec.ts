import { expect, test, type Locator, type Page, type Request } from "@playwright/test";
import type { ProgressionSubjectRequest } from "../src/generated/atlas";
import {
  closePicker,
  connections,
  detailsPanel,
  drawGraph,
  followPeer,
  graphCard,
  openQuick,
  quickEntry,
  expectExplore,
} from "./progressionGraph";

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
  controls(page).getByRole(name === "Ancestry feat access" ? "button" : "combobox", {
    name,
    exact: true,
  });
const options = (page: Page) => page.locator(".ant-select-dropdown:visible");
const total = (page: Page, n: number) =>
  expect(controls(page)).toContainText("Leads to " + n + " options");

async function openSelection(page: Page, source: string, title: string) {
  await page.goto(list(source));
  const offer = link(page, title);
  await expect(offer).toHaveAttribute("href", /choice=.+&view=list/);
  await expect(page.getByRole("heading", { name: "Options", exact: true })).toHaveCount(
    0,
  );
  await offer.press("Enter");
  await expect(
    page.getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
}

async function select(page: Page, input: string, value: string) {
  const control = picker(page, input);
  await control.click();
  if (input === "Ancestry feat access") {
    await page
      .getByRole("textbox", { name: "Search ancestry feat access choices" })
      .fill(value);
    await page
      .getByRole("button", {
        name: input + ": " + value + ", activate to select",
        exact: true,
      })
      .click();
    return;
  }
  await control.fill(value);
  await options(page).getByText(value, { exact: true }).click();
}

test("Ancestral Paragon combines named access, restores each visit and clears back to the broad offer", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const input = "Ancestry feat access";
  await openSelection(page, paragon, "Choose an ancestry feat");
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
  ).toContainText("Options");
  const both = page.url();
  expect(human).not.toEqual(both);
  await expect(link(page, "Natural Ambition")).toBeVisible();
  await expect(link(page, "Elven Lore")).toBeVisible();
  await controls(page)
    .getByRole("button", {
      name: "Remove selected Human from Ancestry feat access",
      exact: true,
    })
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
    .getByRole("button", { name: "Clear all " + input + " values" })
    .press("Enter");
  await total(page, 531);
  await expect(page).not.toHaveURL(/scope=/);
});

test("Clear supersedes a pending add without inheriting it", async ({ page }) => {
  test.setTimeout(60_000);
  const input = "Ancestry feat access";
  await openSelection(page, paragon, "Choose an ancestry feat");
  await select(page, input, "Elf");
  await total(page, 22);
  const pending = Promise.withResolvers<Request>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind === "path_context" && read.edit?.operation === "add") {
      pending.resolve(route.request());
      await release.promise;
    }
    await route.continue();
  });
  await select(page, input, "Human");
  const request = await pending.promise;
  try {
    await expect(
      controls(page).getByRole("button", {
        name: "Remove selected Elf from Ancestry feat access",
      }),
    ).toBeDisabled();
    await controls(page)
      .getByRole("button", { name: "Clear all " + input + " values" })
      .click();
    await total(page, 531);
  } finally {
    release.resolve();
  }
  await (await request.response())?.finished();
  await expect(page).not.toHaveURL(/scope=/);
  await expect(controls(page)).toContainText("Any ancestry");
  await page.goBack();
  await total(page, 22);
});
test("Enter and Space remove only the focused access tag without opening the picker", async ({
  page,
}) => {
  const input = "Ancestry feat access";
  await openSelection(page, paragon, "Choose an ancestry feat");
  await select(page, input, "Human");
  await total(page, 19);
  await select(page, input, "Elf");
  await total(page, 41);
  await controls(page)
    .getByRole("button", {
      name: "Remove selected Human from Ancestry feat access",
      exact: true,
    })
    .press("Enter");
  await total(page, 22);
  await expect(picker(page, input)).toBeFocused();
  await expect(picker(page, input)).toHaveAttribute("aria-expanded", "false");
  await controls(page)
    .getByRole("button", {
      name: "Remove selected Elf from Ancestry feat access",
      exact: true,
    })
    .press("Space");
  await total(page, 531);
  await expect(picker(page, input)).toBeFocused();
  await expect(picker(page, input)).toHaveAttribute("aria-expanded", "false");
  await expect(page).not.toHaveURL(/scope=/);
});

test("a failed edited group leaves the old List and original answer intact through Retry", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const release = Promise.withResolvers<void>();
  const requests: ProgressionSubjectRequest[] = [];
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (!request.visit_scope || request.read.kind !== "choice_overview")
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
  await openSelection(page, ambition, "Choose a class feat");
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

test("Psychic Dedication carries the selected mind into the later archetype feat", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(list("feats-srd:OW3W2vMARiojda7e"));
  const offer = link(page, "Psychic archetype feats");
  const feats = page.getByRole("region", { name: "Options", exact: true });
  const later = feats.getByRole("link", { name: "Psi Development", exact: true });
  const row = later.locator("xpath=ancestor::li[1]");
  await expect(later).toHaveCount(0);
  await offer.click();
  await expect(row).toContainText("Leads to 18 options");
  await page.goBack();
  await expect(offer).toBeFocused();
  await select(page, "Conscious mind", "The Tangible Dream");
  await expect(page).toHaveURL(/[?&]record=.+&scope=.+&view=list/);
  await expect(controls(page)).toContainText("The Tangible Dream");
  await expect(controls(page)).not.toContainText("Cantrip chosen");
  await offer.click();
  await expect(row).toContainText("Leads to 3 options");
  const mindOnly = await later.getAttribute("href");
  expect(mindOnly).toMatch(/record=.+&scope=.+&view=list/);
  const destination = mindOnly;
  const provider = page.url();
  await later.click();
  await expect(page).toHaveURL(destination!);
  await total(page, 3);
  await expect(controls(page)).toContainText("The Tangible Dream");
  await expect(link(page, "Shield")).toBeVisible();
  await expect(link(page, "Imaginary Weapon")).toBeVisible();
  await expect(link(page, "Figment")).toBeVisible();

  await page.goBack();
  await expect(page).toHaveURL(provider);
  await expect(later).toBeFocused();
  await feats.getByRole("combobox", { name: "Feat level" }).click();
  await options(page).getByRole("option", { name: "At level 6", exact: true }).click();
  await expect(page).not.toHaveURL(provider);
  await expect(later).toHaveAttribute("href", destination!);
  await expect(row).toContainText("Leads to 3 options");
  await page.goBack();
  await expect(page).toHaveURL(provider);
  await expect(feats.getByRole("combobox", { name: "Feat level" })).toBeFocused();
});

async function continueFrom(page: Page, spell: string) {
  await page.goto(list("feats-srd:OW3W2vMARiojda7e"));
  await link(page, spell).first().click();
  await link(page, "Continue to Psi Development").click();
  await total(page, 2);
}

test("only a scoped cantrip supplies the prior answer and changing mind clears it", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const mind = "Conscious mind";
  await page.goto(list("spells-srd:TVKNbcgTee19PXZR"));
  await expect(page.getByRole("heading", { name: "Shield", level: 1 })).toBeVisible();
  await expect(link(page, "Continue to Psi Development")).toHaveCount(0);
  for (const [pick, other] of [
    ["Shield", "Figment"],
    ["Figment", "Shield"],
  ]) {
    await continueFrom(page, pick);
    await expect(controls(page)).toContainText(pick);
    await expect(controls(page).getByRole("combobox")).toHaveCount(1);
    await expect(link(page, other)).toBeVisible();
    await expect(link(page, "Imaginary Weapon")).toBeVisible();
    await expect(link(page, pick)).toHaveCount(0);
  }
  await select(page, mind, "The Tangible Dream");
  await total(page, 2);
  await expect(controls(page)).toContainText("Figment");
  await select(page, mind, "The Distant Grasp");
  await total(page, 3);
  await expect(page.getByRole("status").filter({ hasText: "Figment" })).toBeVisible();
  await expect(controls(page)).not.toContainText("Figment");
  await page.goBack();
  await total(page, 2);
  await expect(controls(page)).toContainText("Figment");
  const clear = controls(page).getByRole("button", { name: "Clear Conscious mind" });
  await expect(clear).toHaveText("");
  await clear.press("Enter");
  await total(page, 18);
  await expect(controls(page)).toContainText("Any conscious mind");
});

test("a focused Psi Development link cannot reintroduce an earlier cantrip after reload", async ({
  page,
}) => {
  await page.goto(list(psi));
  await select(page, "Conscious mind", "The Tangible Dream");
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
  await continueFrom(page, "Shield");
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

test("Explore restores the scoped pool after losing its canvas and keeps only genuine sources", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(
    "/records/" + adopted + "?record_view=explore&record_tab=progression",
  );
  const reader = page.url();
  const transfer = link(page, "Open this path in Characters");
  await link(page, "Choose an ancestry").press("Enter");
  const choice = link(page, "Elf");
  const path = await choice.getAttribute("href");
  expect(path).toMatch(/pool=.+&scope=.+&view=list/);
  await choice.press("Enter");
  await expect(transfer).toHaveAttribute("href", path!);
  await expect(page).toHaveURL(reader);
  await expect(link(page, "Browse all Elf feats")).toHaveCount(0);
  await expect(link(page, "View full Elf progression")).toHaveCount(0);
  await expect(
    page
      .getByRole("region", { name: "Available through" })
      .getByRole("link", { name: "Elf", exact: true }),
  ).toBeVisible();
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
    if (read.kind !== "input_options" || !["Human", "Elf"].includes(read.query))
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
  await openSelection(page, paragon, "Choose an ancestry feat");
  const opener = picker(page, "Ancestry feat access");
  const field = page.getByRole("textbox", {
    name: "Search ancestry feat access choices",
  });
  const current = page.url();
  for (const name of ["Human", "Elf"]) {
    await opener.click();
    await field.fill(name);
    const retry = page.getByRole("button", { name: "Retry", exact: true });
    await expect(retry).toBeVisible();
    await expect(page.getByText("No matching options")).toHaveCount(0);
    if (name === "Human") await retry.click();
    else await retry.press("Enter");
    await expect(
      page.getByRole("button", {
        name: "Ancestry feat access: " + name + ", activate to select",
      }),
    ).toBeEnabled();
    await field.press("Escape");
    await expect(page).toHaveURL(current);
  }
  expect(requests).toEqual(["Human", "Human", "Elf", "Elf"]);
});

test("paging and typing in a picker never commits a hypothetical answer", async ({
  page,
}) => {
  const requests: ProgressionSubjectRequest[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/api/progression/subject")
      requests.push(request.postDataJSON());
  });
  await openSelection(page, paragon, "Choose an ancestry feat");
  await total(page, 531);
  const current = page.url();
  await picker(page, "Ancestry feat access").click();
  const field = page.getByRole("textbox", {
    name: "Search ancestry feat access choices",
  });
  await expect(field).toHaveAttribute("autocomplete", "off");
  await expect(field).toHaveAttribute("autocorrect", "off");
  await expect(field).toHaveAttribute("spellcheck", "false");
  await field.click();
  const last = page.locator(".common-choice-row").last();
  await expect(page.locator(".common-choice-row")).toHaveCount(40);
  await last.scrollIntoViewIfNeeded();
  await expect(page.locator(".common-choice-row")).toHaveCount(40);
  expect(requests.some(({ read }) => read.kind === "input_options")).toBe(false);
  await page.getByRole("button", { name: "Next", exact: true }).click();
  await expect
    .poll(() =>
      requests.some(({ read }) => read.kind === "input_options" && read.offset === 40),
    )
    .toBe(true);
  await field.fill("Elf");
  await expect(
    page.getByRole("button", { name: "Ancestry feat access: Elf, activate to select" }),
  ).toBeEnabled();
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
  const offers = page.getByRole("region", { name: "Choices", exact: true });
  await expect(link(page, "Agile Shield Grip")).toHaveCount(0);
  await expect(offers).not.toContainText(
    /Choice 1|First daily feat|Eligibility depends/,
  );
  await offers.getByRole("link", { name: "Fighter class feats", exact: true }).click();
  const members = page.getByRole("region", { name: "Options", exact: true });
  await expect(
    members.getByRole("link", { name: "Agile Shield Grip", exact: true }),
  ).toBeVisible();
  await expect(members).toContainText("until your next daily preparations");
  await page.goto(list("classfeatures:W2rwudMNcAxs8VoX"));
  const first = link(page, "First daily feat");
  const second = link(page, "Second daily feat");
  await expect(link(page, "Ultimate Flexibility")).toBeVisible();
  await expect(link(page, "Agile Shield Grip")).toHaveCount(0);
  for (const [offer, cap, count] of [
    [first, 8, 69],
    [second, 14, 102],
  ] as const) {
    const row = offer.locator("xpath=ancestor::li[1]");
    await expect(row).toContainText("Leads to " + count + " options");
    await expect(row).toContainText("Up to level " + cap);
    await offer.click();
    const optionsList = page.getByRole("region", { name: "Options", exact: true });
    await expect(
      optionsList.locator(
        "li.record-progression__relation,ul.record-progression__relations > li",
      ),
    ).toHaveCount(count);
    await expect(
      optionsList.getByText(/until your next daily preparations/),
    ).toHaveCount(1);
    const level = optionsList.getByRole("combobox", { name: "Feat level" });
    await expect(optionsList.getByRole("radio", { name: "Up to" })).toBeChecked();
    await level.click();
    const target = cap === 8 ? 14 : 8;
    const item = options(page).getByRole("option", {
      name: "Up to level " + target,
      exact: true,
    });
    await expect(item).toHaveText(String(target));
    await item.click();
    const through = page
      .getByRole("region", { name: "Available through" })
      .getByRole("listitem")
      .filter({ hasText: "Current path" })
      .filter({ has: link(page, "Improved Flexibility") });
    await expect(
      optionsList.locator("ul.record-progression__relations > li"),
    ).toHaveCount(cap === 8 ? 102 : 69);
    if (cap === 8) await expect(through).toHaveCount(0);
    else await expect(through).toBeVisible();
    await expect(
      optionsList.getByText(/until your next daily preparations/),
    ).toHaveCount(cap === 8 ? 0 : 1);
    await level.click();
    await options(page).getByRole("option", { name: "Any level", exact: true }).click();
    await expect(
      optionsList.locator("ul.record-progression__relations > li"),
    ).toHaveCount(117);
    await expect(page).not.toHaveURL(/scope=/);
    await page.goBack();
    await page.goBack();
    await expect(
      optionsList.locator("ul.record-progression__relations > li"),
    ).toHaveCount(count);
    await page.goBack();
    await expect(offer).toBeFocused();
  }
});

test("immediate ancestry picks keep their own counts while opening the full qualified pool", async ({
  page,
}) => {
  const members = page.getByRole("region", { name: "Options", exact: true });
  for (const [record, title, now, total] of [
    ["feats-srd:qUZnrueC2a0zf95N", "Goblin feats", 17, 41],
    ["feats-srd:IUQPZnHQYQbnxFzo", "Oread feats", 9, 24],
    ["feats-srd:Z56DtGBd3AcZOCeG", "Choose an ancestry", 22, 50],
  ] as const) {
    await page.goto(list(record));
    await page
      .getByRole("region", { name: "Choices", exact: true })
      .getByRole("link", { name: title, exact: true })
      .click();
    if (title === "Choose an ancestry")
      await members.getByRole("link", { name: "Elf", exact: true }).click();
    if (title === "Oread feats")
      await expect(
        members.getByText("Ignore the lineage limit for this pick."),
      ).toBeVisible();
    await expect(
      members.getByText("Choose one of " + now + " 1st-level feats now.", {
        exact: true,
      }),
    ).toHaveCount(1);
    await expect(
      members.getByText("Available for the immediate pick.", { exact: true }),
    ).toHaveCount(now);
    await expect(members.locator("ul.record-progression__relations > li")).toHaveCount(
      total,
    );
  }
});

test("one Human feats link separates general access from the immediate pick", async ({
  page,
}) => {
  const scopes: string[] = [];
  page.on("request", (request) => {
    if (
      request.url().endsWith("/api/records/progression") &&
      request.method() === "POST"
    ) {
      const { read } = request.postDataJSON();
      if (read?.scope) scopes.push(read.scope);
    }
  });
  await page.goto(list(ambition));
  const providers = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  const human = providers.getByRole("link", { name: /^Human feats/ });
  await expect(human).toHaveCount(1);
  await expect(providers.getByRole("listitem")).toHaveCount(2);
  expect(scopes).toContain("declared_grants");
  expect(scopes).not.toContain("native_ancestry");
  await human.click();
  const members = page.getByRole("region", { name: "Options", exact: true });
  const rows = members.locator("ul.record-progression__relations > li");
  const immediate = members.getByText("Available for the immediate pick.", {
    exact: true,
  });
  await expect(rows).toHaveCount(42);
  await expect(immediate).toHaveCount(0);
  await link(page, "Human feats through Cultural Adaptability").click();
  await expect(immediate).toHaveCount(19);
  await expect(rows).toHaveCount(42);
  await expect(members).toContainText("Choose one of 19 1st-level feats now.");
  await page.goBack();
  await expect(immediate).toHaveCount(0);
  await expect(rows).toHaveCount(42);
});

async function openSecondDaily(page: Page) {
  await page.goto(list("classfeatures:W2rwudMNcAxs8VoX"));
  await link(page, "Second daily feat").click();
  const members = page.getByRole("region", { name: "Options", exact: true });
  const rows = members.locator("ul.record-progression__relations > li");
  await expect(rows).toHaveCount(102);
  return {
    members,
    rows,
    mode: members.getByRole("radiogroup", { name: "Feat level mode" }),
  };
}

test("a section jump supersedes a pending level change without moving the outer page", async ({
  page,
}) => {
  const { mode, rows } = await openSecondDaily(page);
  const original = page.url();
  const release = Promise.withResolvers<void>();
  const finished = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind !== "path_context" || !read.edit) return route.continue();
    const response = await route.fetch();
    await release.promise;
    await route.fulfill({ response });
    finished.resolve();
  });
  const sources = page.getByRole("heading", { name: "Available through", exact: true });
  try {
    await mode.getByText("At level").click();
    await expect(
      page.getByRole("status").filter({ hasText: "Loading feats" }),
    ).toBeAttached();
    expect(
      await page.evaluate(() => document.documentElement.scrollHeight - innerHeight),
    ).toBe(0);
    await page
      .getByRole("button", {
        name: /Show Improved Flexibility .*Second daily feat in Available through/,
      })
      .click();
    await expect(sources).toBeFocused();
  } finally {
    release.resolve();
  }
  await finished.promise;
  await expect(
    page.getByRole("status").filter({ hasText: "Loading feats" }),
  ).toHaveCount(0);
  await expect(rows).toHaveCount(102);
  await expect(page).toHaveURL(original);
  await expect(sources).toBeInViewport();
  await expect(sources).toBeFocused();
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
});

test("finishing a delayed mode change preserves keyboard movement to the number", async ({
  page,
}) => {
  const { mode, members, rows } = await openSecondDaily(page);
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind === "path_context" && read.edit) await release.promise;
    await route.continue();
  });
  const number = members.getByRole("combobox", { name: "Feat level" });
  try {
    await mode.getByText("At level").click();
    await expect(
      page.getByRole("status").filter({ hasText: "Loading feats" }),
    ).toBeAttached();
    await number.focus();
  } finally {
    release.resolve();
  }
  await expect(rows).toHaveCount(9);
  await expect(number).toBeFocused();
});

test("an unrelated level response keeps the original results and Cancel returns to the picker", async ({
  page,
}) => {
  const { mode, rows, members } = await openSecondDaily(page);
  const original = page.url();
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    const { read } = request;
    if (read.kind !== "path_context" || read.edit?.input !== "level")
      return route.continue();
    const response = await route.fetch({
      postData: {
        ...request,
        read: { ...read, edit: { ...read.edit, value: "exact:3" } },
      },
    });
    await route.fulfill({ response });
  });
  await mode.getByText("At level").click();
  const alert = members.getByRole("alert");
  await expect(alert).toContainText("Could not update the feat level");
  await expect(rows).toHaveCount(102);
  await expect(page).toHaveURL(original);
  await alert.getByRole("button", { name: "Cancel" }).press("Enter");
  await expect(alert).toHaveCount(0);
  await expect(mode.getByRole("radio", { name: "Up to" })).toBeFocused();
});

test("a failed version check during a level change gets only shell recovery", async ({
  page,
}) => {
  const { mode, rows } = await openSecondDaily(page);
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind !== "path_context" || !read.edit) return route.continue();
    await route.fulfill({
      status: 409,
      headers: { "x-atlas-api-contract": "older" },
      json: { code: "invalid_request", message: "Incompatible version." },
    });
  });
  await mode.getByText("At level").click();
  await expect(page.getByRole("button", { name: "Reload page" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toHaveCount(0);
  await expect(rows).toHaveCount(102);
});

test("an open pool keeps its heading while switching views after query expiry", async ({
  page,
}) => {
  await page.clock.install();
  const { rows } = await openSecondDaily(page);
  const heading = page.getByRole("heading", {
    name: "Fighter class feats",
    exact: true,
    level: 1,
  });
  await expect(heading).toBeVisible();
  await page.clock.fastForward(306000);
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(/view=graph/);
  await expect(page.locator("[data-graph-node]").first()).toBeVisible();
  await expect(heading).toBeVisible();
  // The active overview stays fresh. Let the inactive List continuation
  // expire before switching back and observe the actual read.
  await page.clock.fastForward(306_000);
  let checking = false;
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind === "choice_options" && read.offset > 0) {
      checking = true;
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.getByText("List", { exact: true }).click();
    await expect.poll(() => checking).toBe(true);
    await expect(heading).toBeVisible();
  } finally {
    release.resolve();
  }
  await expect(rows).toHaveCount(102);
});

test("switching the level mode keeps a two-digit level on a narrow phone", async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 680 });
  const { members, rows, mode } = await openSecondDaily(page);
  const level = members.locator("[data-progression-input=level]");
  await mode.getByText("At level").click();
  await expect(rows).toHaveCount(9);
  await expect(level).toHaveText("14");
  await expect(mode.getByRole("radio", { name: "At level" })).toBeFocused();
  await expect(level.getByRole("combobox")).toBeInViewport();
  await page.goBack();
  await expect(mode.getByRole("radio", { name: "Up to" })).toBeChecked();
  await expect(level).toHaveText("14");
  await expect(rows).toHaveCount(102);
});

test("shared provider headings keep each source distinct from unnamed level limits", async ({
  page,
}) => {
  await page.goto(list("feats-srd:qQt3CMrhLkUV1wCv"));
  const providers = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  const fighter = providers
    .getByRole("heading", { name: "Fighter class feats", exact: true })
    .locator("..");
  await expect(fighter.getByRole("link")).toHaveText([
    "Through Fighter",
    "Through Advanced Maneuver",
    "Through Basic Maneuver",
  ]);
  await expect(fighter).not.toContainText("Up to level 8");
  await expect(
    providers.getByRole("link", { name: "Fighter class feats · Up to level 8" }),
  ).toHaveText("Fighter class feats");
  const basic = fighter.getByRole("link", { name: /Through Basic Maneuver/ });
  await expect(basic.locator("xpath=ancestor::li[1]")).toContainText(
    "Choose a feat of level 2 or lower",
  );
  await basic.click();
  await expect(
    page.getByRole("heading", { name: "Fighter class feats", exact: true }),
  ).toBeVisible();
  await expect(page.locator(".progression-page__main")).toContainText("Basic Maneuver");
});

test("reverse catalog links pair each offer with its own level, source and conditions", async ({
  page,
}) => {
  const providers = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  const route = (name: string) =>
    providers.getByRole("link", { name, exact: true }).locator("xpath=ancestor::li[1]");
  await page.goto(list("feats-srd:dF1HR6TqyMz03o6F"));
  const fighter = route("Fighter class feats · Through Fighter");
  await expect(fighter).toContainText("Offered at level 2");
  await expect(fighter).not.toContainText("Printed level");
  const wrestler = route("Wrestler archetype feats");
  await expect(wrestler).toContainText("Offered at level 4");
  await expect(wrestler).toContainText("Printed level 2");
  await page.goto(list("feats-srd:ZOr1FUlpJj1q6q3H"));
  const scion = route("Chelaxian Scion archetype feats");
  for (const [level, note] of [
    [4, "Leroung"],
    [8, "Charthagnion"],
  ] as const) {
    const terms = scion
      .getByText("Offered at level " + level, { exact: true })
      .locator("..");
    await expect(terms).toContainText(note);
    await expect(terms).toContainText("Printed level 6");
  }
});

const housePool = "Chelaxian Scion archetype feats";
const houseFeat = "Knowledge is Power";
const graphEntry = (page: Page) =>
  page.getByRole("complementary", { name: "Selected graph entry" });

async function expectHouseOffers(area: Locator, level: 4 | 8 | "any") {
  const offers = area.getByRole("listitem");
  await expect(offers).toHaveCount(level === "any" ? 2 : 1);
  for (const [at, house] of [
    [4, "Leroung"],
    [8, "Charthagnion"],
  ] as const) {
    if (level === "any" || level === at) {
      const offer = offers.filter({ hasText: house });
      await expect(offer).toContainText("Offers at level " + at);
      await expect(offer).toContainText("Printed level 6");
    } else {
      await expect(area).not.toContainText(house);
    }
  }
}

async function previewHouseFeat(page: Page, level: 4 | 8 | "any") {
  const row = await quickEntry(page, houseFeat);
  await expect(row).toHaveCount(1);
  const group = page.getByRole("region", {
    name: "Offers · Level " + (level === "any" ? 6 : level),
    exact: true,
  });
  await expect(
    group.getByRole("button", { name: /^Knowledge is Power\b/ }),
  ).toBeVisible();
  const book = row.getByRole("link", { name: "Preview " + houseFeat });
  await book.click();
  const drawer = page.getByRole("dialog", { name: houseFeat, exact: true });
  await expectHouseOffers(
    drawer.getByRole("region", { name: "Connection rule" }),
    level,
  );
  const explore = drawer.getByRole("link", { name: "Explore from " + houseFeat });
  await expect(explore).toHaveAttribute("href", /scope=.+&view=graph/);
  const href = await explore.getAttribute("href");
  await page.keyboard.press("Escape");
  await expect(book).toBeFocused();
  return href!;
}

async function houseDetails(page: Page) {
  const menu = await connections(page);
  await menu.getByRole("button", { name: "Details for " + houseFeat }).click();
  await expect(menu).toBeHidden();
  return detailsPanel(page);
}

test("a shared archetype member shows both offers with one action in Graph", async ({
  page,
}) => {
  await page.goto(list("feats-srd:ZOr1FUlpJj1q6q3H"));
  await link(page, housePool).click();
  const options = page.getByRole("region", { name: "Options", exact: true });
  const member = options.getByRole("link", { name: houseFeat, exact: true });
  await expect(member).toHaveCount(1);
  await expect(
    options.getByRole("heading", { name: "Options", exact: true }),
  ).toHaveText("Options (30)");
  await page.getByText("Graph", { exact: true }).click();
  await expect(graphCard(page, housePool)).not.toContainText("Leads to");
  await previewHouseFeat(page, "any");
  const card = graphCard(page, houseFeat);
  const edge = page.locator("[data-graph-connection]").filter({ hasText: houseFeat });
  await drawGraph(page, houseFeat);
  await expect(card).toHaveCount(1);
  await expect(edge).toHaveCount(1);
  await card.press("Delete");
  await expect(edge).toHaveCount(0);
  await expect(card).toHaveCount(0);
  await expect(await quickEntry(page, houseFeat)).toBeVisible();
  await closePicker(page);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(edge).toHaveCount(1);
  await expect(card).toHaveCount(1);
  const details = await houseDetails(page);
  await expectHouseOffers(details, "any");
  await expect(
    details.getByRole("button", { name: /^Remove connection / }),
  ).toHaveCount(2);
});

test("filtered offers keep their own connections as the level changes", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(list("feats-srd:ZOr1FUlpJj1q6q3H"));
  await link(page, housePool).click();
  await expect(page.getByRole("combobox", { name: "Feat level" })).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const panel = graphEntry(page);
  const filter = async (name: string) => {
    await panel.getByRole("combobox", { name: "Feat level" }).click();
    await options(page).getByRole("option", { name, exact: true }).click();
    await expect(panel.getByTitle(name, { exact: true })).toBeVisible();
  };
  const card = graphCard(page, houseFeat);
  const all = await previewHouseFeat(page, "any");
  await closePicker(page);
  await filter("At level 4");
  const four = await previewHouseFeat(page, 4);
  await drawGraph(page, houseFeat);
  const details = await houseDetails(page);
  await expectHouseOffers(details, 4);
  await expect(
    details.getByRole("button", { name: /^Remove connection / }),
  ).toBeVisible();
  await details.getByRole("button", { name: "Back to graph entry" }).click();
  await filter("At level 8");
  const eight = await previewHouseFeat(page, 8);
  expect(new Set([all, four, eight]).size).toBe(3);
  await drawGraph(page, houseFeat);
  await expect(card).toHaveCount(1);
  await followPeer(page, houseFeat);
  await expectExplore(page, eight);
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(eight.replace("view=graph", "view=list"));
  const origin = page.getByRole("region", { name: "Available through", exact: true });
  await expect(origin).toContainText("Charthagnion");
  await expect(origin).not.toContainText("Leroung");
  await page.getByText("Graph", { exact: true }).click();
  await followPeer(page, housePool);
  await expect(panel).toContainText("At level 8");
  await card.click();
  await expectExplore(page, eight);
  await followPeer(page, housePool);
  await filter("Any level");
  await card.click();
  await expectExplore(page, all);
  await followPeer(page, housePool);
  await filter("At level 8");
  await expectHouseOffers(await houseDetails(page), "any");
  await details
    .getByRole("button", {
      name: "Remove connection Offers at level 8 · Chelaxian Scion Dedication",
    })
    .click();
  await expect(details).toBeHidden();
  await expect(card).toHaveCount(1);
  await previewHouseFeat(page, 8);
  await closePicker(page);
  await filter("Any level");
  await expectHouseOffers(await houseDetails(page), 4);
  await details.getByRole("button", { name: /^Remove connection / }).click();
  await expect(card).toHaveCount(0);
});

test("exact levels select the matching house for the same archetype feat", async ({
  page,
}) => {
  await page.goto(list("feats-srd:ZOr1FUlpJj1q6q3H"));
  await link(page, housePool).click();
  const members = page.getByRole("region", { name: "Options", exact: true });
  for (const [level, house, other] of [
    [4, "Leroung", "Charthagnion"],
    [8, "Charthagnion", "Leroung"],
  ] as const) {
    await members.getByRole("combobox", { name: "Feat level" }).click();
    await options(page)
      .getByRole("option", { name: "At level " + level, exact: true })
      .click();
    await expect(members.getByRole("list", { name: /^Level / })).toHaveCount(1);
    const group = members.getByRole("list", { name: "Level " + level, exact: true });
    const feat = group
      .getByRole("link", { name: "Knowledge is Power", exact: true })
      .locator("xpath=ancestor::li[1]");
    await expect(feat).toContainText(house);
    await expect(feat).not.toContainText(other);
    await expect(feat).toContainText("Printed level 6");
  }
  await page.getByText("Graph", { exact: true }).click();
  await expect(graphEntry(page)).toContainText("At level 8");
  await previewHouseFeat(page, 8);
});

test("Shadow Illusion uses its offered level in each archetype collection while retaining its printed level", async ({
  page,
}) => {
  test.setTimeout(60_000);
  for (const [key, level] of [
    ["feats-srd:ncrNQcwm4gOQRAA3", 14],
    ["feats-srd:1AgirzUGkyDdmENy", 12],
  ] as const) {
    await page.goto(list(key));
    const path = page
      .getByRole("region", { name: "Choices", exact: true })
      .getByRole("link", { name: / archetype feats$/ });
    await path.press("Enter");
    const members = page.getByRole("region", { name: "Options", exact: true });
    const group = members.getByRole("list", { name: "Level " + level, exact: true });
    const illusion = group.getByRole("link", { name: "Shadow Illusion", exact: true });
    await expect(illusion).toBeVisible();
    const row = illusion.locator("xpath=ancestor::li[1]");
    await expect(row).not.toHaveAttribute("aria-current", "true");
    if (level === 14) {
      await expect(row).toContainText("Offered level 14");
      await expect(row).toContainText("Printed level 12");
    } else {
      await expect(group).toHaveAccessibleName("Level 12");
      await expect(row).not.toContainText("Printed level");
    }
    const heading = members.getByRole("heading", { name: "Options", exact: true });
    const filter = members.getByRole("combobox", { name: "Feat level" });
    const title = await heading.boundingBox();
    const box = await filter.boundingBox();
    expect(box!.x).toBeGreaterThan(title!.x + title!.width);
    expect(
      Math.abs(box!.y + box!.height / 2 - title!.y - title!.height / 2),
    ).toBeLessThan(6);
    await filter.click();
    await options(page)
      .getByRole("option", { name: "At level " + level, exact: true })
      .click();
    await expect(members.getByRole("list", { name: /^Level / })).toHaveCount(1);
    await expect(
      members.getByRole("link", { name: "Shadow Illusion", exact: true }),
    ).toBeVisible();
    await page.goBack();
    await expect(illusion).toBeVisible();
    await expect(filter).toBeFocused();
    await page.goBack();
    await expect(path).toBeFocused();
  }
});

test("Ancient Elf explains the class restriction without an inventory question", async ({
  page,
}) => {
  await page.goto(list("heritages:Nd9hdX8rdYyRozw8"));
  const offer = link(page, "Multiclass dedications");
  await expect(offer.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 29 options",
  );
  await expect(link(page, "Wizard Dedication")).toHaveCount(0);
  await offer.click();
  const rule = page.getByText(/^Choose a multiclass dedication for a different class/);
  await expect(rule).toHaveCount(1);
  const options = page.getByRole("region", { name: "Options", exact: true });
  await expect(options.locator(rule)).toBeVisible();
  await expect(link(page, "Wizard Dedication")).toBeVisible();
  await expect(picker(page, "Your class")).toHaveCount(0);
  await page.getByText("Graph", { exact: true }).click();
  await expect(graphEntry(page).locator(rule)).toBeVisible();
  const wizard = await quickEntry(page, "Wizard Dedication");
  await expect(
    wizard.getByRole("button", { name: /^Wizard Dedication\b/ }),
  ).toBeVisible();
  await expect(rule).toHaveCount(1);
  await expect(picker(page, "Your class")).toHaveCount(0);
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
  const offer = link(page, "Kineticist class feats");
  await expect(offer.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 14 options",
  );
  await offer.click();
  await expect(link(page, "Tidal Hands")).toBeVisible();
  await page.goBack();
  await expect(offer).toBeFocused();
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

test("Implement benefits retain their requirements without asking for inventory", async ({
  page,
}) => {
  for (const [record, requirement] of [
    ["classfeatures:Obm4ItMIIr0whYeO", "Choose one of your implements to upgrade."],
    [
      "classfeatures:ZEUxZ4Ta1kDPHiq5",
      "Gain the adept benefit of the implement that doesn't yet have one.",
    ],
  ]) {
    await page.goto(list(record));
    await expect(page.getByText(requirement, { exact: true })).toBeVisible();
    await expect(controls(page)).toHaveCount(0);
    for (const name of ["Amulet", "Bell"])
      await expect(link(page, "Adept Benefit (" + name + ")")).toBeVisible();
    await page.getByText("Graph", { exact: true }).click();
    const panel = await openQuick(page);
    for (const name of ["Amulet", "Bell"]) {
      await panel.getByRole("textbox").fill(name);
      const option = panel.getByRole("region", {
        name: new RegExp(" with " + name + "$"),
      });
      await expect(option.getByText(requirement, { exact: true })).toBeVisible();
      await expect(
        option.getByText("Adept Benefit (" + name + ")", { exact: true }),
      ).toBeVisible();
    }
    await expect(controls(page)).toHaveCount(0);
  }
});

test("Adopted Ancestry opens Elf feats without asserting ancestry or offering heritages", async ({
  page,
}) => {
  await page.goto(list(adopted));
  await link(page, "Choose an ancestry").click();
  await expect(link(page, "Human")).toBeVisible();
  await expect(controls(page)).toHaveCount(0);
  await link(page, "Elf").click();
  const sources = page.getByRole("region", { name: "Available through" });
  const current = sources.getByRole("listitem").filter({ hasText: "Current path" });
  await expect(
    current.getByRole("link", { name: "Choose an ancestry", exact: true }),
  ).toBeVisible();
  await expect(link(page, "View full Elf progression")).toHaveCount(0);
  await expect(link(page, "Browse all Elf feats")).toHaveCount(0);
  await page.reload();
  await expect(
    current.getByRole("link", { name: "Adopted Ancestry", exact: true }),
  ).toBeVisible();
  await expect(link(page, "Elf heritages")).toHaveCount(0);
});
