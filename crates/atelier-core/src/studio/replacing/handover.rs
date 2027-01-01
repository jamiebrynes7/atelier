use std::fmt::{self, Display, Formatter};
use std::path::Path;

use crate::domain::agent;
use crate::domain::passage::Passage;
use crate::domain::request::Need;
use crate::domain::run::{self, Worker};
use crate::paseo::chat;
use crate::paseo::conversation::{Author, Message};
use crate::paseo::labels::Label;
use crate::storage::history;
use crate::storage::run::{BRIEF_FILE, RUNS, folder_in};
use crate::studio::outside::{Dossier, KnownRun};
use crate::studio::replacing::Condition;
use crate::studio::replacing::held::{Held, HeldTicket, Requests, Served};

const WHAT_TO_DO: &str = include_str!("handover.md");
const HEADING: &str = "# You take over from another thread";
const LONGEST_MESSAGE: usize = 2000;
const RUN_DETAIL: &str = "  -";

#[derive(Debug)]
pub(super) struct Handover<'a> {
    pub(super) previous: &'a agent::Id,
    pub(super) condition: Condition,
    pub(super) studio: &'a Path,
    pub(super) workstream: Option<&'a Served>,
    pub(super) held: &'a Held,
    pub(super) requests: &'a Requests,
    pub(super) note: Option<&'a Passage>,
    pub(super) messages: &'a Result<Vec<Message>, chat::Error>,
}

impl Display for Handover<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let departed = match self.condition {
            Condition::Archived => "which was archived",
            Condition::Deleted => "which was deleted",
            Condition::Live => "which hands its work over to you and is archived now",
        };
        writeln!(
            f,
            "{HEADING}\n\nYou replace the thread `{}`, {departed}. You look after its tickets and their runs from now on.\n\nThe studio is `{}`. If you run `atelier` outside of it, name it with `--studio`.\n",
            self.previous,
            self.studio.display()
        )?;
        self.work(f)?;
        if let Some(note) = self.note {
            writeln!(f, "## Note of the previous thread\n\n{note}\n")?;
        }
        self.last_messages(f)?;
        write!(f, "{WHAT_TO_DO}")
    }
}

