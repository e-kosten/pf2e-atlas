import { addEncounterPc } from "../encounterPc";
import {
  markdownSource,
  pressMarkdownShortcut,
  replaceMarkdown,
} from "./markdownEditor";
import { expect, test } from "./fixtures";
import { activate, noPageOverflow, sentinel } from "./reading";
import type { Locator, Page } from "@playwright/test";

async function insideViewport(page: Page, control: Locator) {
  await expect(control).toBeVisible();
  const rect = (await control.boundingBox())!;
  const size = page.viewportSize()!;
  expect(rect.y).toBeGreaterThanOrEqual(15);
  expect(rect.y + rect.height).toBeLessThanOrEqual(size.height - 15);
  expect(rect.x).toBeGreaterThanOrEqual(0);
  expect(rect.x + rect.width).toBeLessThanOrEqual(size.width + 1);
}

test("a custom turn fits a short window and can expand its Notes editor", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Custom turn layout ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  try {
    await page.setViewportSize({
      width: Math.min(page.viewportSize()!.width, 860),
      height: 640,
    });
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(
      page.getByRole("button", { name: "Add participants", exact: true }),
      info,
    );
    const addCustomTurn = page.getByRole("menuitem", {
      name: "Add custom turn…",
      exact: true,
    });
    await activate(addCustomTurn, info);
    await expect(addCustomTurn).toBeHidden();
    const editor = page.getByRole("dialog", { name: "Add custom turn", exact: true });
    await expect(editor.getByRole("textbox", { name: "Name" })).toBeInViewport({
      ratio: 1,
    });
    await expect(editor.getByRole("spinbutton", { name: "Initiative" })).toBeInViewport(
      { ratio: 1 },
    );
    const notes = page.getByRole("textbox", { name: "Notes", exact: true });
    await expect(notes).toBeInViewport({ ratio: 1 });
    await insideViewport(
      page,
      editor.getByRole("button", { name: "Add", exact: true }),
    );
    await insideViewport(page, editor.getByRole("button", { name: "Cancel" }));
    await info.attach("Add custom turn in a short window", {
      body: await editor.screenshot(),
      contentType: "image/png",
    });
    const compactHeight = (await notes.boundingBox())!.height;
    const expand = editor.getByRole("button", { name: "Expand editor", exact: true });
    await activate(expand, info);
    const expanded = page.getByRole("dialog", { name: "Notes", exact: true });
    const collapse = expanded.getByRole("button", { name: "Collapse editor" });
    await expect(collapse).toBeFocused();
    await expect(editor).toBeHidden();
    await expect(expanded.getByRole("textbox", { name: "Name" })).toHaveCount(0);
    await expect(
      expanded.getByRole("button", { name: "Add", exact: true }),
    ).toHaveCount(0);
    await expect
      .poll(async () => (await notes.boundingBox())!.height)
      .toBeGreaterThan(compactHeight * 2);
    await expect(notes).toBeInViewport({ ratio: 1 });

    const longNote = Array.from({ length: 30 }, (_, i) => `Paragraph ${i + 1}.`).join(
      "\n\n",
    );
    await replaceMarkdown(notes, longNote);
    await expect
      .poll(() =>
        expanded
          .locator(".cm-scroller")
          .evaluate((node) => node.scrollHeight > node.clientHeight),
      )
      .toBe(true);
    await activate(expanded.getByText("Preview", { exact: true }), info);
    const preview = expanded.getByRole("region", { name: "Note preview" });
    await page.setViewportSize({ ...page.viewportSize()!, height: 440 });
    await expect
      .poll(async () => {
        const rect = (await expanded.boundingBox())!;
        return rect.y + rect.height;
      })
      .toBeLessThanOrEqual(425);
    await insideViewport(page, collapse);
    const scrolled = await preview.evaluate((node) => {
      node.scrollTop = node.scrollHeight;
      return node.scrollTop;
    });
    expect(scrolled).toBeGreaterThan(0);
    await noPageOverflow(page);
    await info.attach("Expanded custom turn Notes in a short window", {
      body: await expanded.screenshot(),
      contentType: "image/png",
    });

    await activate(collapse, info);
    await expect(expand).toBeFocused();
    await expect(
      editor
        .getByRole("region", { name: "Markdown preview" })
        .getByText("Paragraph 30.", { exact: true }),
    ).toBeVisible();
    await activate(editor.getByText("Write", { exact: true }), info);
    await pressMarkdownShortcut(notes, "Home");
    await expect.poll(() => markdownSource(notes)).toContain("Paragraph 1.");
    await pressMarkdownShortcut(notes, "End");
    await expect.poll(() => markdownSource(notes)).toContain("Paragraph 30.");
    const add = editor.getByRole("button", { name: "Add", exact: true });
    await insideViewport(page, add);
    await activate(add, info);
    await expect(editor.getByRole("textbox", { name: "Name" })).toHaveAttribute(
      "aria-invalid",
      "true",
    );
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
  }
});

