import {
  markdownSource,
  pressMarkdownShortcut,
  replaceMarkdown,
} from "./markdownEditor";
import type { SavedListSummaryView } from "../../src/generated/http";
import { expect, test } from "./fixtures";
import { expectControlGaps } from "./controlGeometry";
import {
  activate,
  creatureFilter,
  noPageOverflow,
  offGuard,
  sentinel,
} from "./reading";

test(
  "measured tags hide immediately and their phone disclosure stays in the viewport",
  { tag: "@engine" },
  async ({ page }, info) => {
    const slug = `browser-metadata-${Date.now()}`;
    const name = `Browser metadata ${slug}`;
    const tags = Array.from(
      { length: 20 },
      (_, index) => `Long review tag ${String(index + 1).padStart(2, "0")}`,
    );
    const created = await page.request.post("/api/lists", {
      data: { slug, name, tags, description: "Temporary browser regression fixture." },
    });
    expect(created.ok()).toBeTruthy();
    const { list } = await created.json();
    try {
      await page.addInitScript(() => {
        const evidence = { visibleHiddenTags: [] as string[] };
        Object.assign(window, { atlasTagMeasurementEvidence: evidence });
        new MutationObserver(() => {
          for (const tag of document.querySelectorAll<HTMLElement>(
            '[data-saved-tag][aria-hidden="true"]',
          )) {
            if (getComputedStyle(tag).visibility !== "hidden")
              evidence.visibleHiddenTags.push(tag.textContent ?? "");
          }
        }).observe(document, {
          subtree: true,
          childList: true,
          attributes: true,
          attributeFilter: ["style", "aria-hidden"],
        });
      });
      await page.goto("/lists");
      await page.getByRole("textbox", { name: "Search saved lists" }).fill(name);
      const summary = page.getByLabel(name + " tags", { exact: true });
      await expect(summary.getByRole("button", { name: /^\+\d+ more$/ })).toBeVisible();
      const earlyVisibility = await page.evaluate(
        () =>
          (
            window as typeof window & {
              atlasTagMeasurementEvidence: { visibleHiddenTags: string[] };
            }
          ).atlasTagMeasurementEvidence.visibleHiddenTags,
      );
      expect(earlyVisibility).toEqual([]);

      await page.goto(`/lists/${list.slug}`);
      const trigger = page.getByRole("button", { name: "About" });
      const headerActions = page.locator(
        ".list-browse-header .workspace-context-bar__actions",
      );
      const controls = headerActions.getByRole("button");
      for (const [width, gap] of [
        [960, 8],
        [320, 4],
      ]) {
        await page.setViewportSize({ width, height: 844 });
        await expectControlGaps(controls, gap, 3);
        await expect
          .poll(() =>
            controls.evaluateAll(
              (buttons) =>
                new Set(buttons.map((button) => button.getBoundingClientRect().top))
                  .size,
            ),
          )
          .toBe(1);
        await noPageOverflow(page);
      }
      for (const name of ["About", "List actions"]) {
        await expect(headerActions.getByRole("button", { name })).not.toHaveCSS(
          "border-top-color",
          "rgba(0, 0, 0, 0)",
        );
      }
      await page.setViewportSize({ width: 390, height: 844 });
      await activate(trigger, info);
      const content = page.getByLabel("List tags", { exact: true });
      const popup = page.getByRole("dialog", { name: "About", exact: true });
      await expect(popup).toBeVisible();
      await expect
        .poll(async () => {
          const box = await popup.boundingBox();
          return box !== null && box.x >= -1 && box.x + box.width <= 391;
        })
        .toBe(true);
      for (const tag of tags)
        await expect(content.getByText(tag, { exact: true })).toBeAttached();
      await popup.getByRole("button", { name: "Close", exact: true }).focus();
      await page.keyboard.press("Escape");
      await expect(popup).not.toBeVisible();
      await expect(trigger).toBeFocused();
    } finally {
      await page.request.delete(`/api/lists/${list.list_key}`);
    }
  },
);

