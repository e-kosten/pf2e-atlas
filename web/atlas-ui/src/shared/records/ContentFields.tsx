import { useContext } from "react";
import { Button } from "antd";
import { GitFork } from "lucide-react";
import type {
  JournalHeaderLinkView,
  PreparedContentFieldView,
  ProgressionInlineLinkView,
  RecordRelationshipView,
} from "../../generated/atlas";
import type { JournalPassageFocus } from "./journalPassage";
import { PreparedContent, type RecordReferenceHandler } from "./PreparedContent";
import { PrerequisiteContent } from "./PrerequisiteContent";
import { OpenRecordProgression } from "./recordExploreLocation";
import { TraitBadge } from "./TraitBadge";
const contentRoleLabels: Record<string, string> = {
  name: "Name",
  description: "Description",
  notes: "Notes",
  routine: "Routine",
  disable: "Disable",
  reset: "Reset",
  stealth: "Detection details",
  biography: "Biography",
  caption: "Caption",
  tableresult: "Table result",
};
export function ContentFields({
  fields,
  relationships = [],
  onReference,
  inlineAbility = false,
  hideDescriptionHeading = false,
  introduction,
  progressionLinks,
  showProgression,
  documentNavigation = false,
  sectionLanding,
  passageFocus,
  journalLink,
}: {
  journalLink?: JournalHeaderLinkView;
  documentNavigation?: boolean;
  sectionLanding?: string;
  passageFocus?: JournalPassageFocus;
  fields: PreparedContentFieldView[];
  relationships?: RecordRelationshipView[];
  onReference: RecordReferenceHandler;
  inlineAbility?: boolean;
  hideDescriptionHeading?: boolean;
  introduction?: PreparedContentFieldView;
  progressionLinks?: ProgressionInlineLinkView[];
  showProgression?: boolean;
}) {
  const open = useContext(OpenRecordProgression);
  const openProgression =
    showProgression && fields.some(isVisiblePrerequisite) ? open : undefined;
  const visibleFields = fields.filter(contentFieldVisible);
  const prerequisites = visibleFields.filter((field) => field.role === "prerequisite");
  return (
    <>
      {prerequisites.length > 0 && (
        <div className="record-fact record-reference__prerequisites">
          {openProgression ? (
            <div className="record-reference__prerequisite-heading">
              <strong>Prerequisites</strong>
              <Button
                type="text"
                className="record-reference__progression-action"
                icon={<GitFork size={15} aria-hidden="true" />}
                onClick={openProgression}
              >
                Progression
              </Button>
            </div>
          ) : (
            <strong>Prerequisites</strong>
          )}
          <ul>
            {prerequisites.map((field) => (
              <li key={JSON.stringify(field.locator)}>
                <PrerequisiteContent
                  content={field}
                  documentNavigation={documentNavigation}
                  sectionLanding={sectionLanding}
                  relationships={relationships}
                  onReference={onReference}
                  links={progressionLinks}
                />
              </li>
            ))}
          </ul>
        </div>
      )}
      {visibleFields
        .filter((field) => field.role !== "prerequisite")
        .map((field) => (
          <section
            className="record-reference__content"
            key={JSON.stringify(field.locator)}
          >
            {field === introduction ||
            (hideDescriptionHeading &&
              field.role === "description") ? null : inlineAbility ? (
              field.role !== "description" && (
                <h5>
                  {contentRoleLabels[field.role] ?? field.role}
                  {field.routine_header && ` · ${field.routine_header.actions}`}
                </h5>
              )
            ) : (
              <h3>
                {contentRoleLabels[field.role] ?? field.role}
                {field.routine_header && ` · ${field.routine_header.actions}`}
              </h3>
            )}
            {field.routine_header && field.routine_header.traits.length > 0 && (
              <div className="badge-row record-reference__traits">
                {field.routine_header.traits.map((trait) => (
                  <TraitBadge key={trait.value} trait={trait} />
                ))}
              </div>
            )}
            <PreparedContent
              content={field}
              documentNavigation={documentNavigation}
              sectionLanding={sectionLanding}
              passageFocus={field.role === "description" ? passageFocus : undefined}
              omitTerminalReference={
                journalLink &&
                JSON.stringify(journalLink.source) === JSON.stringify(field.locator)
                  ? journalLink.ordinal
                  : undefined
              }
              relationships={relationships}
              onReference={onReference}
            />
          </section>
        ))}
    </>
  );
}
export function isVisiblePrerequisite(field: PreparedContentFieldView) {
  return (
    field.role === "prerequisite" &&
    field.body.kind !== "unavailable" &&
    contentFieldVisible(field)
  );
}

export function contentFieldVisible(field: PreparedContentFieldView) {
  if (field.body.kind === "unavailable" && field.body.state === "not_applicable")
    return false;
  if (field.body.kind === "plain") return field.body.text.trim().length > 0;
  if (field.body.kind === "html")
    return field.body.html.trim().length > 0 || field.body.controls.length > 0;
  return true;
}