test("encounter forms retain their anchor through expanding fields and reclamp on resize", async ({
  page,
}, info) => {
  const { encounter } = await (
    await page.request.post("/api/encounters", {
      data: { name: `Modal anchor ${Date.now()}` },
    })
  ).json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await addEncounterPc(page, path, {
          data: {
            display_name: "Anchor hero",
            max_hp: 30,
            current_hp: 30,
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(
      page.getByRole("button", { name: "Anchor hero", exact: true }),
      info,
    );
    const trigger = page.getByRole("button", { name: "Add Condition", exact: true });
    await activate(trigger, info);
    const dialog = page.getByRole("dialog", { name: "Add condition", exact: true });
    await dialog
      .getByRole("combobox", { name: "Add condition", exact: true })
      .fill("Frightened");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Frightened", { exact: true })
      .click();
    const top = (await dialog.boundingBox())!.y;
    await activate(
      dialog.getByRole("button", { name: "Add duration", exact: true }),
      info,
    );
    await activate(
      dialog.getByRole("button", { name: "Add details", exact: true }),
      info,
    );
    await expect.poll(async () => (await dialog.boundingBox())!.y).toBeCloseTo(top, 1);
    const apply = dialog.getByRole("button", { name: "Apply", exact: true });
    await insideViewport(page, apply);
    await page.setViewportSize({ ...page.viewportSize()!, height: 400 });
    await expect
      .poll(async () => {
        const box = (await dialog.boundingBox())!;
        return box.y + box.height;
      })
      .toBeLessThanOrEqual(385);
    await insideViewport(page, apply);
    const shortTop = (await dialog.boundingBox())!.y;
    await apply.focus();
    expect((await dialog.boundingBox())!.y).toBeCloseTo(shortTop, 1);
    await noPageOverflow(page);
    await activate(dialog.getByRole("button", { name: "Close", exact: true }), info);
    await expect(trigger).toBeFocused();
  } finally {
    await page.request.delete(path);
  }
});

test("encounter form space does not jump at the former height cutoffs", async ({
  page,
}, info) => {
  await page.setViewportSize({ width: 940, height: 650 });
  const { encounter } = await (
    await page.request.post("/api/encounters", {
      data: { name: `Anchor limits ${Date.now()}` },
    })
  ).json();
  try {
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(page.getByRole("button", { name: "Add participants" }), info);
    await activate(page.getByRole("menuitem", { name: "Add custom turn…" }), info);
    const editor = page.getByRole("dialog", { name: "Add custom turn" });
    const workArea = Math.ceil(
      (await page.locator(".workspace-grid").boundingBox())!.y,
    );
    const measure = async (available: number) => {
      await page.setViewportSize({ width: 940, height: workArea + available });
      await page.evaluate(
        () =>
          new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve)),
          ),
      );
      return (await editor.boundingBox())!;
    };
    for (const threshold of [240, 601]) {
      const before = await measure(threshold - 1);
      const after = await measure(threshold);
      expect(Math.abs(after.y - before.y)).toBeLessThanOrEqual(2);
      expect(after.height + 1).toBeGreaterThanOrEqual(before.height);
    }
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
  }
});

