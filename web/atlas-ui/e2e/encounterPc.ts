import { expect, type Page } from "@playwright/test";
import type { EncounterParticipantView } from "../src/generated/atlas";

const seeded = new WeakMap<Page, string[]>();

export async function addEncounterPc(
  page: Page,
  path: string,
  {
    data,
  }: {
    data: {
      display_name: string;
      max_hp?: number;
      current_hp?: number;
      initiative?: number;
    };
  },
) {
  const detail = await page.request.get(path);
  expect(detail.ok(), await detail.text()).toBe(true);
  const response = await page.request.post(`${path}/participants/character`, {
    data: {
      request_id: crypto.randomUUID(),
      expected_encounter_revision: (await detail.json()).revision,
      source: {
        kind: "manual",
        name: data.display_name,
        max_hp: data.max_hp,
        initiative: data.initiative,
      },
    },
  });
  expect(response.ok(), await response.text()).toBe(true);
  const { character_key, participant_key } = await response.json();
  const keys = seeded.get(page) ?? [];
  keys.push(character_key);
  seeded.set(page, keys);

  if (data.current_hp != null && data.current_hp !== data.max_hp) {
    const updated = await page.request.get(path);
    expect(updated.ok(), await updated.text()).toBe(true);
    const participant = (await updated.json()).participants.find(
      (actor: EncounterParticipantView) => actor.participant_key === participant_key,
    );
    const edit = await page.request.post(`${path}/participants/${participant_key}/hp`, {
      data: {
        request_id: crypto.randomUUID(),
        expected_revision: participant.revision,
        action: { kind: "set_current", input: String(data.current_hp) },
      },
    });
    expect(edit.ok(), await edit.text()).toBe(true);
  }
  return response;
}

export async function cleanupEncounterPcs({ page }: { page: Page }) {
  for (const key of seeded.get(page) ?? []) {
    const path = `/api/characters/${key}`;
    const current = await page.request.get(path);
    if (current.status() === 404) continue;
    expect(current.ok(), await current.text()).toBe(true);
    const removed = await page.request.delete(path, {
      data: { expected_revision: (await current.json()).character_revision },
    });
    expect(removed.ok(), await removed.text()).toBe(true);
  }
  seeded.delete(page);
}
