# Getting started with PF2e Atlas

[Install Atlas and run setup](../README.md#quick-start) before your first session.
If you installed the desktop app, open **PF2e Atlas**. If you installed the
standalone CLI with the web UI, open Atlas in your browser:

```bash
atlas web --open
```

Keep that terminal running while you use the browser. Atlas prints its local
address if you need to open it yourself. Press Ctrl+C in the terminal when you
have finished; your saved lists and encounters remain available next time.

## Find something

In Search, enter a name such as “Treat Wounds” or a description such as “low level
healing spell.” Open **Kind** and type a label you see on a result, such as
Background. Select **Character creation** to include Background, Ancestry, Class
and Heritage together. Add level, rarity or trait filters to narrow the results.
Leave the search text empty to browse everything matching your filters.

Open a result to read its details. Follow a linked name to preview another
record. **Similar** finds other options based on the selected record;
the header's **Explore** icon shows related records and source links.
See [Search and related records](search.md) for sorting, relationship searches
and optional search settings.

## Collect options in a list

Use **Add to list** from Search, a record, or a linked preview. Choose an existing
list or create one in the picker, and add a note if useful. Notes support multiple
lines. Open Lists to review your collection and edit entry notes. Creatures and
hazards use the combined **Add to list or encounter** picker. Lists and encounters
show the most recently changed first.

Lists are useful for session preparation, spell choices, equipment shortlists
and creatures you may want to use later. Setup updates preserve your collections.

Use **About** to read a list's description or **Edit list** to update it. Add a
note from a selected list item's reader. In both fields, **Write** accepts
Markdown and **Preview** shows the styled result before saving. Type `[[` and at
least two characters of a record name to see up to five suggestions. Choose one
to insert the link, or press Escape to keep what you typed. **Open full search**
carries your text into the full picker. To link words you've already written,
select them and choose the **Record link** icon in the toolbar.

## Find and archive lists and encounters

Open **Lists** or **Encounters** and search by name. Choose **Active**,
**Archived** or **All** to change which results you see. To put something away,
open **⋯** on its row and choose **Archive list** or **Archive encounter**.
Choose **Restore** from the same menu under **Archived** to bring it back.
You can also use the actions menu while the list or encounter is open.
Archived destinations disappear from the add picker. Existing links still work.

Use **Tags** when creating or editing a list or encounter, including **Create & add**
from a record. Type a label and press Enter, or pick a suggestion. A tag like
`Hekat-Senu` on a list also appears as a suggestion for encounters. Archived
items still contribute suggestions. Removing a label affects only the item you
edit. The suggestion disappears when you remove its last use.

To narrow the directory, include or exclude tags. Choices come from the current
tab in that directory. Including several tags matches any of them. Excluding
a tag hides every result with it. Filters stay in the link when you change tabs.

## Prepare and run an encounter

Add a creature or hazard with **Add to list or encounter**, choosing an existing
encounter or creating one. Open Encounters to review the roster and add your PCs.
Open the roster’s **Add** menu and choose **Existing character** or **Enter
manually** under **Add PC**. Choose a party under **Add party** to add its
members together.
See [saved parties](#saved-parties) for roster and character management.

Use the encounter controls to set initiative, move through turns, adjust HP,
track conditions and spell resources, and roll dice. Close an encounter between
sessions and reopen it to resume from the saved round and participant.

When you're done, choose **Archive** from the encounter or its row in Encounters.
It moves to the **Archived** tab and disappears from the ordinary add-to-encounter
picker. Choose **Restore** to return it to **Active** with its roster and turn
intact. To replay the encounter from round one, use the separate reset action.

Select a participant and choose **Add tracker** under Trackers for reminders such
as “Breath Weapon.” Enter a duration and choose whose turn counts it down, at its
start or end. Trackers stay visible as **Elapsed** at zero; use **Restart**
to begin the same countdown again. Editing the duration or timing restarts it;
renaming preserves its progress. New trackers default to the start of their owner's
turn. When a countdown finishes, turn reminders show it once for that boundary.
You can remove it there or close the reminder and keep it. End reminders show the
creature finishing its turn; start reminders show the creature beginning its turn.
When both apply, **Continue** moves from end reminders to start reminders.

For a table ruling that changes a statistic, choose **Add adjustment** under
**Adjustments** in the participant inspector. Choose the statistic and enter
the signed change. Preview the result before applying it. For example, record
Sacrifice Armor as AC −2 for 24 hours, then enter the damage from the triggering
hit after resistance using the HP controls.

**Untyped** adjustments stack by default. Choose **Item**, **Status** or
**Circumstance** to use that modifier type. Bonuses and penalties of the same type
compete separately. For equipment changes already included in the creature's
original statistic, enter the net change. Click an adjusted value to inspect its
calculation. Use **Edit**
to correct the entry, **Apply again** to create a new entry with its own duration,
or **End now** to remove it. Adjustments set to **Until removed** stay active
until ended. Timed adjustments expire on the encounter clock, and overnight
recovery advances their duration.

Timed conditions also accept rounds, minutes, hours or days. With turn timing
configured, one minute counts down over ten normal rounds. For encounters using
longer turns, change **Seconds per round** in encounter settings; the default is 6.
Changing this setting preserves the remaining time of minute/hour/day timers.
Trackers entered in rounds continue to count turns.
Advancing turns updates the remaining count; selecting a turn manually does not.
An ended condition remains visible until you remove it. Existing durations without
turn timing remain reminders until you edit them to choose a timing participant
and boundary.

For a lair action or ritual reminder, choose **Add custom turn** in the
roster. Enter a name and a fixed initiative count, then write the instructions
in Notes. When that row becomes active, read the instructions in the inspector
and select **Next turn** to continue. To add tactics for a specific creature,
edit its Notes in participant settings. Those notes appear above its stat block.

## Use commands or an agent

You can use Atlas from any directory after setup:

```bash
atlas search 'walk through walls' --kind spell --limit 5
atlas record resolve 'Treat Wounds' --pack-name actionspf2e
```

For looking up a specific entry, using filters, managing lists or reading JSON
output, see [CLI examples](cli-examples.md).

To give your AI agent instructions for using Atlas:

```bash
atlas agent skills install
```

Choose your agent and whether to install for one project or all projects. See
[agent skill installation](installation.md#agent-skill) for supported agents and
updating the skill after an Atlas upgrade.

## If setup or startup needs attention

Check what is missing before changing your data:

```bash
atlas setup --check
```

Follow the reported action, then rerun `atlas setup` if preparation is needed.
See [Setup and maintenance](setup-and-maintenance.md) for offline use, cache cleanup
and custom paths, or [Installation](installation.md) to update Atlas.

## Saved parties

Open **Characters → Parties** and choose **New party**. Give the party a name,
then use **Add PC** on its roster. **Existing character** adds a saved PC to
the party. **Enter manually** needs only a name. A character can belong to
several parties, and **Characters → All characters** includes PCs without a party.

For a Pathbuilder character, copy the text from Pathbuilder’s **Export JSON**.
Choose **Add PC → From Pathbuilder** in **Characters** or in a party roster.
Paste the JSON and choose **Continue**. Choose **Review imported rule links**
beside the link count to inspect the suggested matches. Use **Link rule…**
or **Change link**, read a search result, and choose **Link this rule**. You
can leave entries unlinked and resolve them later. Close the rule links dialog
and choose **Add character** or **Add to party** to save the character and
your chosen links. In an encounter, use **Add → Existing character** to add
the imported PC. PCs entered manually in an encounter are also saved in
Characters for reuse.

Open a character by name to see its party memberships and sheet. **Checks**
starts with attribute modifiers, followed by other check and defense details.
Open a skill modifier to see what adds up to its total. An Untrained skill
starts with +0 proficiency. A **verified subtotal** lists the known contributions
and identifies what Atlas could not verify. Select a linked equipment name to
read the item rule. **Pathbuilder reported modifiers** shows the values reported
by the export. Bonuses that require a specific action apply only to that check.
The import preview updates Checks when a changed rule link affects a modifier.
Open **Profile** for available details such as ancestry, class, and languages.
Use **Find in character** to jump to an action, check, feat, spell, piece of
equipment, or profile detail. On a narrow sheet, use the section picker beside
Find. In **Magic**, the sheet opens on prepared spells when the import includes
them. When the source supports a calculation, **Magic** shows spell attack and
DC under standard proficiency, including shared proficiency for supported innate
spells. Select a value to see its breakdown. A proficiency
rank marked **reported** comes from the casting entry in the source. Use **Focus
spells** and **Innate spells** to reach those sections when present. In
**Inventory**, **Known formulas** links to the character’s formulas. In an encounter, the PC reference shows the participant’s live HP.
An imported sheet describes the exported build. Unavailable values stay empty,
and a manually entered character can be filled in later with **Import from
Pathbuilder**. Published pregens open the same read-only sheet from Explore.
Use the link icon beside an unlinked entry, such as a feat in **Progression**,
to search for its rule. Review the match and choose **Link this rule** to save
it and return to the entry. To review the whole import, choose **Character
actions → Review imported rule links** on the sheet or in the encounter character
drawer. Use **Change link** to correct a match. **Use automatic match** restores
the original match when available. **Character actions → New import from
Pathbuilder** updates the saved import and its live rules in linked encounters.
Open **Character actions → Additional import details** to read retained details
when they are available.

Use the roster’s row actions to reorder or remove a character. Open **Party
actions → Rename party** to change its name. **Set character levels…** shows
current levels and lets you choose which characters to update. For example,
select two level-7 PCs, enter level 8, then choose **Set 2 characters to level 8**.
Shared characters receive the new level in every party they belong to.

Removing a character from a party or deleting a party preserves the characters.
To delete a saved character, open **All characters**, select the trash button
beside their name, and confirm with **Delete character**. This removes their party
memberships and detaches their live rules. PCs already in encounters keep their names, levels,
HP and initiative.
