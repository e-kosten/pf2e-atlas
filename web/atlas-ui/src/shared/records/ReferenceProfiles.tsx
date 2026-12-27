import { useContextualReader } from "./recordExploreLocation";
import { Fragment } from "react";
import { ReferenceValue, ReferenceValues } from "./ReferenceHelp";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { useAtlasRouter } from "../../app/router";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { recordDestination, searchDestination } from "../../app/destinations";
import {
  DEFAULT_SEARCH_STATE,
  searchStateQueryString,
  type BrowseResultSort,
} from "../filters/searchState";
import { useSearchProfile } from "../search/SearchProfileContext";
import { Typography } from "antd";
import { Children, cloneElement, isValidElement, type ReactNode } from "react";
import type {
  RecordBodyView,
  ClassChoiceView,
  ClassFeatureView,
  ClassJournalView,
  ClassReferenceView,
  ClassSpellSearchView,
  ClassScheduleKind,
  RecordNavigationView,
  QueryPredicate,
  FactView,
  NumberFactView,
  ReferenceGrantView,
  AttributeChoiceView,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { FactRow, NumberFact, scalarFactText } from "./presentationFacts";
import { renderIwr } from "./ActorReference";
import "../../styles/ui/reference-profiles.css";
export function renderReferenceFact<T>({
  label,
  fact,
  format = scalarFactText,
  unit = "",
  optional = false,
  emptyLabel,
  renderValue,
}: {
  label: string;
  fact: FactView<T> | NumberFactView;
  format?: (value: T) => string;
  unit?: string;
  optional?: boolean;
  emptyLabel?: string;
  renderValue?: (value: T) => ReactNode;
}) {
  if (
    fact.state === "not_applicable" ||
    (optional && ["missing", "null"].includes(fact.state))
  )
    return null;
  const value = fact.value;
  if (
    fact.state === "value" &&
    (value === "" || (Array.isArray(value) && value.length === 0))
  )
    return emptyLabel ? <FactRow label={label}>{emptyLabel}</FactRow> : null;
  return (
    <FactRow label={label}>
      {fact.state === "value" && value !== null ? (
        "adjustment" in fact ? (
          <NumberFact
            fact={fact}
            label={label}
            format={(number) => format(number as T)}
            unit={unit}
          />
        ) : (
          <>{renderValue ? renderValue(value as T) : `${format(value as T)}${unit}`}</>
        )
      ) : (
        <span className="muted">Unavailable</span>
      )}
    </FactRow>
  );
}
export const ReferenceFact = renderReferenceFact;

const alternatives = (values: unknown[]) => values.map(scalarFactText).join(" or ");
const choices = (slots: AttributeChoiceView[]) =>
  slots.map((slot, index) => (
    <Fragment key={index}>
      {index > 0 && ", "}
      {slot.choices.state !== "value" || !slot.choices.value ? (
        "Unavailable"
      ) : slot.free_choice ? (
        "Free"
      ) : (
        <ReferenceValues values={slot.choices.value} separator=" or " />
      )}
    </Fragment>
  ));
export function referenceRows(rows: ReactNode[]) {
  return Children.toArray(rows).map((row) =>
    isValidElement(row) ? cloneElement(row, { key: row.key }) : row,
  );
}

function renderFactGroup(rows: ReactNode[], stacked = false) {
  const visibleRows = referenceRows(rows);
  return visibleRows.length ? (
    <div className={stacked ? "reference-profile__groups" : "reference-profile__facts"}>
      {visibleRows}
    </div>
  ) : null;
}

function Group({
  title,
  rows,
  stacked,
}: {
  title?: string;
  rows: ReactNode[];
  stacked?: boolean;
}) {
  const content = renderFactGroup(rows, stacked);
  return content ? (
    <section className="reference-profile__section">
      {title && <h3>{title}</h3>}
      {content}
    </section>
  ) : null;
}
function Grants({
  fact,
  onReference,
  spells = false,
  showLevels = true,
}: {
  fact: FactView<ReferenceGrantView[]>;
  onReference: RecordReferenceHandler;
  spells?: boolean;
  showLevels?: boolean;
}) {
  if (fact.state !== "value")
    return (
      <ReferenceFact
        label={spells ? "Granted spells" : "Granted features"}
        fact={fact}
        optional
      />
    );
  if (!fact.value?.length) return null;
  const grants = showLevels
    ? [...fact.value].sort(
        (a, b) =>
          (a.level.value ?? Number.MAX_SAFE_INTEGER) -
          (b.level.value ?? Number.MAX_SAFE_INTEGER),
      )
    : fact.value;
  return (
    <section className="reference-profile__section">
      <h3>{spells ? "Granted spells" : "Granted features"}</h3>
      <ul className="reference-profile__grants">
        {grants.map((grant, index) => (
          <li key={`${grant.target.value}-${index}`}>
            {showLevels && (
              <span className="reference-profile__grant-level">
                {spells ? "Rank" : "Level"}{" "}
                {grant.level.state === "value" ? grant.level.value : "unavailable"}
              </span>
            )}
            {grant.navigation ? (
              <Typography.Link
                href={destinationHref(
                  recordDestination({
                    recordKey: grant.navigation.record_key,
                    selection: grant.navigation,
                  }),
                )}
                onClick={(event) => {
                  if (!isPrimaryActivation(event)) return;
                  event.preventDefault();
                  onReference(
                    grant.navigation!.record_key,
                    event.currentTarget,
                    grant.navigation!,
                  );
                }}
              >
                {grant.name.value ?? "Unnamed reference"}
              </Typography.Link>
            ) : (
              <span>{grant.name.value ?? "Reference unavailable"}</span>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
const scheduleLabels: Record<ClassScheduleKind, string> = {
  ancestry_feat: "Ancestry feat",
  class_feat: "Class feat",
  general_feat: "General feat",
  skill_feat: "Skill feat",
  skill_increase: "Skill increase",
};

export function ClassRecordLink({
  children,
  navigation,
  landing,
  onReference,
}: {
  children: ReactNode;
  navigation: RecordNavigationView;
  landing?: RecordNavigationView | null;
  onReference?: RecordReferenceHandler;
}) {
  return (
    <Typography.Link
      href={destinationHref(
        recordDestination({
          recordKey: navigation.record_key,
          selection: navigation,
          landing: landing ?? undefined,
        }),
      )}
      onClick={(event) => {
        if (!onReference || !isPrimaryActivation(event)) return;
        event.preventDefault();
        onReference(
          navigation.record_key,
          event.currentTarget,
          navigation,
          landing ?? undefined,
        );
      }}
    >
      {children}
    </Typography.Link>
  );
}

function ClassChoice({
  choice,
  onReference,
}: {
  choice: ClassChoiceView;
  onReference: RecordReferenceHandler;
}) {
  const label = choice.navigation ? (
    <ClassRecordLink navigation={choice.navigation} onReference={onReference}>
      {choice.label}
    </ClassRecordLink>
  ) : (
    choice.label
  );
  return choice.options.length > 0 ? (
    <>
      {label} <ReferenceValues values={choice.options} separator=" or " />
    </>
  ) : (
    label
  );
}

type ClassFeatureLink = (
  navigation: RecordNavigationView,
  name: string,
  occurrence: string,
) => ReactNode;

function ClassFeature({
  feature,
  journal,
  onReference,
  featureLink,
  occurrence,
}: {
  feature: ClassFeatureView;
  journal?: ClassJournalView | null;
  onReference: RecordReferenceHandler;
  featureLink?: ClassFeatureLink;
  occurrence: string;
}) {
  const { grant, kind } = feature;
  const name = grant.name.value ?? "Reference unavailable";
  const choiceLink =
    grant.navigation &&
    journal?.choices.find(
      (choice) => choice.feature_key === grant.navigation?.record_key,
    );
  return (
    <>
      {grant.navigation
        ? (featureLink?.(grant.navigation, name, occurrence) ?? (
            <ClassRecordLink navigation={grant.navigation} onReference={onReference}>
              {name}
            </ClassRecordLink>
          ))
        : name}
      {kind === "choice" && <span className="muted"> (choose an option)</span>}
      {kind === "choice_benefit" && (
        <span className="muted">
          {" (depends on "}
          {feature.depends_on ? (
            <ClassChoice choice={feature.depends_on} onReference={onReference} />
          ) : (
            "your choice"
          )}
          {")"}
        </span>
      )}
      {journal && choiceLink && (
        <>
          {" · "}
          <ClassRecordLink
            navigation={journal.navigation}
            landing={choiceLink.landing}
            onReference={onReference}
          >
            {choiceLink.label === name ? "Options in class rules" : choiceLink.label}
          </ClassRecordLink>
        </>
      )}
    </>
  );
}

const classBrowseSort: BrowseResultSort = {
  kind: "attributes",
  rules: [{ field: "level", direction: "asc" }],
};

export function ClassBrowseLink({
  predicate,
  children,
  onBrowse,
}: {
  predicate: QueryPredicate;
  onBrowse?: (trigger: HTMLElement) => void;
  children: ReactNode;
}) {
  const contextual = useContextualReader();
  const profile = useSearchProfile();
  const router = useAtlasRouter();
  const route = searchDestination({
    query: searchStateQueryString(
      { ...DEFAULT_SEARCH_STATE, filter: predicate, sort: classBrowseSort },
      profile.id ?? profile.pendingUrlProfile,
    ),
  });
  return (
    <Typography.Link
      href={destinationHref(route)}
      target={contextual ? "_blank" : undefined}
      rel={contextual ? "noopener" : undefined}
      onClick={(event) => {
        if (contextual || !isPrimaryActivation(event)) return;
        event.preventDefault();
        onBrowse?.(event.currentTarget);
        void navigateDestination(
          route,
          { searchBrowseSort: classBrowseSort, dismissReadingOverlays: true },
          router,
        );
      }}
    >
      {children}
    </Typography.Link>
  );
}

function ClassSpellSearchLinks({ search }: { search: ClassSpellSearchView }) {
  const traditions = search.traditions.map(({ label, predicate }) => (
    <ClassBrowseLink key={label} predicate={predicate}>
      {label}
    </ClassBrowseLink>
  ));
  const focus = search.focus && (
    <ClassBrowseLink predicate={search.focus.predicate}>
      {search.focus.label}
    </ClassBrowseLink>
  );
  return search.tradition_choice ? (
    <>
      <div>
        <span className="muted">{search.tradition_choice}</span>
        <div className="reference-profile__class-links">{traditions}</div>
      </div>
      {focus}
    </>
  ) : (
    <div className="reference-profile__class-links">
      {traditions}
      {focus}
    </div>
  );
}

export function ClassAdvancement({
  value,
  onReference,
  featureLink,
  casting,
  headingLevel: Heading = "h3",
  renderHeading,
}: {
  value: Pick<ClassReferenceView, "advancement" | "journal" | "feat_search">;
  onReference: RecordReferenceHandler;
  featureLink?: ClassFeatureLink;
  casting?: ReactNode;
  headingLevel?: "h2" | "h3";
  renderHeading?: (title: string) => React.ReactNode;
}) {
  const { levels, unplaced_features, unavailable_schedules, features_state } =
    value.advancement;
  const journal = value.journal;
  if (
    levels.length === 0 &&
    unplaced_features.length === 0 &&
    unavailable_schedules.length === 0 &&
    features_state === "value" &&
    !value.feat_search &&
    !casting &&
    !journal?.advancement
  )
    return null;
  return (
    <section className="reference-profile__section">
      <div className="reference-profile__advancement-heading">
        {renderHeading?.("Advancement by level") ?? (
          <Heading>Advancement by level</Heading>
        )}
        {(value.feat_search || journal?.advancement) && (
          <div className="reference-profile__class-links">
            {journal?.advancement && (
              <ClassRecordLink
                navigation={journal.navigation}
                landing={journal.advancement}
                onReference={onReference}
              >
                Full advancement table
              </ClassRecordLink>
            )}
            {value.feat_search && (
              <ClassBrowseLink predicate={value.feat_search.predicate}>
                {value.feat_search.label}
              </ClassBrowseLink>
            )}
          </div>
        )}
      </div>
      {casting}
      {levels.length > 0 && (
        <table
          className="reference-profile__advancement"
          aria-label="Advancement by level"
        >
          <thead>
            <tr>
              <th scope="col">Level</th>
              <th scope="col">Features and choices</th>
            </tr>
          </thead>
          <tbody>
            {levels.map((level) => (
              <tr key={level.level}>
                <th scope="row">{level.level}</th>
                <td>
                  {level.features.map((feature, index) => (
                    <Fragment key={`${feature.grant.target.value}-${index}`}>
                      {index > 0 && ", "}
                      <ClassFeature
                        feature={feature}
                        journal={journal}
                        onReference={onReference}
                        featureLink={featureLink}
                        occurrence={`${level.level}:${index}`}
                      />
                    </Fragment>
                  ))}
                  {level.choices.map(({ kind, search, progression }, index) => (
                    <Fragment key={progression?.witness ?? kind}>
                      {(level.features.length > 0 || index > 0) && ", "}
                      {progression ? (
                        <ProgressionSubjectLink
                          subject={progression.subject}
                          visitScope={progression.visit_scope}
                          label={progression.title}
                          accessibleLabel={progression.title}
                          openOptions
                        >
                          {scheduleLabels[kind]}
                        </ProgressionSubjectLink>
                      ) : search ? (
                        <ClassBrowseLink predicate={search}>
                          {scheduleLabels[kind]}
                        </ClassBrowseLink>
                      ) : (
                        scheduleLabels[kind]
                      )}
                    </Fragment>
                  ))}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {unplaced_features.length > 0 && (
        <>
          <h4>Features with no listed level</h4>
          <ul>
            {unplaced_features.map((feature, index) => (
              <li key={`${feature.grant.target.value}-${index}`}>
                <ClassFeature
                  feature={feature}
                  journal={journal}
                  onReference={onReference}
                  featureLink={featureLink}
                  occurrence={`unplaced:${index}`}
                />
              </li>
            ))}
          </ul>
        </>
      )}
      {features_state !== "value" && (
        <ReferenceFact
          label="Listed class features"
          fact={{ state: features_state, value: null }}
        />
      )}
      {unavailable_schedules.map(({ kind, state }) => (
        <ReferenceFact
          key={kind}
          label={scheduleLabels[kind] + " schedule"}
          fact={{ state, value: null }}
        />
      ))}
    </section>
  );
}
export function ReferenceProfiles({
  body,
  onReference,
  children,
}: {
  body: RecordBodyView;
  onReference: RecordReferenceHandler;
  children: ReactNode;
}) {
  if (body.kind === "heritage") {
    const ancestry = renderReferenceFact({
      label: "Ancestry",
      fact: body.value.ancestry,
      optional: true,
    });
    return ancestry || children ? (
      <div className="reference-profile">
        {ancestry}
        {children}
      </div>
    ) : null;
  }
  if (body.kind === "ancestry") {
    const v = body.value;
    return (
      <div className="reference-profile">
        <Group
          rows={[
            renderReferenceFact({ label: "HP", fact: v.hit_points }),
            renderReferenceFact({ label: "Speed", fact: v.speed, unit: " feet" }),
            renderReferenceFact({
              label: "Size",
              fact: v.size,
              renderValue: (value) => <ReferenceValue value={value} />,
            }),
            renderReferenceFact({
              label: "Vision",
              fact: v.vision,
              renderValue: (value) => <ReferenceValue value={value} />,
            }),
            renderReferenceFact({ label: "Hands", fact: v.hands, optional: true }),
            renderReferenceFact({
              label: "Reach",
              fact: v.reach,
              unit: " feet",
              optional: true,
            }),
          ]}
        />
        <Group
          rows={[
            renderReferenceFact({
              label: "Attribute boosts",
              fact: v.boosts,
              renderValue: choices,
            }),
            renderReferenceFact({
              label: "Attribute flaws",
              fact: v.flaws,
              renderValue: choices,
            }),
          ]}
        />
        <Group
          rows={[
            renderReferenceFact({
              label: "Languages",
              fact: v.languages,
              renderValue: (values) => <ReferenceValues values={values} />,
              emptyLabel: "None listed",
            }),
            renderReferenceFact({
              label: "Languages",
              fact: v.language_details,
              optional: true,
            }),
            renderReferenceFact({
              label: "Additional language choices",
              fact: v.additional_languages,
              renderValue: (values) => <ReferenceValues values={values} />,
            }),
            renderReferenceFact({
              label: "Additional languages",
              fact: v.additional_language_details,
              optional: true,
            }),
            v.additional_language_count.value !== 0
              ? renderReferenceFact({
                  label: "Additional language slots",
                  fact: v.additional_language_count,
                  optional: true,
                })
              : null,
          ]}
        />
        {children}
        <Grants fact={v.grants} onReference={onReference} showLevels={false} />
      </div>
    );
  }
  if (body.kind === "class") {
    const v = body.value;
    return (
      <div className="reference-profile">
        {children}
        <Group
          rows={[
            v.key_attribute_choice ? (
              <FactRow label="Key attribute">
                {v.key_attribute_choice.options.length > 0 ? (
                  <>
                    <ReferenceValues
                      values={v.key_attribute_choice.options}
                      separator=" or "
                    />
                    {" · Determined by "}
                  </>
                ) : v.key_attributes.value?.length ? (
                  <>
                    <ReferenceValues values={v.key_attributes.value} separator=" or " />
                    {" or an option from "}
                  </>
                ) : (
                  "Determined by "
                )}
                <ClassChoice
                  choice={{ ...v.key_attribute_choice, options: [] }}
                  onReference={onReference}
                />
              </FactRow>
            ) : (
              renderReferenceFact({
                label: "Base key attribute",
                fact: v.key_attributes,
                renderValue: (values) => (
                  <ReferenceValues values={values} separator=" or " />
                ),
              })
            ),
            renderReferenceFact({
              label: v.standard_hit_points ? "HP per level" : "Base HP per level",
              fact: v.hit_points,
              unit: v.standard_hit_points ? " + Constitution modifier" : "",
            }),
          ]}
        />
        <Group
          title="Starting proficiencies"
          stacked
          rows={[
            ...(
              [
                [
                  ["Perception", v.perception],
                  ["Fortitude", v.fortitude],
                  ["Reflex", v.reflex],
                  ["Will", v.will],
                ],
                [
                  ["Simple weapons", v.simple_weapons],
                  ["Martial weapons", v.martial_weapons],
                  ["Advanced weapons", v.advanced_weapons],
                  ["Unarmed attacks", v.unarmed],
                ],
                [
                  ["Unarmored defense", v.unarmored],
                  ["Light armor", v.light_armor],
                  ["Medium armor", v.medium_armor],
                  ["Heavy armor", v.heavy_armor],
                ],
              ] as const
            ).map((group) =>
              renderFactGroup(
                group.map(([label, fact]) => renderReferenceFact({ label, fact })),
              ),
            ),
            v.other_weapons.value
              ? renderReferenceFact({
                  label: v.other_weapons.value,
                  fact: v.other_weapon_rank,
                })
              : null,
            ...v.weapon_exceptions.map(({ label, rank }) => (
              <FactRow key={label} label={label}>
                {rank}
              </FactRow>
            )),
            renderFactGroup([
              v.class_dc && <FactRow label="Class DC">{v.class_dc}</FactRow>,
              v.spellcasting.value !== "Untrained" &&
                renderReferenceFact({ label: "Spellcasting", fact: v.spellcasting }),
              v.casting_choice && (
                <ClassChoice choice={v.casting_choice} onReference={onReference} />
              ),
              v.journal?.spell_slots && (
                <ClassRecordLink
                  navigation={v.journal.navigation}
                  landing={v.journal.spell_slots}
                  onReference={onReference}
                >
                  Spell slots by level
                </ClassRecordLink>
              ),
              v.spell_search && <ClassSpellSearchLinks search={v.spell_search} />,
            ]),
            renderFactGroup([
              renderReferenceFact({
                label: "Trained skills",
                fact: v.trained_skills,
                renderValue: (values) => <ReferenceValues values={values} />,
              }),
              v.starting_skill && (
                <ClassChoice choice={v.starting_skill} onReference={onReference} />
              ),
              v.starting_skill && !v.starting_skill.navigation && v.journal && (
                <ClassRecordLink
                  navigation={v.journal.navigation}
                  landing={v.journal.starting_skills}
                  onReference={onReference}
                >
                  Starting skill rules
                </ClassRecordLink>
              ),
              renderReferenceFact({
                label: "Additional skills",
                fact: v.additional_skills,
                unit: " + Intelligence modifier",
              }),
            ]),
          ]}
        />
        {v.journal && v.journal.choices.some((choice) => !choice.feature_key) && (
          <div className="reference-profile__class-links">
            {v.journal.choices
              .filter((choice) => !choice.feature_key)
              .map(({ label, landing }) => (
                <ClassRecordLink
                  key={label}
                  navigation={v.journal!.navigation}
                  landing={landing}
                  onReference={onReference}
                >
                  {label}
                </ClassRecordLink>
              ))}
          </div>
        )}
        <ClassAdvancement value={v} onReference={onReference} />
      </div>
    );
  }
  if (body.kind === "deity") {
    const v = body.value;
    return (
      <div className="reference-profile">
        <Group
          title="Devotee benefits"
          rows={[
            renderReferenceFact({
              label: "Divine attributes",
              fact: v.attributes,
              renderValue: (values) => (
                <ReferenceValues values={values} separator=" or " />
              ),
            }),
            renderReferenceFact({
              label: "Divine font",
              fact: v.fonts,
              format: alternatives,
              emptyLabel: "None listed",
            }),
            renderReferenceFact({
              label: "Divine skill",
              fact: v.skills,
              renderValue: (values) => <ReferenceValues values={values} />,
            }),
            renderReferenceFact({
              label: "Favored weapon",
              fact: v.favored_weapons,
              format: alternatives,
            }),
            renderReferenceFact({
              label: "Domains",
              fact: v.primary_domains,
              renderValue: (values) => <ReferenceValues values={values} />,
            }),
            renderReferenceFact({
              label: "Alternate domains",
              fact: v.alternate_domains,
              renderValue: (values) => <ReferenceValues values={values} />,
            }),
            renderReferenceFact({
              label: "Sanctification",
              fact: v.sanctification,
              optional: true,
              format: (s) =>
                `${s.requirement.value === "must" ? "Must choose" : s.requirement.value === "can" ? "Can choose" : "Requirement unavailable"} ${s.choices.value?.join(" or ") ?? "Unavailable"}`,
            }),
          ]}
        />
        <Grants fact={v.spells} onReference={onReference} spells />
        {children}
      </div>
    );
  }
  if (body.kind === "vehicle") {
    const v = body.value;
    return (
      <div className="reference-profile">
        <Group
          title="Operation"
          rows={[
            renderReferenceFact({ label: "Crew", fact: v.crew }),
            renderReferenceFact({ label: "Passengers", fact: v.passengers }),
            renderReferenceFact({ label: "Speed", fact: v.speed }),
            renderReferenceFact({ label: "Piloting", fact: v.piloting }),
          ]}
        />
        {children}
        <Group
          title="Defenses"
          stacked
          rows={[
            renderFactGroup([
              renderReferenceFact({ label: "AC", fact: v.defenses.armor_class }),
              renderReferenceFact({ label: "HP", fact: v.defenses.hit_points }),
              renderReferenceFact({ label: "Hardness", fact: v.defenses.hardness }),
            ]),
            renderReferenceFact({
              label: "Fortitude",
              fact: v.fortitude,
              format: (n) => `${Number(n) >= 0 ? "+" : ""}${n}`,
            }),
            renderIwr({ label: "Immunities", fact: v.defenses.immunities }),
            renderIwr({ label: "Weaknesses", fact: v.defenses.weaknesses }),
            renderIwr({ label: "Resistances", fact: v.defenses.resistances }),
          ]}
        />
        <Group
          title="Collision"
          rows={[
            renderReferenceFact({ label: "Damage", fact: v.collision_damage }),
            renderReferenceFact({ label: "DC", fact: v.collision_dc }),
          ]}
        />
        <Group
          rows={[
            renderReferenceFact({ label: "Price", fact: v.price_gp, unit: " gp" }),
            renderReferenceFact({
              label: "Size",
              fact: v.size,
              renderValue: (value) => <ReferenceValue value={value} />,
            }),
            renderReferenceFact({ label: "Length", fact: v.length, unit: " feet" }),
            renderReferenceFact({ label: "Width", fact: v.width, unit: " feet" }),
            renderReferenceFact({ label: "Height", fact: v.height, unit: " feet" }),
          ]}
        />
      </div>
    );
  }
  if (body.kind === "army") {
    const v = body.value;
    return (
      <div className="reference-profile">
        <Group
          rows={[renderReferenceFact({ label: "Army type", fact: v.army_type })]}
        />
        {children}
        <Group
          title="Defenses"
          rows={[
            ...(
              [
                ["AC", v.armor_class],
                ["HP", v.hit_points],
                ["Rout threshold", v.rout_threshold],
                ["Maneuver", v.maneuver],
                ["Morale", v.morale],
              ] as const
            ).map(([label, fact]) => renderReferenceFact({ label, fact })),
            renderIwr({ label: "Immunities", fact: v.immunities }),
            renderIwr({ label: "Weaknesses", fact: v.weaknesses }),
            renderIwr({ label: "Resistances", fact: v.resistances }),
          ]}
        />
        <Group
          title="Scouting and logistics"
          rows={[
            ...(
              [
                ["Scouting", v.scouting],
                ["Consumption", v.consumption],
                ["Recruitment DC", v.recruitment_dc],
                ["Starting ammunition", v.ammunition],
                ["Starting potions", v.potions],
              ] as const
            ).map(([label, fact]) => renderReferenceFact({ label, fact })),
            renderReferenceFact({
              label: "Melee weapon",
              fact: v.melee_weapon,
              optional: true,
            }),
            renderReferenceFact({
              label: "Ranged weapon",
              fact: v.ranged_weapon,
              optional: true,
            }),
          ]}
        />
      </div>
    );
  }
  return children;
}
