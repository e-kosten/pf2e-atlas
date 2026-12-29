import { addReviewedRecord } from "../reviewedAddition";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { activate, noPageOverflow, sentinel } from "./reading";

async function watchForCaptionAfterActivation(
  page: Page,
  activated: string,
  captions: string[],
) {
  await page.evaluate(
    ({ selector, captions }) => {
      const observer = new MutationObserver(() => {
        if (
          Array.from(document.querySelectorAll(selector)).some((element) =>
            element.checkVisibility(),
          ) &&
          Array.from(document.querySelectorAll('[role="tooltip"]')).some(
            (element) =>
              captions.includes(element.textContent ?? "") &&
              element.checkVisibility({ visibilityProperty: true }),
          )
        ) {
          document.documentElement.dataset.staleCaption = "true";
        }
      });
      observer.observe(document.body, {
        childList: true,
        subtree: true,
        attributes: true,
      });
    },
    { selector: activated, captions },
  );
}

test("record mode activation clears passive captions", async ({ page }, info) => {
  await page.goto(`/records/${sentinel}`);
  const explore = page.getByRole("button", {
    name: "Explore related records",
    exact: true,
  });
  if (!info.project.use.hasTouch) {
    await explore.hover();
    const tip = page.getByRole("tooltip", { name: "Explore related records" });
    await expect(tip).toBeVisible();
    await tip.hover();
    // The arrow and popup root carry the hover even after the trigger delay.
    await page.waitForTimeout(175);
    await expect(tip).toBeVisible();
    await explore.hover();
  }
  await watchForCaptionAfterActivation(page, '[aria-label="Read document"]', [
    "Explore related records",
    "Read document",
  ]);
  await activate(explore, info);
  await expect(
    page.getByRole("button", { name: "Read document", exact: true }),
  ).toBeVisible();
  // Give a pending enter delay enough time to display a stale or replacement caption.
  await page.waitForTimeout(200);
  await expect(page.getByRole("tooltip")).toHaveCount(0);
  await expect(page.locator("html")).not.toHaveAttribute("data-stale-caption", "true");
  await noPageOverflow(page);
});

test("initiative roll options clear their caption as the menu opens", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Tooltip initiative ${info.project.name}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const participant = await addReviewedRecord(page.request, path, {
      data: { request_id: crypto.randomUUID(), record_ref: sentinel, quantity: 1 },
    });
    expect(participant.ok()).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(page.locator("[data-participant-key]").first(), info);
    await activate(
      page
        .getByRole("button", { name: "Roll initiative", exact: true })
        .filter({ visible: true })
        .first(),
      info,
    );
    const initiative = page.getByRole("dialog", { name: "Initiative", exact: true });
    const rollOptions = initiative.getByRole("button", {
      name: /roll options: normal$/,
    });
    const caption = page.getByRole("tooltip", { name: "Roll options", exact: true });
    await watchForCaptionAfterActivation(
      page,
      '[aria-haspopup="menu"][aria-expanded="true"][aria-label$="roll options: normal"]',
      ["Roll options"],
    );
    if (!info.project.use.hasTouch) {
      await rollOptions.hover();
      await expect(caption).toBeVisible();
      await rollOptions.press("Enter");
    } else {
      await activate(rollOptions, info);
    }
    const fortune = page.getByRole("menuitem", { name: "Fortune", exact: true });
    await expect(fortune).toBeVisible();
    await expect(rollOptions).toHaveAttribute("aria-expanded", "true");
    await page.waitForTimeout(200);
    await expect(caption).toHaveCount(0);
    await expect(page.locator("html")).not.toHaveAttribute(
      "data-stale-caption",
      "true",
    );
    await activate(fortune, info);
    await expect(
      initiative.getByRole("button", { name: /roll options: fortune$/ }),
    ).toHaveAttribute("aria-expanded", "false");
    await expect(fortune).toBeHidden();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(path);
  }
});

for (const scenario of ["focused action", "rapid repeat", "hovered action"] as const) {
  test(
    `Sort Escape respects the tooltip on a ${scenario}`,
    { tag: "@engine" },
    async ({ page }, info) => {
      test.skip(scenario === "hovered action" && !!info.project.use.hasTouch);
      await page.goto("/search");
      const sort = page.getByRole("button", { name: /^Sort:/ });
      await activate(sort, info);
      const popover = page.getByRole("dialog", { name: "Sort results" });
      const direction = popover.getByRole("combobox", { name: "Sort direction 1" });
      const remove = popover.getByRole("button", { name: "Remove sort rule 1" });
      const caption = page.getByRole("tooltip", { name: "Remove sort rule 1" });
      await expect(remove).toBeInViewport({ ratio: 1 });
      if (scenario === "hovered action") {
        await direction.focus();
        await expect(
          page.locator(".ant-popover").filter({ has: popover }),
        ).not.toHaveClass(/ant-zoom-big-(appear|enter)/);
        await remove.hover();
      } else if (info.project.use.hasTouch) {
        // WebKit phone emulation can skip buttons in Tab order.
        await page.keyboard.press("Tab");
        await remove.evaluate((button) => button.focus({ preventScroll: true }));
      } else {
        await direction.focus();
        await page.keyboard.press("Tab");
      }
      const focused = scenario === "hovered action" ? direction : remove;
      await expect(focused).toBeFocused();
      await expect(caption).toBeVisible();

      await page.keyboard.press("Escape");
      if (scenario !== "rapid repeat") {
        await expect(caption).toHaveCount(0);
        await expect(focused).toBeFocused();
        await expect(popover).toBeVisible();
      }
      await page.keyboard.press("Escape");
      await expect(popover).toBeHidden();
      await expect(sort).toBeFocused();
    },
  );
}