impl Handover<'_> {
    fn work(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "## What you take over\n")?;
        let has_tickets = !self.held.tickets.is_empty();
        let serves = match has_tickets {
            true => "You serve",
            false => "The previous thread served, and you will once you claim a ticket of it,",
        };
        match self.workstream {
            Some(Served {
                id,
                stored: Ok(stored),
            }) => writeln!(
                f,
                "{serves} the workstream `{id}`, \"{}\": `{}`\n",
                stored.workstream.fields.title,
                self.studio.join(&stored.path).display()
            )?,
            Some(Served {
                id,
                stored: Err(reason),
            }) => writeln!(
                f,
                "{serves} the workstream `{id}`. Its file could not be read: {reason}\n"
            )?,
            None => writeln!(f, "The previous thread served no workstream.\n")?,
        }
        if !has_tickets {
            writeln!(f, "It held no ticket.\n")?;
        }
        for held in &self.held.tickets {
            self.ticket(f, held)?;
        }
        for reason in &self.held.damaged {
            writeln!(
                f,
                "The previous thread also held a ticket whose file can't be read, so it isn't yours yet: {reason}. Tell the user, and claim it once it is repaired.\n"
            )?;
        }
        Ok(())
    }

    fn ticket(&self, f: &mut Formatter<'_>, held: &HeldTicket) -> fmt::Result {
        let HeldTicket {
            stored,
            dossier,
            landed_and_idle,
        } = held;
        let folder = self.studio.join(stored.folder());
        let fields = &stored.ticket.fields;
        writeln!(f, "### {}: {}\n", stored.ticket.id, fields.title)?;
        writeln!(f, "- Status: {}", fields.status)?;
        writeln!(f, "- Text: `{}`", self.studio.join(&stored.path).display())?;
        writeln!(f, "- History: `{}`", folder.join(history::FILE).display())?;
        let dossier = match dossier {
            Ok(dossier) => dossier,
            Err(reason) => {
                return writeln!(
                    f,
                    "- Its runs could not be read, so check them yourself: {reason}\n"
                );
            }
        };
        if !dossier.runs.is_empty() {
            writeln!(f, "- Runs: `{}`", folder.join(RUNS).display())?;
        }
        match landed_and_idle {
            Ok(Some(run)) => writeln!(
                f,
                "- Merged: `{run}` landed, and no run is open. Close the ticket with `atelier ticket close {}` if its work is finished, or start the next run.",
                stored.ticket.id
            )?,
            Ok(None) => {}
            Err(reason) => writeln!(
                f,
                "- Whether its work was merged could not be read, so check it yourself: {reason}"
            )?,
        }
        for known in dossier.unfinished() {
            self.run(f, &folder, dossier, known)?;
        }
        writeln!(f)
    }

    fn run(
        &self,
        f: &mut Formatter<'_>,
        ticket: &Path,
        dossier: &Dossier,
        known: &KnownRun,
    ) -> fmt::Result {
        let KnownRun { id, run, report } = known;
        let brief = folder_in(ticket, id.number).join(BRIEF_FILE);
        writeln!(
            f,
            "- Unfinished run `{id}`, a {} in {}:",
            run.kind, run.repository
        )?;
        writeln!(f, "{RUN_DETAIL} Brief: `{}`", brief.display())?;
        match &run.worker {
            Some(Worker { agent, .. }) => writeln!(f, "{RUN_DETAIL} Worker: agent `{agent}`")?,
            None => writeln!(
                f,
                "{RUN_DETAIL} Worker: none recorded, because its start was interrupted. One may be working all the same: `paseo ls -g --background --label {}` shows it. Archive it, then end the run with `atelier run end {id} --as abandoned --reason \"Its start was interrupted\"`. That leaves the workspace on the branch `{}` if there is one, which `paseo workspace ls --background` shows, so archive that too if nothing in it is needed",
                Label::of_run(id).option(),
                run.branch
            )?,
        }
        if report.is_some() {
            writeln!(f, "{RUN_DETAIL} Its report is saved")?;
        }
        match (run.kind, dossier.delivery_of(known)) {
            (_, Some((_, address))) => writeln!(f, "{RUN_DETAIL} Pull request: {address}")?,
            (run::Kind::Change, None) => {
                writeln!(f, "{RUN_DETAIL} Pull request: none reported yet")?;
            }
            (run::Kind::Probe, None) => {}
        }
        match self.requests.of(id) {
            Ok(Some(Need { kind, ask, link })) => {
                write!(f, "{RUN_DETAIL} Waits for the user, {kind}: {ask}")?;
                match link {
                    Some(link) => writeln!(f, " ({link})"),
                    None => writeln!(f),
                }
            }
            Ok(None) => writeln!(f, "{RUN_DETAIL} Open request: none"),
            Err(reason) => writeln!(
                f,
                "{RUN_DETAIL} Open request: unknown, its chat could not be read: {reason}"
            ),
        }
    }

    fn last_messages(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let id = self.previous;
        writeln!(f, "## Last messages of the previous thread\n")?;
        let further_back = format!("`paseo logs {id} --filter text` shows the whole chat");
        match self.messages {
            Err(chat::Error::AgentDeleted) => {
                writeln!(f, "There are none: its chat was deleted with it.\n")
            }
            Err(reason) => writeln!(
                f,
                "They could not be read: {reason}. {further_back}, if it can be read by now.\n"
            ),
            Ok(messages) if messages.is_empty() => writeln!(f, "There are none.\n"),
            Ok(messages) => {
                writeln!(f, "{further_back}.\n")?;
                for Message { author, text } in messages {
                    let author = match author {
                        Author::User => "User",
                        Author::Agent => "Previous thread",
                    };
                    if text.starts_with(HEADING) {
                        writeln!(
                            f,
                            "{author}:\n\n[The message with which it took over from the thread before it]\n"
                        )?;
                        continue;
                    }
                    writeln!(f, "{author}:\n\n{}\n", quoted(&shortened(text)))?;
                }
                Ok(())
            }
        }
    }
}

fn shortened(text: &str) -> String {
    let text = text.trim();
    let length = text.chars().count();
    if length <= LONGEST_MESSAGE {
        return text.to_owned();
    }
    let half = LONGEST_MESSAGE / 2;
    let start: String = text.chars().take(half).collect();
    let end: String = text.chars().skip(length - half).collect();
    format!(
        "{start}\n\n[{} characters left out]\n\n{end}",
        length - LONGEST_MESSAGE
    )
}

fn quoted(text: &str) -> String {
    let lines = text.lines().map(|line| format!("> {line}"));
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_message_keeps_its_start_and_its_end() {
        let longest = "é".repeat(LONGEST_MESSAGE);
        assert_eq!(shortened(&longest), longest);
        let long = format!("Start{longest}End");
        let short = shortened(&long);
        assert!(short.starts_with("Start") && short.ends_with("End"));
        assert!(short.contains("[8 characters left out]"));
    }

    #[test]
    fn every_line_of_a_message_is_quoted() {
        assert_eq!(quoted("# Merge it\n\nNow"), "> # Merge it\n> \n> Now");
    }
}
