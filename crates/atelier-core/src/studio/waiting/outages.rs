use std::time::Duration;

use crate::studio::error::StudioError;
use crate::studio::outside::{Failure, Source};

pub(super) const LONGEST_OUTAGE: Duration = Duration::from_mins(15);

#[derive(Debug, Default)]
pub(super) struct Outages(Vec<Outage>);

#[derive(Debug)]
struct Outage {
    source: Source,
    since: Duration,
}

impl Outages {
    pub(super) fn update(&mut self, failures: &[Failure], awake: Duration) {
        let has_failed = |source: &Source| failures.iter().any(|failure| failure.source == *source);
        self.0
            .retain(|outage| has_failed(&outage.source) || is_hidden(&outage.source, has_failed));
        for Failure { source, .. } in failures {
            if !self.0.iter().any(|outage| outage.source == *source) {
                self.0.push(Outage {
                    source: source.clone(),
                    since: awake,
                });
            }
        }
    }

    pub(super) fn tolerate(
        &self,
        mut failures: Vec<Failure>,
        awake: Duration,
    ) -> Result<Vec<Failure>, StudioError> {
        let lasted = |failure: &Failure| {
            let known = self.0.iter().find(|outage| outage.source == failure.source);
            known.map_or(Duration::ZERO, |outage| awake.saturating_sub(outage.since))
        };
        let too_long = failures
            .iter()
            .position(|failure| lasted(failure) >= LONGEST_OUTAGE);
        let Some(index) = too_long else {
            return Ok(failures);
        };
        let failure = failures.swap_remove(index);
        Err(StudioError::Unreachable {
            lasted: lasted(&failure),
            origin: failure.source,
            reason: Box::new(failure.reason),
        })
    }
}

fn is_hidden(source: &Source, has_failed: impl Fn(&Source) -> bool) -> bool {
    let is_studio_down = has_failed(&Source::Studio);
    match source {
        Source::Studio | Source::Paseo => false,
        Source::Ticket(_) | Source::PullRequest(_) => is_studio_down,
        Source::Thread(_) | Source::Worker(_) => is_studio_down || has_failed(&Source::Paseo),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paseo;

    const MINUTE: Duration = Duration::from_mins(1);

    fn worker() -> Source {
        Source::Worker("t-a-01".parse().unwrap())
    }

    fn update(outages: &mut Outages, sources: &[Source], minute: u32) -> Option<Source> {
        let failed = |source: &Source| Failure::new(source.clone(), paseo::Error::NotAsked);
        let failures: Vec<_> = sources.iter().map(failed).collect();
        let awake = MINUTE * minute;
        outages.update(&failures, awake);
        match outages.tolerate(failures, awake) {
            Err(StudioError::Unreachable { origin, .. }) => Some(origin),
            Err(other) => panic!("{other}"),
            Ok(_) => None,
        }
    }

    #[test]
    fn only_failures_in_a_row_from_one_source_add_up() {
        let mut outages = Outages::default();
        let ticket = Source::Ticket("t-a".parse().unwrap());
        assert_eq!(update(&mut outages, &[Source::Paseo], 0), None);
        assert_eq!(
            update(&mut outages, std::slice::from_ref(&ticket), 10),
            None
        );
        assert_eq!(update(&mut outages, &[Source::Paseo], 14), None);
        assert_eq!(update(&mut outages, &[Source::Paseo], 28), None);
        let failed = update(&mut outages, &[ticket, Source::Paseo], 29);
        assert_eq!(failed, Some(Source::Paseo));
    }

    #[test]
    fn a_source_that_could_not_be_asked_has_not_recovered() {
        let mut outages = Outages::default();
        assert_eq!(update(&mut outages, &[worker()], 0), None);
        assert_eq!(update(&mut outages, &[Source::Paseo], 8), None);
        assert_eq!(update(&mut outages, &[worker()], 15), Some(worker()));
    }
}
