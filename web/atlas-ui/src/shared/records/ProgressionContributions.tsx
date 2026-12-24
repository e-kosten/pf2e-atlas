import type { ProgressionRoute } from "./progressionRoute";
import type { ComponentProps, ReactNode } from "react";
import type {
  ProgressionContributionView as Contribution,
  ProgressionGraphLinkView as Link,
  ProgressionSubjectView,
} from "../../generated/atlas";
import {
  byContribution,
  contributionGroupKey,
  contributionHeadingKey,
  memberRoleKey,
} from "./progressionContributionGroups";
import { routeLevel } from "./progressionAccessPresentation";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import {
  ProgressionProviderColumns,
  ProgressionRelationshipIdentity,
  ReadRecord,
} from "./ProgressionRelationship";

export type ContributionOrigin = "provider" | "input" | "target";
type ContributionLink = Link & { contribution: Contribution };
type Qualification = (link: Link) => ReactNode;

export function ContributionSubject({
  record,
  optionCount,
  comparison,
  facts,
  children,
}: {
  record: ProgressionSubjectView;
  optionCount?: number;
  facts?: readonly string[];
  comparison?: ComponentProps<typeof ProgressionRelationshipIdentity>["comparison"];
  children?: ReactNode;
}) {
  return (
    <ProgressionRelationshipIdentity
      title={
        <ProgressionSubjectLink
          subject={record.subject}
          visitScope={record.visit_scope}
          label={record.label}
        >
          {record.label}
        </ProgressionSubjectLink>
      }
      actions={
        record.navigation && (
          <ReadRecord navigation={record.navigation} label={"Read " + record.label} />
        )
      }
      optionCount={optionCount}
      comparison={comparison}
      facts={facts}
    >
      {children}
    </ProgressionRelationshipIdentity>
  );
}

export function DecisionHeading({
  context,
  route,
  guidance = context.guidance,
}: {
  guidance?: string | null;
  context: Contribution;
  route: ProgressionRoute;
}) {
  const level = routeLevel(route);
  const timing = [
    level != null && `Level ${level}`,
    context.rank != null && `Rank ${context.rank}`,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <>
      <div className="progression-decision__heading">
        <strong>{context.instruction}</strong>
        {timing && <span className="record-progression__timing">{timing}</span>}
      </div>
      {guidance && <p className="record-progression__meta">{guidance}</p>}
    </>
  );
}

type GroupProps = {
  group: ContributionLink[];
  qualification?: Qualification;
};

function MemberOptions({ group, qualification }: GroupProps) {
  return (
    <ul className="progression-contribution__roles">
      {byContribution(group, ({ contribution, route }) =>
        memberRoleKey(contribution, route),
      ).map((members) => {
        const { contribution, route } = members[0];
        return (
          <li key={route.id}>
            {contribution.member_label && (
              <span className="record-progression__meta">
                {contribution.member_label}
              </span>
            )}
            <div className="progression-contribution__options">
              <div className="progression-grant__links">
                {members.map((link, index) => (
                  <div className="progression-contribution__option" key={link.route.id}>
                    {index > 0 && contribution.picks === 1 && <span>or</span>}
                    <div data-contribution-route={link.route.id}>
                      <ContributionSubject
                        record={link.neighbor}
                        optionCount={
                          contribution.role === "offers"
                            ? link.neighbor.option_count
                            : undefined
                        }
                      />
                      {qualification?.(link)}
                    </div>
                  </div>
                ))}
              </div>
              {contribution.restriction && (
                <span className="record-progression__meta">
                  {contribution.restriction}
                </span>
              )}
            </div>
          </li>
        );
      })}
    </ul>
  );
}

function InputRow({ group, qualification }: GroupProps) {
  const { contribution: context, route } = group[0];
  const level = routeLevel(route);
  const offer = context.role === "offers";
  const verb = offer ? "Offered" : "Granted";
  return (
    <li
      className="record-progression__relation"
      data-decision={context.decision_id}
      data-input-group={context.group_id}
    >
      <ContributionSubject
        record={context.provider}
        comparison={{
          role: (
            <>
              {offer ? context.instruction : context.junction}
              {context.rank != null && (
                <span className="record-progression__meta"> · Rank {context.rank}</span>
              )}
            </>
          ),
          timing: level != null ? `${verb} at level ${level}` : undefined,
          notes: [context.input_condition],
        }}
      >
        <MemberOptions group={group} qualification={qualification} />
      </ContributionSubject>
    </li>
  );
}

function TargetGroup({ group, qualification }: GroupProps) {
  const { contribution: context } = group[0];
  const roles = byContribution(group, ({ contribution, route }) =>
    memberRoleKey(contribution, route),
  );
  return (
    <>
      <div className="progression-decision__sources">
        <div>
          <span>{context.role === "offers" ? "Offered by" : "Granted by"}</span>
          <ContributionSubject record={context.provider} />
        </div>
        <div>
          <span>with</span>
          <ContributionSubject record={context.input} />
        </div>
      </div>
      {roles.map((members) => {
        const { contribution, route } = members[0];
        return (
          <div key={route.id} className="record-progression__meta">
            {[contribution.member_label, context.input_label, contribution.restriction]
              .filter(Boolean)
              .join(" · ")}
            {members.map((link) => qualification?.(link))}
          </div>
        );
      })}
    </>
  );
}

export function ContributionRows({
  links,
  origin,
  qualification,
  partial,
}: {
  links: readonly Link[];
  qualification?: Qualification;
  origin: ContributionOrigin;
  partial?: boolean;
}) {
  const members = links.filter((link): link is ContributionLink => !!link.contribution);
  if (!members.length) return null;
  const groupKey = ({ contribution }: ContributionLink) =>
    contributionGroupKey(contribution);
  if (origin === "input") {
    const groups = byContribution(members, groupKey);
    return (
      <>
        {!partial && (
          <ProgressionProviderColumns
            count={groups.length}
            hasTiming={() => groups.every(([link]) => routeLevel(link.route) != null)}
          />
        )}
        <ul className="record-progression__relations">
          {groups.map((group) => (
            <InputRow
              key={groupKey(group[0])}
              group={group}
              qualification={qualification}
            />
          ))}
        </ul>
      </>
    );
  }
  const decisions = byContribution(members, ({ contribution, route }) =>
    contributionHeadingKey(contribution, route),
  );
  return (
    <ul className="progression-grants">
      {decisions.map((rows) => {
        const { contribution: decision, route } = rows[0];
        return (
          <li
            key={contributionHeadingKey(decision, route)}
            className="progression-grant progression-decision"
          >
            <DecisionHeading
              context={decision}
              route={route}
              guidance={origin === "provider" ? decision.guidance : null}
            />
            <ul className="record-progression__relations">
              {byContribution(rows, groupKey).map((group) => {
                const { contribution: context } = group[0];
                return (
                  <li
                    key={context.group_id}
                    className="progression-decision__group"
                    data-origin={origin}
                    data-singleton={
                      origin === "provider" &&
                      group.length === 1 &&
                      !context.member_label
                        ? ""
                        : undefined
                    }
                    data-decision={context.decision_id}
                    data-input-group={context.group_id}
                  >
                    {origin === "target" ? (
                      <TargetGroup group={group} qualification={qualification} />
                    ) : (
                      <>
                        <ContributionSubject record={context.input} />
                        <MemberOptions group={group} qualification={qualification} />
                      </>
                    )}
                  </li>
                );
              })}
            </ul>
          </li>
        );
      })}
    </ul>
  );
}
