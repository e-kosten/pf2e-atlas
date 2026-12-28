import { expect, type Locator } from "@playwright/test";

type Sample = "text" | "radio" | "edge" | "ring" | "fill" | "stroke";

// For flat, solid surfaces. Inspect gradients, masks and overlapping layers visually.
export async function renderedContrast(locator: Locator, sample: Sample = "text") {
  let ratio = 0;
  await expect
    .poll(async () => {
      ratio = await locator.evaluate(async (element, sample) => {
        const radio = sample === "radio";
        const root = radio ? element.closest("label")! : element;
        await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
        getComputedStyle(root).getPropertyValue("color");
        await Promise.all(
          root
            .getAnimations({ subtree: true })
            .filter(
              (animation) =>
                animation.effect?.getComputedTiming().iterations !== Infinity,
            )
            .map((animation) => animation.finished.catch(() => {})),
        );
        if (!root.isConnected) return 0;
        const ink = radio ? root.lastElementChild! : root;
        // Let the browser resolve color-mix, modern color spaces and alpha.
        const ctx = document
          .createElement("canvas")
          .getContext("2d", { willReadFrequently: true })!;
        const stack = [];
        for (
          let current: Element | null =
            sample === "edge" || sample === "ring" ? root.parentElement : root;
          current;
          current = current.parentElement
        ) {
          stack.push(getComputedStyle(current).backgroundColor);
        }
        function paint(value: string) {
          ctx.fillStyle = value;
          ctx.fillRect(0, 0, 1, 1);
        }
        stack.reverse().forEach(paint);
        const read = () => Array.from(ctx.getImageData(0, 0, 1, 1).data);
        const background = read();
        if (background[3] !== 255)
          throw new Error("Expected an opaque ancestor surface");
        const style = getComputedStyle(ink);
        const value =
          sample === "edge"
            ? style.borderTopColor
            : sample === "ring"
              ? style.outlineColor
              : sample === "fill" || sample === "stroke"
                ? style[sample]
                : style.color;
        if (value === "none") throw new Error("Missing " + sample);
        paint(value);
        const luminance = (rgb: number[]) =>
          rgb
            .slice(0, 3)
            .map((value) => value / 255)
            .map((value) =>
              value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4,
            )
            .reduce(
              (sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index],
              0,
            );
        const values = [luminance(read()), luminance(background)].sort((a, b) => b - a);
        return (values[0] + 0.05) / (values[1] + 0.05);
      }, sample);
      return ratio;
    })
    .toBeGreaterThan(0);
  return ratio;
}

// During rapid reversals the moving background may remain a sibling of the
// checked label. Require one painted layer matching that label's bounds.
export async function expectRaisedSegment(
  radio: Locator,
  segment: { selected: string; edge: string },
) {
  await expect(radio).toBeChecked();
  await expect
    .poll(() =>
      radio.evaluate(
        (input, { selected, edge }) => {
          const label = input.closest("label")!;
          const rect = label.getBoundingClientRect();
          const layers = Array.from(label.parentElement!.children).filter((child) => {
            const style = getComputedStyle(child);
            return style.backgroundColor === selected && style.boxShadow.includes(edge);
          });
          if (layers.length !== 1) return false;
          const paint = layers[0].getBoundingClientRect();
          return (
            rect.width > 0 &&
            rect.height > 0 &&
            Math.abs(rect.left - paint.left) < 1 &&
            Math.abs(rect.width - paint.width) < 1 &&
            Math.abs(rect.top - paint.top) < 1 &&
            Math.abs(rect.height - paint.height) < 1
          );
        },
        { selected: cssRgb(segment.selected), edge: cssRgb(segment.edge) },
      ),
    )
    .toBe(true);
}

export function cssRgb(hex: string) {
  return (
    "rgb(" +
    hex
      .slice(1)
      .match(/../g)!
      .map((part) => parseInt(part, 16))
      .join(", ") +
    ")"
  );
}
