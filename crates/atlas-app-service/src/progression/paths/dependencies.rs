//! Follow only the transitions declared for one checked provider and slot.
//! The visible subject at a step may consume no input itself. Work backwards
//! from consumers, then intersect with the actual answers on that branch.
use super::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Dependencies {
    parents: BTreeMap<RecordKey, BTreeSet<RecordKey>>,
    reads: BTreeMap<RecordKey, Answers>,
}

impl Dependencies {
    pub(super) fn through(&mut self, intermediate: &RecordKey, next: &RecordKey) {
        self.parents
            .entry(next.clone())
            .or_default()
            .insert(intermediate.clone());
    }

    pub(super) fn consumes(&mut self, step: &RecordKey, role: &str, value: String) {
        self.reads
            .entry(step.clone())
            .or_default()
            .entry(role.into())
            .or_default()
            .insert(value);
    }

    /// Bound by the distinct (step, input, value) triples in this single
    /// offer. Two independent supports can meet without creating a new fact.
    pub(super) fn project(self, supplied: &Answers) -> BTreeMap<RecordKey, Answers> {
        let mut work = VecDeque::new();
        for (step, reads) in self.reads {
            for (role, values) in reads {
                if let Some(known) = supplied.get(&role) {
                    for value in known.intersection(&values) {
                        work.push_back((step.clone(), role.clone(), value.clone()));
                    }
                }
            }
        }
        let mut result = BTreeMap::<RecordKey, Answers>::new();
        while let Some((step, role, value)) = work.pop_front() {
            if result
                .entry(step.clone())
                .or_default()
                .entry(role.clone())
                .or_default()
                .insert(value.clone())
                && let Some(parents) = self.parents.get(&step)
            {
                for prev in parents {
                    work.push_back((prev.clone(), role.clone(), value.clone()));
                }
            }
        }
        result
    }
}
