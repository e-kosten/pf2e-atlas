use std::sync::OnceLock;

const MIN_OCCURRENCES: u32 = 20;
const MIN_LEAD: u32 = 3;

fn bigram_count(left: &str, right: &str) -> u32 {
    static BIGRAMS: OnceLock<Vec<(&str, u32)>> = OnceLock::new();
    let bigrams = BIGRAMS.get_or_init(|| {
        include_str!("../../english-novel-bigrams/counts.tsv")
            .lines()
            .filter_map(|line| {
                let (pair, count) = line.split_once('\t')?;
                Some((pair, count.parse().ok()?))
            })
            .collect()
    });
    let pair = format!("{left} {right}");
    bigrams
        .binary_search_by_key(&pair.as_str(), |(pair, _)| *pair)
        .map_or(0, |index| bigrams[index].1)
}

fn clear_lead(counts: impl Iterator<Item = u32>) -> Option<usize> {
    let (mut leader, mut highest, mut runner_up) = (0, 0, 0);
    for (index, count) in counts.enumerate() {
        if count > highest {
            (leader, highest, runner_up) = (index, count, highest);
        } else {
            runner_up = runner_up.max(count);
        }
    }
    (highest >= MIN_OCCURRENCES && highest / MIN_LEAD >= runner_up).then_some(leader)
}

pub(super) fn preferred_spelling(
    choices: &[&str],
    previous: Option<&str>,
    next: Option<&str>,
) -> Option<usize> {
    let left = previous.and_then(|neighbor| {
        clear_lead(choices.iter().map(|choice| bigram_count(neighbor, choice)))
    });
    let right = next.and_then(|neighbor| {
        clear_lead(choices.iter().map(|choice| bigram_count(choice, neighbor)))
    });
    match (left, right) {
        (Some(left), Some(right)) if left != right => None,
        _ => left.or(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_lead_requires_support_and_separation() {
        assert_eq!(clear_lead([0, 19, 0].into_iter()), None);
        assert_eq!(clear_lead([0, 20, 0].into_iter()), Some(1));
        assert_eq!(clear_lead([10, 29, 0].into_iter()), None);
        assert_eq!(clear_lead([10, 30, 0].into_iter()), Some(1));
        assert_eq!(clear_lead([30, 30, 1].into_iter()), None);
    }

    #[test]
    fn conflicting_neighbors_keep_the_existing_order() {
        let choices = ["desert", "dessert"];
        assert_eq!(preferred_spelling(&choices, Some("for"), None), Some(1));
        assert_eq!(preferred_spelling(&choices, None, Some("island")), Some(0));
        assert_eq!(
            preferred_spelling(&choices, Some("for"), Some("island")),
            None
        );
    }

    #[test]
    fn the_bundled_counts_are_ordered_for_lookup() {
        let mut previous = "";
        for line in include_str!("../../english-novel-bigrams/counts.tsv").lines() {
            let (pair, count) = line.split_once('\t').unwrap();
            assert!(pair > previous);
            assert!(count.parse::<u32>().unwrap() > 0);
            previous = pair;
        }
        assert_eq!(bigram_count("some", "pretty"), 140);
    }
}