for (const visualOnly of [false, true]) {
  test(`creature picker remains usable after ${visualOnly ? "visual viewport shrink" : "short window resize"}`, async ({
    page,
  }, info) => {
    const { encounter } = await (
      await page.request.post("/api/encounters", {
        data: { name: `Constrained picker ${Date.now()}` },
      })
    ).json();
    const path = `/api/encounters/${encounter.encounter_key}`;
    try {
      const revision = (await (await page.request.get(path)).json()).revision;
      expect(
        (
          await page.request.patch(`${path}/difficulty`, {
            data: {
              expected_revision: revision,
              reference: { party_level: 5, party_size: 4 },
            },
          })
        ).ok(),
      ).toBeTruthy();
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/encounters/${encounter.slug}`);
      await activate(page.getByRole("button", { name: "Add participants" }), info);
      await activate(
        page.getByRole("menuitem", { name: "Add creature or hazard…" }),
        info,
      );
      const picker = page.getByRole("dialog", { name: "Add creature or hazard" });
      const result = picker.locator(`[data-record-key="${sentinel}"]`).first();
      await expect(result).toBeAttached();
      if (visualOnly) {
        await page.evaluate(() => {
          const keyboardViewport = Object.assign(new EventTarget(), {
            width: innerWidth,
            height: 400,
            offsetTop: 0,
            offsetLeft: 0,
          });
          Object.defineProperty(window, "visualViewport", { value: keyboardViewport });
          window.dispatchEvent(new Event("resize"));
        });
      } else {
        await page.setViewportSize({ width: 320, height: 300 });
      }
      await expect
        .poll(async () => Math.round((await picker.boundingBox())!.height))
        .toBe(visualOnly ? 368 : 268);
      const search = picker.getByRole("searchbox", { name: "Search records" });
      await expect(search).toBeInViewport({ ratio: 1 });
      await activate(result, info);
      const options = picker.getByRole("button", { name: "Options", exact: true });
      await activate(options, info);
      const quantity = picker.getByRole("spinbutton", { name: "Quantity" });
      await quantity.fill("2");
      await expect(quantity).toHaveValue("2");
      const add = picker.getByRole("button", { name: /^(?:loading )?Add$/ });
      await insideViewport(page, add);
      if (visualOnly) {
        // Playwright still reports the 844px layout viewport with our emulated keyboard.
        const box = (await picker.boundingBox())!;
        expect(box.y).toBeGreaterThanOrEqual(15);
        expect(box.y + box.height).toBeLessThanOrEqual(385);
      }
      await info.attach("Creature picker at constrained height", {
        body: await picker.screenshot(),
        contentType: "image/png",
      });
      if (!visualOnly) {
        let failAdd!: () => void;
        const pending = new Promise<void>((resolve) => {
          failAdd = resolve;
        });
        await page.route(
          "**/participants/record?**",
          async (route) => {
            await pending;
            await route.fulfill({
              status: 400,
              contentType: "application/json",
              body: JSON.stringify({
                code: "invalid_request",
                message: "Retry the participant add.",
              }),
            });
          },
          { times: 1 },
        );
        try {
          await activate(add, info);
          await expect(add).toBeDisabled();
        } finally {
          failAdd();
        }
        await expect(picker.getByText("Participant could not be added")).toBeVisible();
        await activate(options, info);
        await expect(quantity).toHaveValue("2");
        await activate(add, info);
        await expect(
          picker.getByText("Added 2 × Atlas Sentinel.", { exact: true }),
        ).toBeVisible();
      }
      const done = picker.getByRole("button", { name: "Done", exact: true });
      await insideViewport(page, done);
      if (visualOnly)
        for (const action of [add, done]) {
          const box = (await action.boundingBox())!;
          expect(box.y + box.height).toBeLessThanOrEqual(385);
        }
    } finally {
      await page.request.delete(path);
    }
  });
}

test("short settings, party forms and browse workspaces show actions before focus", async ({
  page,
}, info) => {
  await page.setViewportSize({ ...page.viewportSize()!, height: 400 });
  await page.goto("/search");
  const settings = page.getByRole("button", { name: "Search settings", exact: true });
  await activate(settings, info);
  let dialog = page.getByRole("dialog", { name: "Search settings", exact: true });
  await insideViewport(
    page,
    dialog.getByRole("button", { name: "Apply", exact: true }),
  );
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
  await expect(settings).toBeFocused();
  await page.goto("/characters");
  await activate(page.getByRole("button", { name: "Characters", exact: true }), info);
  await activate(
    page
      .getByRole("menu", { name: "Characters" })
      .getByRole("link", { name: "Parties", exact: true }),
    info,
  );
  await activate(page.getByRole("button", { name: "New party", exact: true }), info);
  dialog = page.getByRole("dialog", { name: "New party", exact: true });
  await insideViewport(
    page,
    dialog.getByRole("button", { name: "Create party", exact: true }),
  );
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);

  const { encounter } = await (
    await page.request.post("/api/encounters", {
      data: { name: `Browse shell ${Date.now()}` },
    })
  ).json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await page.request.patch(`${path}/difficulty`, {
          data: {
            expected_revision: (await (await page.request.get(path)).json()).revision,
            reference: { party_level: 5, party_size: 4 },
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(
      page.getByRole("button", { name: "Add participants", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Add creature or hazard…", exact: true }),
      info,
    );
    dialog = page.getByRole("dialog", { name: "Add creature or hazard", exact: true });
    const done = dialog.getByRole("button", { name: "Done", exact: true });
    await insideViewport(page, done);
    const box = (await dialog.boundingBox())!;
    const result = dialog.locator(`[data-record-key="${sentinel}"]`).first();
    await expect(result).toBeVisible();
    await activate(result.getByText("Atlas Sentinel", { exact: true }), info);
    await insideViewport(page, done);
    expect(await dialog.boundingBox()).toEqual(box);
    const reader = dialog.locator(".reference-reader__scroll");
    await expect(
      dialog
        .locator(".reference-reader")
        .getByRole("heading", { name: "Atlas Sentinel", exact: true }),
    ).toBeVisible();
    const scroll = await reader.evaluate((node) => {
      node.scrollTop = 100;
      return {
        top: node.scrollTop,
        height: node.clientHeight,
        content: node.scrollHeight,
      };
    });
    expect(scroll.height).toBeGreaterThan(30);
    expect(scroll.top).toBeGreaterThan(0);
    expect(scroll.content).toBeGreaterThan(scroll.height);
    await done.focus();
    expect(await dialog.boundingBox()).toEqual(box);
    await noPageOverflow(page);
    await activate(done, info);
  } finally {
    await page.request.delete(path);
  }
});

test("archive and restore a list from its aligned settings dialog", async ({
  page,
}, info) => {
  const slug = `archive-layout-${info.project.name}-${Date.now()}`;
  const name = "Old campaign notes";
  const { list } = await (
    await page.request.post("/api/lists", { data: { slug, name, tags: ["past-arc"] } })
  ).json();
  try {
    await page.goto("/lists");
    await page.getByRole("textbox", { name: "Search saved lists" }).fill(name);
    const edit = page.getByRole("button", { name: `Edit ${name}`, exact: true });
    await activate(edit, info);
    const editor = page.getByRole("dialog", { name: "Edit list", exact: true });
    const archive = editor.getByRole("checkbox", { name: "Archived", exact: true });
    const remove = editor.getByRole("button", { name: "Delete", exact: true });
    const cancel = editor.getByRole("button", { name: "Cancel", exact: true });
    const save = editor.getByRole("button", { name: "Save", exact: true });
    const boxes = await Promise.all(
      [remove, cancel, save].map((button) => button.boundingBox()),
    );
    const [left, middle, right] = boxes;
    expect(left).not.toBeNull();
    expect(middle).not.toBeNull();
    expect(right).not.toBeNull();
    if (page.viewportSize()!.width >= 380) {
      expect(left!.y).toBeCloseTo(middle!.y, 0);
      expect(middle!.y).toBeCloseTo(right!.y, 0);
      expect(left!.x + left!.width).toBeLessThan(middle!.x);
      expect(middle!.x + middle!.width).toBeLessThan(right!.x);
    }
    await insideViewport(page, save);
    await info.attach("Edit list footer", {
      body: await editor.screenshot(),
      contentType: "image/png",
    });

    await archive.check();
    await activate(save, info);
    await expect(editor).toBeHidden();
    await expect(edit).toBeHidden();
    const show = page.getByRole("tab", { name: /\bAll$/ });
    await expect(page.getByRole("tab", { name: /\bActive$/ })).toBeFocused();
    await activate(show, info);
    await expect(page.getByRole("row", { name: new RegExp(name) })).toContainText(
      "Archived",
    );

    await page.reload();
    await expect(show).toHaveAttribute("aria-selected", "true");
    await expect(edit).toBeVisible();
    await page.goto(`/lists/${slug}`);
    await expect(
      page.getByRole("heading", { name: /Old campaign notes.*Archived/ }),
    ).toBeVisible();
    await activate(
      page.getByRole("button", { name: "List actions", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Edit list", exact: true }),
      info,
    );
    await expect(archive).toBeChecked();
    await archive.uncheck();
    await activate(save, info);
    await expect(editor).toBeHidden();
    await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
    await page.goto("/lists");
    await expect(edit).toBeVisible();
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("confirmations focus Cancel and hold their anchor through errors and viewport changes", async ({
  page,
}, info) => {
  const slug = `modal-confirm-${info.project.name}-${Date.now()}`;
  const { list } = await (
    await page.request.post("/api/lists", {
      data: { slug, name: "Modal confirmation", tags: [] },
    })
  ).json();
  try {
    await page.goto(`/lists/${slug}`);
    await activate(
      page.getByRole("button", { name: "List actions", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Edit list", exact: true }),
      info,
    );
    const editor = page.getByRole("dialog", { name: "Edit list", exact: true });
    const trigger = editor.getByRole("button", { name: "Delete", exact: true });
    await activate(trigger, info);
    const dialog = page.getByRole("dialog", {
      name: "Delete Modal confirmation?",
      exact: true,
    });
    const cancel = dialog.getByRole("button", { name: "Cancel", exact: true });
    await expect(cancel).toBeFocused();
    const top = (await dialog.boundingBox())!.y;
    await page.route(`**/api/lists/${list.list_key}`, async (route) => {
      if (route.request().method() !== "DELETE") return route.continue();
      await route.fulfill({
        status: 400,
        contentType: "application/json",
        body: JSON.stringify({
          code: "invalid_request",
          message:
            "The list is being edited. Close the other edit and try again. ".repeat(12),
        }),
      });
    });
    await activate(
      dialog.getByRole("button", { name: "Delete list", exact: true }),
      info,
    );
    await expect(dialog.getByRole("alert")).toContainText(
      "Delete list could not be confirmed",
    );
    expect((await dialog.boundingBox())!.y).toBeCloseTo(top, 1);
    await insideViewport(page, cancel);
    await page.setViewportSize({ ...page.viewportSize()!, height: 400 });
    await expect
      .poll(
        async () =>
          (await cancel.boundingBox())!.y + (await cancel.boundingBox())!.height,
      )
      .toBeLessThanOrEqual(385);
    await insideViewport(page, cancel);
    await page.setViewportSize({ width: 320, height: 208 });
    await activate(cancel, info);
    await expect(trigger).toBeFocused();
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("settings saves stay in the originating index and direct edit links close to details", async ({
  page,
}, info) => {
  const suffix = `${info.project.name}-${Date.now()}`;
  const encounterName = `Bridge watch ${suffix}`;
  const listSlug = `session-prep-${suffix}`;
  const createdEncounter = await page.request.post("/api/encounters", {
    data: { name: encounterName },
  });
  expect(createdEncounter.ok()).toBeTruthy();
  const { encounter } = await createdEncounter.json();
  const createdList = await page.request.post("/api/lists", {
    data: { slug: listSlug, name: `Session prep ${suffix}` },
  });
  expect(createdList.ok()).toBeTruthy();
  const { list } = await createdList.json();
  const encounterEditor = page.getByRole("dialog", { name: "Settings", exact: true });
  const listEditor = page.getByRole("dialog", { name: "Edit list", exact: true });
  try {
    await page.goto("/encounters");
    const encounterTrigger = page.getByRole("button", {
      name: `Edit ${encounterName}`,
    });
    await activate(encounterTrigger, info);
    const duration = encounterEditor.getByRole("spinbutton", {
      name: "Round duration",
    });
    await expect(duration).toHaveAccessibleDescription("In seconds");
    await duration.fill("8");
    await activate(
      encounterEditor.getByRole("button", { name: "Save", exact: true }),
      info,
    );
    await expect(encounterEditor).toBeHidden();
    await expect(encounterTrigger).toBeFocused();
    await expect(page).toHaveURL(/\/encounters$/);
    await page.goto(`/encounters/${encounter.slug}/edit`);
    await expect(duration).toHaveValue("8");
    await activate(
      encounterEditor.getByRole("button", { name: "Cancel", exact: true }),
      info,
    );
    await expect(page).toHaveURL(new RegExp(`/encounters/${encounter.slug}$`));
    await page.goBack();
    await expect(page).toHaveURL(/\/encounters$/);

    await page.goto("/lists?q=Session");
    const listTrigger = page.getByRole("button", {
      name: `Edit ${list.name}`,
      exact: true,
    });
    await activate(listTrigger, info);
    const description = listEditor.getByRole("textbox", { name: "Description" });
    await expect(description).toBeVisible();
    await replaceMarkdown(description, "Saved from the filtered index");
    await activate(listEditor.getByRole("button", { name: "Save", exact: true }), info);
    await expect(listEditor).toBeHidden();
    await expect(listTrigger).toBeFocused();
    await expect(page).toHaveURL(/\/lists\?q=Session$/);
    await page.goto(`/lists/${listSlug}/edit`);
    await expect
      .poll(() => markdownSource(description))
      .toBe("Saved from the filtered index");
    await activate(
      listEditor.getByRole("button", { name: "Cancel", exact: true }),
      info,
    );
    await expect(page).toHaveURL(new RegExp(`/lists/${listSlug}$`));
    await page.goBack();
    await expect(page).toHaveURL(/\/lists\?q=Session$/);
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});