test("saved-list controls stay local and retain search while clearing structured filters", async ({
  page,
}, info) => {
  const slug = `pane-controls-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Pane controls review" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    for (const record_ref of [sentinel, offGuard]) {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data: { record_ref },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(
      `/lists/${slug}/records/${sentinel}?q=Atlas&filter=${creatureFilter}`,
    );
    const results = page.getByRole("region", { name: "Saved records" });
    await expect(
      page
        .getByRole("region", { name: "Record preview" })
        .getByRole("button", { name: "Add to encounter", exact: true }),
    ).toBeVisible();

    const search = results.getByRole("searchbox", { name: "Search this list" });
    const back = page.getByRole("button", { name: "Results", exact: true });
    const wide = await page.evaluate(() => innerWidth >= 992);
    if (!wide) await activate(back, info);
    await expect(search).toHaveValue("Atlas");
    await expect(results.getByRole("button", { name: "Add to encounter" })).toHaveCount(
      0,
    );
    const filters = results.getByRole("button", { name: "Filters (1)", exact: true });
    const count = results.getByText("1 of 2 records", { exact: true });
    const panel = page.getByRole("dialog", { name: "Filter saved records" });
    await expect(count).toBeVisible();
    await expect(filters).toHaveAttribute("aria-expanded", "false");
    const reader = page
      .getByRole("region", { name: "Record preview" })
      .filter({ visible: true });
    const before = wide ? await reader.boundingBox() : null;
    if (wide) expect(before).not.toBeNull();
    await activate(filters, info);
    await expect(panel).toBeVisible();
    if (before) {
      const panelBox = (await panel.boundingBox())!;
      expect(panelBox.y).toBeGreaterThanOrEqual((await count.boundingBox())!.y);
      expect(panelBox.x + panelBox.width).toBeLessThanOrEqual(before.x + 1);
      expect(await reader.boundingBox()).toEqual(before);
    }

    const advanced = panel.getByRole("button", { name: "Advanced filters" });
    const clearBox = (await panel
      .getByRole("button", { name: "Clear filters" })
      .boundingBox())!;
    await activate(advanced, info);
    const drawer = page.getByRole("dialog", { name: "Advanced filters" });
    await expect(drawer).toBeVisible();
    if (before) {
      await expect
        .poll(() =>
          drawer.evaluate(
            (node, { x, y }) => node.contains(document.elementFromPoint(x, y)),
            { x: clearBox.x + clearBox.width / 2, y: clearBox.y + clearBox.height / 2 },
          ),
        )
        .toBe(true);
    }
    const condition = drawer.getByRole("combobox", { name: "Add condition" });
    await activate(condition, info);
    await condition.fill("Record links");
    await condition.press("Enter");
    await activate(drawer.getByRole("button", { name: "Edit link" }), info);
    const linkPicker = page.getByRole("dialog", { name: "Add link condition" });
    await expect(linkPicker).toBeVisible();
    await activate(
      linkPicker.getByRole("button", { name: "Cancel", exact: true }),
      info,
    );
    await expect(linkPicker).toBeHidden();
    await activate(drawer.getByRole("button", { name: "Close", exact: true }), info);
    await expect(drawer).toBeHidden();

    await expect(panel).toBeVisible();
    await expect(panel.getByRole("button", { name: /^Links/ })).toHaveCount(0);
    await expect(panel.getByLabel("Selected kind").getByText("Creature")).toBeVisible();
    await advanced.press("Escape");
    await expect(panel).toBeHidden();

    await activate(filters, info);
    await activate(panel.getByRole("button", { name: "Clear filters" }), info);
    await expect(search).toHaveValue("Atlas");
    await expect(count).toBeVisible();
    await expect(
      results.getByRole("button", { name: "Filters", exact: true }),
    ).toBeVisible();
    await expect(
      results.getByRole("button", { name: "Sort: Saved order" }),
    ).toBeVisible();
    await activate(panel.getByRole("button", { name: "Done" }), info);
    await expect(panel).toBeHidden();
    await expect(page).toHaveURL(/q=Atlas/);
    expect(new URL(page.url()).searchParams.has("filter")).toBe(false);

    if (before) {
      await page.goto(`/lists/${slug}?q=Atlas`);
      const trigger = results.getByRole("button", { name: "Filters", exact: true });
      await activate(trigger, info);
      const minimum = panel.getByRole("textbox", { name: "Level / Rank minimum" });
      await minimum.focus();
      await page.setViewportSize({ width: 390, height: 360 });
      await expect(trigger).toHaveAttribute("aria-expanded", "true");
      await expect(panel).toBeFocused();
      await activate(panel.getByRole("button", { name: "Done" }), info);
      await expect(panel).toBeHidden();
      await expect(trigger).toBeFocused();
      const record = results.getByRole("link", { name: /^Atlas Sentinel/ });
      await record.scrollIntoViewIfNeeded();
      await expect(record).toBeInViewport();
    }
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("long entry notes read in the selected record pane and preserve both scroll positions", async ({
  page,
}, info) => {
  const slug = `long-note-${info.project.name}-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Long note review" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  const source = [
    "The sentinel remembers anyone who relights the lantern.",
    "## At the table",
    ...Array.from(
      { length: 42 },
      (_value, i) =>
        `- Preparation ${i + 1}. Ask the party to choose a route and assign someone to watch the gate.`,
    ),
    "If the light goes out, use [Off-Guard](record:browser-conditions:offguard00000001).",
  ].join("\n\n");
  try {
    const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
      data: { record_ref: sentinel, note: source },
    });
    expect(added.ok()).toBeTruthy();
    const path = `/lists/${slug}/records/${sentinel}`;
    await page.goto(path);
    const footer = page.getByRole("region", { name: "List entry note" });
    const read = footer.getByRole("button", { name: "Read full note" });
    const rules = page.locator(".list-workspace .reference-reader__scroll");
    const offGuardLink = footer.getByRole("link", { name: "Off-Guard", exact: true });
    await expect(read).toBeVisible();
    await expect(offGuardLink).toHaveCount(0);
    const excerpt = footer.locator(".list-entry-note__excerpt");
    const measuredNote = footer.locator(".markdown-document");
    const excerptWidth = await excerpt.evaluate(
      (node) => node.getBoundingClientRect().width,
    );
    expect(
      await measuredNote.evaluate((node) => node.getBoundingClientRect().width),
    ).toBeCloseTo(excerptWidth, 0);
    await expect(
      rules.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
    ).toBeVisible();
    await rules.evaluate((node) => {
      // The bottom edge moves as the record loads. Bookmark an interior reading position.
      node.scrollTop = node.clientHeight;
    });
    await page.screenshot({ path: info.outputPath("long-note-footer.png") });

    const rulesPosition = await rules.evaluate((node) => node.scrollTop);
    expect(rulesPosition).toBeGreaterThan(0);
    await activate(read, info);
    const noteHeading = footer.getByRole("heading", {
      name: "Atlas Sentinel",
      exact: true,
    });
    await expect(noteHeading).toBeFocused();
    await expect(rules).toBeHidden();
    await expect(footer.getByRole("heading", { name: "At the table" })).toBeVisible();
    await expect(page).toHaveURL((url) => url.pathname === path);
    await page.screenshot({ path: info.outputPath("full-list-note.png") });

    const results = page.getByRole("button", { name: "Results", exact: true });
    if (await results.isVisible()) {
      await activate(results, info);
      const row = page
        .getByRole("region", { name: "Saved records" })
        .locator(`[data-record-key="${sentinel}"]`);
      await expect(row).toBeFocused();
      await activate(row, info);
      await expect(noteHeading).toBeFocused();
    }
    const noteBody = footer.getByRole("region", { name: "Note text" });
    await noteBody.focus();
    await page.keyboard.press("PageDown");
    await expect
      .poll(() => noteBody.evaluate((node) => node.scrollTop))
      .toBeGreaterThan(0);
    await offGuardLink.scrollIntoViewIfNeeded();
    const notePosition = await noteBody.evaluate((node) => node.scrollTop);
    expect(notePosition).toBeGreaterThan(0);
    await activate(offGuardLink, info);
    const preview = page.getByRole("dialog", { name: "Off-Guard" });
    await expect(preview).toBeVisible();
    await expect(page.locator(".record-preview-drawer")).toHaveCount(1);
    // The close target moves during the drawer's entrance animation.
    await expect(
      page.locator(".record-preview-drawer-root .ant-drawer-content-wrapper"),
    ).toHaveCSS("transform", "none");
    await activate(
      preview.getByRole("button", { name: "Close reference preview" }),
      info,
    );
    await expect(preview).toBeHidden();
    await expect(offGuardLink).toBeFocused();
    await expect
      .poll(() => noteBody.evaluate((node) => node.scrollTop))
      .toBeCloseTo(notePosition, 0);

    await activate(footer.getByRole("button", { name: "Back to record" }), info);
    await expect(read).toBeFocused();
    await expect
      .poll(() => rules.evaluate((node) => node.scrollTop))
      .toBeCloseTo(rulesPosition, 0);

    await activate(read, info);
    await activate(footer.getByRole("button", { name: "Edit", exact: true }), info);
    const draft = footer.getByRole("textbox", { name: "Note", exact: true });
    await pressMarkdownShortcut(draft, "Home");
    await expect.poll(() => markdownSource(draft)).toContain(source.split("\n")[0]);
    await pressMarkdownShortcut(draft, "End");
    await expect.poll(() => markdownSource(draft)).toContain(source.split("\n").at(-1));
    await expect(footer.getByRole("button", { name: "Collapse editor" })).toHaveCount(
      0,
    );
    await replaceMarkdown(draft, "");
    await activate(footer.getByRole("button", { name: "Save", exact: true }), info);
    await expect(footer.getByRole("button", { name: "Add note" })).toBeFocused();
    await expect(rules).toBeVisible();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("record suggestions accept pointer selection inside Edit list", async ({
  page,
}, info) => {
  const slug = `modal-record-link-${info.project.name}-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Record link editing" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    await page.goto(`/lists/${slug}/edit`);
    const dialog = page.getByRole("dialog", { name: "Edit list" });
    const editor = dialog.getByRole("textbox", { name: "Description" });
    const source = dialog.locator(".cm-editor");
    const bounds = await source.boundingBox();
    if (!bounds) throw new Error("Missing description editor");
    const position = { x: bounds.width - 16, y: bounds.height - 8 };
    const clickBelowText = () =>
      info.project.use.hasTouch ? source.tap({ position }) : source.click({ position });
    await clickBelowText();
    await expect(editor).toBeFocused();
    await editor.pressSequentially("[[Lantern");
    const suggestions = dialog.getByRole("listbox", {
      name: "Record link suggestions",
    });
    await expect(suggestions).toBeVisible();
    await activate(dialog.getByRole("textbox", { name: /Name/ }), info);
    await expect(suggestions).toBeHidden();
    await clickBelowText();
    await expect(suggestions).toBeVisible();
    await editor.pressSequentially(" Wa");
    await activate(
      dialog.getByRole("option", { name: /Lantern Ward.*Spell/i }).first(),
      info,
    );
    await expect
      .poll(() => markdownSource(editor))
      .toBe("[Lantern Ward](record:browser-spells:spell00000000001)");
    await expect(editor).toBeFocused();
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("expanding a new entry note retains the editor, caret and preview choice", async ({
  page,
}, info) => {
  const slug = `expand-note-${info.project.name}-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Expanded editor review" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
      data: { record_ref: sentinel },
    });
    expect(added.ok()).toBeTruthy();
    await page.goto(`/lists/${slug}/records/${sentinel}`);
    const note = page.getByRole("region", { name: "List entry note" });
    const expand = note.getByRole("button", { name: "Expand editor" });
    const collapse = note.getByRole("button", { name: "Collapse editor" });
    await activate(note.getByRole("button", { name: "Add note" }), info);
    const editor = note.getByRole("textbox", { name: "Note", exact: true });
    await editor.pressSequentially("[[Lantern Wa");
    const options = page.getByRole("listbox", { name: "Record link suggestions" });
    const ward = options.getByRole("option", { name: /Lantern Ward.*Spell/i }).first();
    // WebKit rounds the observed intersection of a fractional-height row.
    await expect(ward).toBeInViewport({ ratio: 0.99 });
    await expect(editor).toBeFocused();
    await activate(ward, info);
    await expect(options).toBeHidden();
    await expect
      .poll(() => markdownSource(editor))
      .toBe("[Lantern Ward](record:browser-spells:spell00000000001)");
    await expect(editor).toBeFocused();
    const text = "Keep this **draft** while the list stays open. ".repeat(24).trimEnd();
    await replaceMarkdown(editor, text);
    await pressMarkdownShortcut(editor, "Home");
    for (let index = 0; index < 5; index += 1) await editor.press("ArrowRight");
    for (let index = 0; index < 4; index += 1) await editor.press("Shift+ArrowRight");
    const original = await editor.elementHandle();
    await expect(expand).toBeVisible();
    await activate(expand, info);
    await expect(collapse).toBeFocused();
    await expect.poll(() => markdownSource(editor)).toBe(text);
    expect(await editor.evaluate((node, before) => node === before, original)).toBe(
      true,
    );
    // The editor keeps its selection while the expand/collapse button owns focus.
    await note.getByRole("button", { name: "Italic", exact: true }).click();
    await expect
      .poll(() => markdownSource(editor))
      .toBe(text.replace("this", "*this*"));
    await note.getByRole("button", { name: "Undo", exact: true }).click();
    await expect.poll(() => markdownSource(editor)).toBe(text);
    await page.screenshot({ path: info.outputPath("expanded-list-note-editor.png") });

    const results = page.getByRole("button", { name: "Results", exact: true });
    if (await results.isVisible()) {
      await editor.focus();
      await activate(results, info);
      await activate(
        page
          .getByRole("region", { name: "Saved records" })
          .locator(`[data-record-key="${sentinel}"]`),
        info,
      );
      await expect(editor).toBeFocused();
    }
    const resize = page.viewportSize()!;
    await editor.focus();
    try {
      await page.setViewportSize({
        width: resize.width < 992 ? 1110 : 390,
        height: 420,
      });
      await expect(editor).toBeFocused();
      await expect(collapse).toBeVisible();
      await noPageOverflow(page);
    } finally {
      await page.setViewportSize(resize);
    }

    const preview = note.getByText("Preview", { exact: true });
    await activate(preview, info);
    await expect(note.locator(".markdown-editor__preview strong").first()).toHaveText(
      "draft",
    );
    await activate(collapse, info);
    await expect(expand).toBeFocused();
    await expect(note.locator(".markdown-editor__preview strong").first()).toHaveText(
      "draft",
    );
    await activate(note.getByText("Write", { exact: true }), info);
    await expect.poll(() => markdownSource(editor)).toBe(text);
    await activate(note.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(note.getByRole("button", { name: "Add note" })).toBeFocused();
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("note overflow follows the rendered layout and a removed open note restores list focus", async ({
  page,
}, info) => {
  test.skip(info.project.name !== "desktop-chromium", "Changes the desktop viewport");
  const slug = `reflow-note-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Note reflow review" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  const text = "Check the lantern by the western gate. ".repeat(5);
  const noteSource = `${text}[Signal](https://example.com/${"a".repeat(700)})`;
  try {
    for (const data of [
      { record_ref: sentinel, note: noteSource },
      { record_ref: offGuard },
    ]) {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data,
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(`/lists/${slug}/records/${sentinel}`);
    const note = page.getByRole("region", { name: "List entry note" });
    const signal = note.getByRole("link", { name: "Signal", exact: true });
    const read = note.getByRole("button", { name: "Read full note" });
    await expect(signal).toBeVisible();
    await expect(read).toHaveCount(0);
    await signal.focus();
    await page.setViewportSize({ width: 390, height: 420 });
    await expect(read).toBeFocused();
    await expect(signal).toHaveCount(0);
    const bounds = await read.boundingBox();
    const region = await note.boundingBox();
    expect(bounds!.y + bounds!.height).toBeLessThanOrEqual(region!.y + region!.height);
    await read.press("Enter");
    await expect(signal).toBeVisible();
    await page.setViewportSize({ width: 1440, height: 900 });
    const back = note.getByRole("button", { name: "Back to record" });
    await activate(back, info);
    await expect(note.getByRole("button", { name: "Edit", exact: true })).toBeFocused();
    await expect(read).toHaveCount(0);

    await page.setViewportSize({ width: 390, height: 420 });
    await activate(read, info);
    await page.setViewportSize({ width: 1440, height: 900 });
    const results = page.getByRole("region", { name: "Saved records" });
    await activate(
      results.getByRole("button", { name: "Remove Atlas Sentinel" }),
      info,
    );
    await activate(page.getByRole("button", { name: "Remove", exact: true }), info);
    await expect(note).toBeHidden();
    await expect(results.locator(`[data-record-key="${offGuard}"]`)).toBeFocused();
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("directory row actions stay reachable at phone width and retain focus after a resize", async ({
  page,
}, info) => {
  const slug = `compact-directory-${info.project.name}-${Date.now()}`;
  const name = `Northern Watchtower Expedition and Supplies ${slug}`;
  const tags = [
    "Hekat-Senu • Expedition planning for the northern watchtower and temple",
  ];
  const description =
    "Routes through the pass and supplies for the next expedition. ".repeat(5);
  const { list } = await (
    await page.request.post("/api/lists", {
      data: {
        slug,
        name,
        tags,
        description: `**Watchtower.** ${description}`,
      },
    })
  ).json();
  const { encounter } = await (
    await page.request.post("/api/encounters", {
      data: { name: slug, tags },
    })
  ).json();
  try {
    for (const sample of [
      {
        route: "/lists",
        name,
        detail: "0 items",
        wide: "Description",
        dialog: "Edit list",
      },
      {
        route: "/encounters",
        name: slug,
        detail: "0 participants",
        wide: "Updated",
        dialog: "Settings",
      },
    ]) {
      await page.setViewportSize({ width: 320, height: 700 });
      await page.goto(sample.route);
      const row = page
        .getByRole("row")
        .filter({ has: page.getByRole("link", { name: sample.name, exact: true }) });
      await expect(row.getByText(sample.detail, { exact: true })).toBeVisible();
      await expect(page.getByRole("columnheader", { name: sample.wide })).toHaveCount(
        0,
      );
      await expect(
        row.getByRole("button", { name: "+1 more", exact: true }),
      ).toBeVisible();
      const table = page.locator(".entity-index-page__table");
      await expect
        .poll(() => table.evaluate((node) => node.scrollWidth - node.clientWidth))
        .toBeLessThanOrEqual(1);
      const editName = `Edit ${sample.name}`;
      const edit = page.getByRole("button", { name: editName, exact: true });
      await expect(edit).toBeInViewport({ ratio: 1 });
      const kind = sample.route === "/lists" ? "list" : "encounter";
      const more = page.getByRole("button", {
        name: `More actions for ${sample.name}`,
        exact: true,
      });
      await expect(more).toBeInViewport({ ratio: 1 });
      await activate(more, info);
      const menu = page.getByRole("menu", {
        name: `More actions for ${sample.name}`,
      });
      await expect(
        menu.getByRole("menuitem", { name: `Archive ${kind}` }),
      ).toBeInViewport({ ratio: 1 });
      const remove = menu.getByRole("menuitem", { name: `Delete ${kind}` });
      await expect(remove).toBeInViewport({ ratio: 1 });
      await activate(remove, info);
      const confirmation = page.getByRole("dialog", {
        name: `Delete ${sample.name}?`,
      });
      await expect(
        confirmation.getByRole("button", { name: "Delete", exact: true }),
      ).toBeVisible();
      await page.setViewportSize({ width: 1440, height: 900 });
      await activate(
        confirmation.getByRole("button", { name: "Cancel", exact: true }),
        info,
      );
      await expect(confirmation).toBeHidden();
      await expect(more).toBeFocused();
      await page.setViewportSize({ width: 320, height: 700 });
      await expect(page.getByRole("columnheader", { name: sample.wide })).toHaveCount(
        0,
      );
      if (sample.route === "/lists") {
        const excerpt = row.getByText(/^Watchtower\. Routes/);
        const updated = row.getByText(/^Updated /);
        await expect(excerpt).toBeHidden();
        await expect(updated).toBeHidden();
        await page.setViewportSize({ width: 819, height: 720 });
        await expect(excerpt).toBeVisible();
        await expect(excerpt).toContainText(description.trim());
        await expect
          .poll(() =>
            excerpt.evaluate((element) => element.scrollWidth > element.clientWidth),
          )
          .toBe(true);
        const header = await page.request.get(`/api/lists/${list.list_key}/header`);
        expect(header.ok()).toBe(true);
        const summary = (await header.json()) as SavedListSummaryView;
        const date = await page.evaluate(
          (stamp) =>
            new Date(stamp).toLocaleDateString(undefined, { dateStyle: "short" }),
          summary.updated_at,
        );
        await expect(updated).toHaveText(`Updated ${date}`);
        await expect(row.getByRole("link")).toHaveCount(1);
        await noPageOverflow(page);
      }
      await activate(edit, info);
      const dialog = page.getByRole("dialog", { name: sample.dialog, exact: true });
      await expect(dialog).toBeVisible();
      await page.setViewportSize({ width: 1440, height: 900 });
      await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
      await expect(dialog).toBeHidden();
      await expect(page.getByRole("columnheader", { name: sample.wide })).toBeVisible();
      await expect(edit).toBeFocused();
      if (sample.route === "/lists") {
        const cells = page.getByRole("row").filter({ has: edit }).getByRole("cell");
        await expect(cells.first()).toBeVisible();
        for (const cell of await cells.all())
          await expect(cell).toHaveCSS("vertical-align", "top");
      }
    }
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("directory labels survive archive, copied filters and reuse on another kind", async ({
  page,
}, info) => {
  const id = `campaign-${info.project.name}-${Date.now()}`;
  const tag = `Watch & Ward #${id}`;
  const { list } = await (
    await page.request.post("/api/lists", { data: { name: id, slug: id, tags: [tag] } })
  ).json();
  const { encounter } = await (
    await page.request.post("/api/encounters", { data: { name: id } })
  ).json();
  try {
    const filters = new URLSearchParams({ q: id, tag, exclude_tag: "prep" });
    const menu = page.getByRole("button", {
      name: `More actions for ${id}`,
      exact: true,
    });
    const all = page.getByRole("tab", { name: /\bAll$/ });
    const active = page.getByRole("tab", { name: /\bActive$/ });
    await page.goto(`/lists?${filters}&include_archived=true`);
    await expect(all).toHaveAttribute("aria-selected", "true");
    await expect(page).toHaveURL(
      (url) =>
        url.searchParams.get("view") === "all" &&
        !url.searchParams.has("include_archived"),
    );
    await activate(active, info);
    await activate(menu, info);
    await activate(page.getByRole("menuitem", { name: "Archive list" }), info);
    await expect(menu).toBeHidden();
    await expect(active).toBeFocused();
    await page.goBack();
    await expect(all).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("row").filter({ has: menu })).toContainText("Archived");
    await page.goForward();
    await expect(active).toHaveAttribute("aria-selected", "true");
    await expect(menu).toBeHidden();

    await page.goto(`/encounters?q=${id}`);
    await activate(page.getByRole("button", { name: `Edit ${id}`, exact: true }), info);
    const dialog = page.getByRole("dialog", { name: "Settings" });
    const field = dialog.getByRole("combobox", { name: "Tags" });
    await activate(field, info);
    await field.fill("watch");
    await activate(
      page.getByText(tag, { exact: true }).filter({ visible: true }),
      info,
    );
    await field.press("Escape");
    await activate(dialog.getByRole("button", { name: "Save", exact: true }), info);
    await expect(dialog).toBeHidden();
    await page.goto(`/encounters?${filters}&view=all`);
    await activate(menu, info);
    await activate(page.getByRole("menuitem", { name: "Archive encounter" }), info);
    const row = page.getByRole("row").filter({ has: menu });
    await expect(row).toContainText("Archived");
    await expect(menu).toBeFocused();
    await page.reload();
    await expect(row).toContainText("Archived");
    await expect(page).toHaveURL(
      (url) =>
        url.searchParams.get("tag") === tag &&
        url.searchParams.get("exclude_tag") === "prep",
    );
    await activate(menu, info);
    await activate(page.getByRole("menuitem", { name: "Restore encounter" }), info);
    await expect(row).not.toContainText("Archived");
    await expect(menu).toBeFocused();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test(
  "an archive in another tab clears the picker selection and keeps the note",
  { tag: "@engine" },
  async ({ page, context }, info) => {
    const name = `selection-${info.project.name}-${Date.now()}`;
    const { list } = await (
      await page.request.post("/api/lists", { data: { name, slug: name } })
    ).json();
    const other = await context.newPage();
    try {
      await page.goto(`/records/${sentinel}`);
      await activate(
        page.getByRole("button", { name: "Add to list or encounter" }),
        info,
      );
      const dialog = page.getByRole("dialog", { name: "Add to…" });
      const selector = dialog.getByRole("combobox", { name: "Saved list" });
      await activate(selector, info);
      await selector.fill(name);
      await selector.press("Enter");
      const add = dialog.getByRole("button", { name: "Add", exact: true });
      await expect(add).toBeEnabled();
      await activate(dialog.getByRole("button", { name: "Add a note" }), info);
      const note = dialog.getByRole("textbox", { name: "Note", exact: true });
      await replaceMarkdown(note, "Keep this draft");
      await other.goto(`/lists?q=${name}`);
      const menu = other.getByRole("button", { name: `More actions for ${name}` });
      await activate(menu, info);
      await activate(other.getByRole("menuitem", { name: "Archive list" }), info);
      await expect(menu).toBeHidden();
      // Headless pages can remain visible simultaneously. Exercise the same
      // refresh as returning to the picker in a foreground browser.
      await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
      await expect(add).toBeDisabled();
      await expect(
        dialog.locator(".record-destination-picker__select"),
      ).not.toContainText(name);
      expect(await markdownSource(note)).toBe("Keep this draft");
      await noPageOverflow(page);
    } finally {
      await other.close();
      await page.request.delete(`/api/lists/${list.list_key}`);
    }
  },
);

test(
  "Add records supersedes an in-flight first read for a new list sort",
  { tag: "@engine" },
  async ({ page }, info) => {
    const slug = `add-during-sort-${Date.now()}`;
    const created = await page.request.post("/api/lists", {
      data: { name: slug, slug, tags: [] },
    });
    expect(created.ok()).toBeTruthy();
    const { list } = await created.json();
    const release = Promise.withResolvers<void>();
    try {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data: { record_ref: offGuard },
      });
      expect(added.ok()).toBeTruthy();
      await page.goto(`/lists/${slug}?sort=name_asc`);
      const results = page.getByRole("region", { name: "Saved records" });
      const original = results.locator(`[data-record-key="${offGuard}"]`);
      await expect(original).toBeVisible();
      await expect(results.getByText("1 record", { exact: true })).toBeVisible();
      const held = Promise.withResolvers<void>();
      const url = `**/api/lists/${list.list_key}/filter`;
      await page.route(
        url,
        async (route) => {
          const response = await route.fetch();
          held.resolve();
          await release.promise;
          await route.fulfill({ response });
        },
        { times: 1 },
      );
      await activate(results.getByRole("button", { name: /^Sort:/ }), info);
      const dialog = page.getByRole("dialog", { name: "Sort results" });
      const direction = dialog.getByRole("combobox", { name: "Sort direction 1" });
      await direction.press("ArrowDown");
      await expect(direction).toHaveAttribute("aria-expanded", "true");
      await direction.press("ArrowDown");
      await direction.press("Enter");
      await page.keyboard.press("Escape");
      await held.promise;
      await expect(original).toBeVisible();
      await activate(
        page.getByRole("button", { name: "Add records", exact: true }),
        info,
      );
      const picker = page.getByRole("dialog", { name: "Add records", exact: true });
      // The device fixture supports browsing without a query model. Pick the
      // visible record while the old membership response is still held.
      const candidate = picker.locator(`[data-record-key="${sentinel}"]`);
      await expect(candidate).toBeVisible();
      await activate(candidate, info);
      await activate(picker.getByRole("button", { name: "Add", exact: true }), info);
      await expect(picker.getByText("Added to list.", { exact: true })).toBeVisible();
      release.resolve();
      await activate(picker.getByRole("button", { name: "Cancel", exact: true }), info);
      await expect(results.getByText("2 records", { exact: true })).toBeVisible();
      await expect(results.locator(`[data-record-key="${sentinel}"]`)).toBeVisible();
      await expect(original).toBeVisible();
      await expect(
        results.getByRole("button", { name: "Sort: Name ↓", exact: true }),
      ).toBeVisible();
      await expect(results.locator("[data-record-key]").first()).toHaveAttribute(
        "data-record-key",
        offGuard,
      );
    } finally {
      release.resolve();
      await page.request.delete(`/api/lists/${list.list_key}`);
    }
  },
);
