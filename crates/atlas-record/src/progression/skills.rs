/// PF2e standard named skills used in prerequisite clauses.
pub const STANDARD_SKILLS: &[&str] = &[
    "Acrobatics",
    "Arcana",
    "Athletics",
    "Crafting",
    "Deception",
    "Diplomacy",
    "Intimidation",
    "Medicine",
    "Nature",
    "Occultism",
    "Performance",
    "Religion",
    "Society",
    "Stealth",
    "Survival",
    "Thievery",
];

pub fn is_named_lore(value: &str) -> bool {
    // A specific Lore subject uses a named qualifier, as opposed to a choice of
    // Lore or a proficiency requirement qualified by further prose.
    let Some(subject) = value.strip_suffix(" Lore") else {
        return false;
    };
    !subject.is_empty()
        && subject.trim() == subject
        && subject.split_whitespace().count() <= 4
        && subject.split_whitespace().enumerate().all(|(i, word)| {
            // Named subjects can contain a connecting “of” (e.g. Plane of Air).
            if word == "of" {
                return i > 0
                    && subject
                        .split_whitespace()
                        .nth(i + 1)
                        .is_some_and(|next| next.starts_with(char::is_uppercase));
            }
            word.chars().next().is_some_and(char::is_uppercase)
                && word
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-'))
        })
        && !matches!(subject, "Any" | "Specific" | "One" | "Your" | "A")
}
