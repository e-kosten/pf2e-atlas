import type { ReactNode } from "react";
import type {
  ProgressionLinkView,
  ProgressionRequirementView,
} from "../../generated/atlas";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { rootNavigation } from "./useReferenceReading";
import { ReadRecord, ProgressionRelationshipIdentity } from "./ProgressionRelationship";
import { ProgressionListCount } from "./ProgressionListLayout";

export function ListLink({
  link,
  forward,
  children,
  accessibleLabel,
}: {
  link: ProgressionLinkView;
  forward?: boolean;
  children?: ReactNode;
  accessibleLabel?: string;
}) {
  return (
    <ProgressionSubjectLink
      subject={link.subject}
      openOptions={
        forward && link.role === "decision" && link.subject.kind === "choice"
      }
      label={link.title}
      visitScope={link.visit_scope}
      accessibleLabel={accessibleLabel}
    >
      {children ?? link.title}
    </ProgressionSubjectLink>
  );
}

export function RequirementLink({ item }: { item: ProgressionRequirementView }) {
  const text = item.label + (item.link_suffix ?? "");
  if (item.destination)
    return (
      <>
        <ListLink link={item.destination}>{text}</ListLink>
        {item.navigation && (
          <ReadRecord navigation={item.navigation} label={"Read " + text} />
        )}
      </>
    );
  const subject = item.subject_key
    ? { kind: "requirement" as const, key: item.subject_key }
    : item.navigation
      ? { kind: "record" as const, record_key: item.navigation.record_key }
      : undefined;
  return subject ? (
    <ProgressionSubjectLink subject={subject} label={text}>
      {text}
    </ProgressionSubjectLink>
  ) : (
    text
  );
}

export function Qualifications({ notes }: { notes?: readonly string[] }) {
  return notes?.map((note, i) => (
    <div className="record-progression__note" key={i}>
      {note}
    </div>
  ));
}

// A constrained link can select a different set of records even if the title
// matches. Keep each route and its qualifications together in the List.
export function ListLinks({
  links,
  section,
  visibleNotes,
  partial = false,
}: {
  links?: readonly ProgressionLinkView[];
  section?: string;
  visibleNotes?: readonly string[];
  partial?: boolean;
}) {
  if (!links?.length) return null;
  return (
    <>
      {section && (
        <ProgressionListCount
          section={section}
          count={links.length}
          partial={partial}
        />
      )}
      <ul className="record-progression__relations">
        {links.map((link, i) => (
          <li
            key={JSON.stringify([link.subject, link.visit_scope, i])}
            className="record-progression__relation"
          >
            <ProgressionRelationshipIdentity
              title={<ListLink link={link} forward={section === "choices"} />}
              facts={link.section === "feat_slots" ? link.qualifications : undefined}
              optionCount={
                section !== "providers" &&
                (link.role === "decision" || link.role === "pool")
                  ? link.option_count
                  : undefined
              }
              actions={
                link.subject.kind === "record" && (
                  <ReadRecord
                    navigation={rootNavigation(link.subject.record_key)}
                    label={
                      link.role === "reference" ? "Read record" : "Read " + link.title
                    }
                  />
                )
              }
            >
              <Qualifications
                notes={
                  link.section === "feat_slots"
                    ? undefined
                    : link.qualifications?.filter(
                        (note) => !visibleNotes?.includes(note),
                      )
                }
              />
            </ProgressionRelationshipIdentity>
          </li>
        ))}
      </ul>
    </>
  );
}

// One result can be offered on different terms. Each consequence owns a
// destination and a count, while the surrounding row owns one record Read.
export function ProgressionWays({
  actions,
  title,
  visibleNotes,
}: {
  actions?: ProgressionLinkView[];
  visibleNotes?: readonly string[];
  title: string;
}) {
  if (!actions || actions.length < 2) return null;
  return (
    <ul className="record-progression__relations">
      {actions.map((action) => (
        <li
          key={JSON.stringify([action.witness, action.subject, action.visit_scope])}
          className="record-progression__relation"
        >
          <ProgressionRelationshipIdentity
            title={
              <ListLink link={action} accessibleLabel={title + " · " + action.title} />
            }
            optionCount={action.option_count}
          >
            <Qualifications
              notes={action.qualifications?.filter(
                (note) => !visibleNotes?.includes(note),
              )}
            />
          </ProgressionRelationshipIdentity>
        </li>
      ))}
    </ul>
  );
}