test(
  "Escape closes Sort immediately after committing a Select option",
  { tag: "@engine" },
  async ({ page }, info) => {
    await page.goto("/search");
    const sort = page.getByRole("button", { name: /^Sort:/ });
    await activate(sort, info);
    const popover = page.getByRole("dialog", { name: "Sort results" });
    const direction = popover.getByRole("combobox", { name: "Sort direction 1" });
    await direction.press("ArrowDown");
    await expect(direction).toHaveAttribute("aria-expanded", "true");
    await direction.press("ArrowDown");
    await direction.press("Enter");
    await expect(direction).toHaveAttribute("aria-expanded", "false");

    await page.keyboard.press("Escape");
    await expect(popover).toBeHidden();
    await expect(sort).toBeFocused();
    await expect(sort).toHaveAccessibleName("Sort: Name ↓");
  },
);

test(
  "an open tooltip follows a layout shift and closes when its trigger is clipped",
  { tag: "@engine" },
  async ({ page }, info) => {
    await page.goto("/search");
    const settings = page.getByRole("button", { name: "Search settings", exact: true });
    await settings.evaluate((trigger) => {
      const pane = trigger.parentElement!;
      pane.dataset.tooltipTestScroller = "";
      pane.style.display = "flex";
      pane.style.alignItems = "start";
      pane.style.position = "relative";
      pane.style.overflow = "auto";
      pane.style.height = "135px";
      const spacer = document.createElement("span");
      spacer.style.position = "absolute";
      spacer.style.top = "500px";
      spacer.style.width = "1px";
      spacer.style.height = "1px";
      pane.append(spacer);
      trigger.style.transform = "translateY(22px)";
    });
    await page.keyboard.press("Tab");
    await settings.focus();
    const caption = page.getByRole("tooltip");
    await expect(caption).toBeVisible();
    const initial = (await caption.boundingBox())!;
    await settings.evaluate((trigger) => {
      trigger.style.transform = "translateY(52px)";
    });
    await expect
      .poll(async () => (await caption.boundingBox())?.y)
      .toBeCloseTo(initial.y + 30, 0);
    const pane = page.locator("[data-tooltip-test-scroller]");
    const partlyVisible = await settings.evaluate((anchor) => {
      const scroller = anchor.parentElement!;
      const { top, bottom } = anchor.getBoundingClientRect();
      scroller.scrollTop = (top + bottom) / 2 - scroller.getBoundingClientRect().top;
      const bounds = anchor.getBoundingClientRect();
      const clip = scroller.getBoundingClientRect().top;
      return bounds.top < clip && bounds.bottom > clip;
    });
    expect(partlyVisible).toBe(true);
    await page.evaluate(
      () =>
        new Promise<void>((resolve) => {
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
        }),
    );
    await expect(caption).toBeVisible();
    const visibleAtScroll = await pane.evaluate((element) => {
      element.scrollTop = 300;
      const anchor = element.querySelector('[aria-label="Search settings"]')!;
      const bottom = anchor.getBoundingClientRect().bottom;
      return bottom > element.getBoundingClientRect().top;
    });
    expect(visibleAtScroll, "the test scroller must fully clip the anchor").toBe(false);
    await expect(caption).toHaveCount(0);
    await expect(settings).toBeFocused();
    await pane.evaluate((element) => {
      element.scrollTop = 0;
    });
    await page.waitForTimeout(200);
    await expect(caption).toHaveCount(0);
    if (!info.project.use.hasTouch) {
      await settings.evaluate((anchor) => anchor.blur());
      await settings.hover();
      await expect(caption).toBeVisible();
      await pane.evaluate((element) => {
        element.scrollTop = 300;
      });
      await expect(caption).toHaveCount(0);
      await pane.evaluate((element) => {
        element.scrollTop = 0;
      });
      await page.waitForTimeout(200);
      await expect(caption).toHaveCount(0);
      await page.mouse.move(900, 600);
      await settings.hover();
      await expect(caption).toBeVisible();
    }
    await noPageOverflow(page);
  },
);
