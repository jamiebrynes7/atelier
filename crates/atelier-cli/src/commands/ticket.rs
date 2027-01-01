use std::collections::BTreeSet;

use atelier_core::domain::criteria;
use atelier_core::domain::kind;
use atelier_core::domain::passage::Passage;
use atelier_core::domain::repository;
use atelier_core::domain::ticket;
use atelier_core::domain::title::Title;
use atelier_core::domain::workstream;
use atelier_core::studio::acceptance::AcceptArgs;
use atelier_core::studio::leases::Leases;
use atelier_core::studio::merging::Approval;
use atelier_core::studio::tickets::{Edited, StoredTicket, TicketFilter};
use clap::{Args, Subcommand};

use crate::commands::{Context, body_text, calling_thread, file_text};
use crate::failure::Failure;
use crate::output::{self, Tickets};

#[derive(Args)]
pub(crate) struct TicketArgs {
    #[command(flatten)]
    context: Context,
    #[command(subcommand)]
    command: TicketCommand,
}

#[derive(Subcommand)]
enum TicketCommand {
    #[command(about = "Add a draft ticket to the inbox")]
    Add(AddArgs),
    #[command(about = "List tickets, highest priority first, then oldest first")]
    List(ListArgs),
    #[command(
        about = "Show a ticket",
        long_about = "Show a ticket. If it delivers a PR, this names the criteria that aren't covered: one is covered if the latest report of a landed run on its current text says that it is met. With --json they are `uncovered_criteria`, which is empty if all are covered, and absent for a ticket that delivers no PR, or if it can't be told, which a warning says."
    )]
    Show { id: ticket::Id },
    #[command(
        about = "Show what happened to a ticket, oldest first",
        long_about = "Show what happened to a ticket, oldest first. For runs that have not ended, Paseo and GitHub are asked too. What they know and the history doesn't is marked as not recorded yet, and isn't recorded by this."
    )]
    History { id: ticket::Id },
    #[command(about = "Change the fields of a ticket")]
    Edit(EditArgs),
    #[command(subcommand, about = "Change what a ticket is checked against")]
    Criterion(CriterionCommand),
    #[command(about = "Make a ticket wait for others")]
    Block {
        id: ticket::Id,
        #[arg(long = "on", value_name = "ID", required = true)]
        blockers: Vec<ticket::Id>,
    },
    #[command(about = "Stop a ticket from waiting for others")]
    Unblock {
        id: ticket::Id,
        #[arg(long = "on", value_name = "ID", required = true)]
        blockers: Vec<ticket::Id>,
    },
    #[command(
        about = "Move a ticket into a workstream",
        long_about = "Move a ticket into a workstream. A thread serves one workstream, so this is refused if the thread that holds the ticket serves another one, unless that thread is archived or deleted. If the thread has no workstream yet, it serves this one from then on."
    )]
    Move {
        id: ticket::Id,
        workstream: workstream::Id,
    },
    #[command(
        about = "Approve a ticket for work; only the user decides that",
        long_about = "Approve a ticket for work. Only the user decides that a ticket is ready. On a ticket that is already ready, this changes its review level. A ticket that delivers an answer, such as a probe, has none, because there is no code to review. The ticket needs a kind that delivers something: see `atelier kind list`, and `atelier kind show <name>` for what it needs before it is ready."
    )]
    Ready {
        id: ticket::Id,
        #[arg(
            long,
            help = "full, which is the default, or light for mechanical changes covered by tests; not for a probe"
        )]
        review: Option<ticket::ReviewLevel>,
    },
    #[command(
        about = "Lease a ticket to the calling thread, before working on it",
        long_about = "Lease a ticket to the calling thread, the Paseo agent that runs this command. Refused while another thread holds the ticket; the lease of an archived or deleted thread is taken over. A thread serves one workstream, that of the first ticket it leases outside the inbox, for as long as it lives: tickets of other workstreams are refused, and need a new thread. Tickets in the inbox can always be claimed. The thread is labelled in Paseo with its studio and its workstream. If that fails, the lease counts anyway, and claiming the ticket again sets the labels."
    )]
    Claim { id: ticket::Id },
    #[command(about = "End the calling thread's lease on a ticket")]
    Release { id: ticket::Id },
    #[command(
        about = "Accept what a ticket's runs delivered, after checking it",
        long_about = "Accept what a ticket's runs delivered, after checking the reports against the criteria. Every run needs a saved report. Each PR has to be ready to merge on GitHub, and --checked names the commit that was checked, which must be its newest. After a new push, accept again. Names each criterion that isn't met, by the latest report on it among the runs of each PR, and accepts anyway. Refused if no PR waits to be merged: a ticket whose work is finished is closed with `atelier ticket close`. A probe is accepted with --outcome instead, once a run has answered it and none is open; that saves the outcome, the ticket is done, and the workspaces of its runs are archived as by `atelier run clean`. Only the thread that holds the ticket can accept it."
    )]
    Accept {
        id: ticket::Id,
        #[arg(
            long,
            value_name = "COMMIT",
            help = "The full hash of the commit that was checked; repeat for each PR"
        )]
        checked: Vec<repository::Commit>,
        #[arg(
            long,
            value_name = "FILE",
            help = "Only for a probe. Markdown, or - for stdin. A file has to be outside the ticket's folder. It holds the answer in short, what the user decided because of it, what is still uncertain, and the branch if one was pushed. It becomes part of briefs, so use no headings above ####"
        )]
        outcome: Option<String>,
    },
    #[command(
        about = "Merge the PRs of an accepted ticket, which is then ready again",
        long_about = "Merge the PRs of an accepted ticket, as the settings of their repositories say. Only the accepted commits are merged. PRs that were merged on GitHub are recorded, so this can be run again at any time. Once all have merged, the ticket is ready again: the thread keeps it, and the workspaces stay. Then either close it with `atelier ticket close`, or start another run if its work takes several steps, such as a PR that adds a feature flag and a later one that removes it. The approval of the ticket and its review level still hold, and tickets that it blocks wait until it is closed. Only the thread that holds the ticket can merge it. On a ticket that is done, this only tries again to archive workspaces that had to be kept."
    )]
    Merge {
        id: ticket::Id,
        #[arg(
            long,
            help = "The user agreed to the merge, which the merge policy `ask` requires"
        )]
        approved: bool,
    },
    #[command(
        about = "Close a ready ticket whose work is finished, and archive it",
        long_about = "Close a ready ticket whose work is finished, and archive it. It is done, its lease ends, and the workspaces of its runs are archived as by `atelier run clean`; any that had to be kept are named. Merging the PRs of a ticket doesn't close it, because more work can follow. Criteria that aren't covered are named and don't stop it: one is covered if the latest report of a landed run on its current text says that it is met. Refused while a run is open, while accepted PRs wait for `atelier ticket merge`, and while another thread holds the ticket, unless that thread is archived or deleted. A ticket that delivers an answer, such as a probe, is done with `atelier ticket accept --outcome` instead."
    )]
    Close { id: ticket::Id },
    #[command(
        about = "Close a ticket that will not be done, and archive it",
        long_about = "Close a ticket that will not be done, and archive it. The workspaces of its runs are archived as by `atelier run clean`, and any that had to be kept are named."
    )]
    Scrap { id: ticket::Id },
    #[command(about = "Return a closed ticket to draft, and reopen its workstream if needed")]
    Reopen { id: ticket::Id },
}

#[derive(Args)]
struct ListArgs {
    #[arg(long, help = "Include closed tickets")]
    archived: bool,
    #[arg(long, value_name = "ID", help = "Only tickets of this workstream")]
    workstream: Option<workstream::Id>,
    #[arg(long, value_name = "NAME", help = "Only tickets of this kind")]
    kind: Option<kind::Name>,
    #[arg(
        long,
        value_name = "TEXT",
        help = "Only tickets that mention this, in any case"
    )]
    search: Option<String>,
}

#[derive(Subcommand)]
enum CriterionCommand {
    #[command(about = "Add a criterion")]
    Add {
        id: ticket::Id,
        text: criteria::Text,
    },
    #[command(about = "Change the text of a criterion, keeping its id")]
    Reword {
        id: ticket::Id,
        criterion: criteria::Id,
        text: criteria::Text,
    },
    #[command(about = "Remove a criterion; its id is not used again")]
    Remove {
        id: ticket::Id,
        criterion: criteria::Id,
    },
}

#[derive(Args)]
struct AddArgs {
    title: Title,
    #[arg(
        long,
        default_value_t = kind::BuiltIn::Idea.into(),
        value_name = "NAME",
        help = "What sort of work it is; `atelier kind list` names the kinds"
    )]
    kind: kind::Name,
    #[arg(long, default_value_t, help = "high, normal or low")]
    priority: ticket::Priority,
    #[arg(long = "label", value_name = "LABEL", help = "Repeat for several")]
    labels: Vec<ticket::Label>,
    #[arg(
        long = "repo",
        value_name = "NAME",
        help = "A repository the ticket is about; repeat for several"
    )]
    repositories: Vec<repository::Name>,
    #[arg(
        long,
        default_value = "",
        hide_default_value = true,
        help = "Markdown, or - to read it from stdin"
    )]
    body: String,
}

#[derive(Args)]
struct EditArgs {
    id: ticket::Id,
    #[command(flatten)]
    changes: ChangeArgs,
}

#[derive(Args)]
#[group(required = true, multiple = true)]
struct ChangeArgs {
    #[arg(long)]
    title: Option<Title>,
    #[arg(
        long,
        value_name = "NAME",
        help = "Not while a run is open. To a kind that doesn't deliver the same, only for a draft that never had a run"
    )]
    kind: Option<kind::Name>,
    #[arg(long, help = "high, normal or low")]
    priority: Option<ticket::Priority>,
    #[arg(long = "add-label", value_name = "LABEL")]
    add_labels: Vec<ticket::Label>,
    #[arg(long = "remove-label", value_name = "LABEL")]
    remove_labels: Vec<ticket::Label>,
    #[arg(long = "add-repo", value_name = "NAME")]
    add_repositories: Vec<repository::Name>,
    #[arg(long = "remove-repo", value_name = "NAME")]
    remove_repositories: Vec<repository::Name>,
}

impl TicketArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let json = self.context.json;
        match self.command {
            TicketCommand::Add(args) => {
                let stored = studio.add_ticket(args.into_create_args()?)?;
                let id = &stored.ticket.id;
                report(
                    json,
                    &stored,
                    &format!("added {id} in {}", stored.path.display()),
                )?;
                output::kind_reminder(&stored.ticket);
                Ok(())
            }
            TicketCommand::List(args) => {
                let listing = studio.tickets(&args.into())?;
                output::skipped(&listing.unreadable);
                let tickets = Tickets::look_up(&studio, &listing);
                match json {
                    true => output::listing_json(&tickets)?,
                    false => output::listing_text(&tickets)?,
                }
                Ok(())
            }
            TicketCommand::Show { id } => {
                let shown = studio.show_ticket(&id)?;
                output::coverage_caveats(&shown.coverage);
                let leases = Leases::of([&shown.stored]);
                match json {
                    true => output::shown_ticket_json(&shown, &leases)?,
                    false => output::ticket_text(&shown, &leases)?,
                }
                Ok(())
            }
            TicketCommand::History { id } => {
                let history = studio.live_history(&id)?;
                let stored = &history.stored;
                for line in &stored.unreadable {
                    eprintln!("atelier: skipped {}: {line}", stored.path.display());
                }
                output::unreachable(&history.unreachable);
                match json {
                    true => output::history::json(&history)?,
                    false => output::history::text(&history)?,
                }
                Ok(())
            }
            TicketCommand::Edit(EditArgs { id, changes }) => {
                let sets_kind = changes.kind.is_some();
                let (stored, edited) = studio.edit_ticket(&id, changes.into())?;
                report_edit(json, &stored, edited)?;
                if sets_kind {
                    output::kind_reminder(&stored.ticket);
                }
                Ok(())
            }
            TicketCommand::Criterion(CriterionCommand::Add { id, text }) => {
                let (stored, _) = studio.add_criterion(&id, text)?;
                let added = stored.ticket.fields.criteria.items().last();
                let text =
                    added.map_or_else(String::new, |added| format!("added {} to {id}", added.id));
                report(json, &stored, &text)
            }
            TicketCommand::Criterion(CriterionCommand::Reword {
                id,
                criterion,
                text,
            }) => {
                let (stored, edited) = studio.reword_criterion(&id, criterion, text)?;
                report_edit(json, &stored, edited)
            }
            TicketCommand::Criterion(CriterionCommand::Remove { id, criterion }) => {
                let (stored, edited) = studio.remove_criterion(&id, criterion)?;
                report_edit(json, &stored, edited)
            }
            TicketCommand::Block { id, blockers } => {
                let blockers = BTreeSet::from_iter(blockers);
                let (stored, edited) = studio.add_blockers(&id, &blockers)?;
                report_edit(json, &stored, edited)
            }
            TicketCommand::Unblock { id, blockers } => {
                let blockers = BTreeSet::from_iter(blockers);
                let (stored, edited) = studio.remove_blockers(&id, &blockers)?;
                report_edit(json, &stored, edited)
            }
            TicketCommand::Move { id, workstream } => {
                let moved = studio.move_ticket(&id, &workstream)?;
                output::caveats(&moved.caveats);
                let text = match moved.edited {
                    Edited::Changed => format!("moved {id} to {workstream}"),
                    Edited::Unchanged => format!("{id} is already in {workstream}"),
                };
                report(json, &moved.stored, &text)
            }
            TicketCommand::Ready { id, review } => {
                let (stored, edited) = studio.mark_ready(&id, review)?;
                let review = stored.ticket.fields.review;
                let review =
                    review.map_or_else(String::new, |level| format!(", with {level} review"));
                let text = match edited {
                    Edited::Changed => format!("{id} is ready{review}"),
                    Edited::Unchanged => format!("{id} was already ready{review}"),
                };
                report(json, &stored, &text)
            }
            TicketCommand::Claim { id } => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let claimed = studio.claim_ticket(&id, &thread)?;
                output::caveats(&claimed.caveats);
                let text = match claimed.edited {
                    Edited::Changed => format!("leased {id} to thread {thread}"),
                    Edited::Unchanged => format!("{id} is already leased to thread {thread}"),
                };
                match json {
                    true => output::ticket_json(&claimed.stored, &Leases::held_by(thread))?,
                    false => output::line(&text)?,
                }
                if claimed.is_first_lease {
                    output::naming_reminder();
                }
                Ok(())
            }
            TicketCommand::Release { id } => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let stored = studio.release_ticket(&id, &thread)?;
                report(json, &stored, &format!("released {id}"))
            }
            TicketCommand::Accept {
                id,
                checked,
                outcome,
            } => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let outcome = outcome.as_deref().map(outcome_text).transpose()?;
                let args = AcceptArgs { checked, outcome };
                let accepted = studio.accept_ticket(&id, &thread, args)?;
                output::merging::unmet(&accepted.unmet);
                output::unfinished(&accepted.cleaning);
                match json {
                    true => output::merging::settled_json(
                        &accepted.stored,
                        &accepted.cleaning,
                        &Leases::held_by(thread),
                    )?,
                    false => output::merging::accepted_text(&accepted)?,
                }
                Ok(())
            }
            TicketCommand::Merge { id, approved } => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                let approval = match approved {
                    true => Approval::Given,
                    false => Approval::NotGiven,
                };
                let merged = studio.merge_ticket(&id, &thread, approval)?;
                output::unfinished(&merged.cleaning);
                match json {
                    true => output::merging::merged_json(&merged)?,
                    false => output::merging::merged_text(&merged)?,
                }
                match merged.refusal {
                    Some(refusal) => Err(refusal.into()),
                    None => Ok(()),
                }
            }
            TicketCommand::Close { id } => {
                let closed = studio.close_ticket(&id, calling_thread()?.as_ref())?;
                output::coverage_caveats(&closed.coverage);
                output::unfinished(&closed.cleaning);
                match json {
                    true => output::merging::closed_json(&closed)?,
                    false => output::merging::closed_text(&closed)?,
                }
                Ok(())
            }
            TicketCommand::Scrap { id } => {
                let scrapped = studio.scrap_ticket(&id, calling_thread()?.as_ref())?;
                output::unfinished(&scrapped.cleaning);
                match json {
                    true => output::merging::settled_json(
                        &scrapped.stored,
                        &scrapped.cleaning,
                        &Leases::default(),
                    )?,
                    false => output::merging::scrapped_text(&scrapped)?,
                }
                Ok(())
            }
            TicketCommand::Reopen { id } => report(
                json,
                &studio.reopen_ticket(&id)?,
                &format!("reopened {id} as a draft"),
            ),
        }
    }
}

fn outcome_text(file: &str) -> Result<Passage, Failure> {
    file_text(file)
        .map_err(Failure::Outcome)?
        .parse()
        .map_err(Failure::BlankOutcome)
}

fn report(json: bool, stored: &StoredTicket, text: &str) -> Result<(), Failure> {
    match json {
        true => output::ticket_json(stored, &Leases::of([stored]))?,
        false => output::line(text)?,
    }
    Ok(())
}

fn report_edit(json: bool, stored: &StoredTicket, edited: Edited) -> Result<(), Failure> {
    let id = &stored.ticket.id;
    let text = match edited {
        Edited::Changed => format!("changed {id}"),
        Edited::Unchanged => format!("{id} already has those values; nothing changed"),
    };
    report(json, stored, &text)
}

impl From<ListArgs> for TicketFilter {
    fn from(args: ListArgs) -> Self {
        Self {
            include_archived: args.archived,
            workstream: args.workstream,
            kind: args.kind,
            text: args.search,
        }
    }
}

impl AddArgs {
    fn into_create_args(self) -> Result<ticket::CreateArgs, Failure> {
        Ok(ticket::CreateArgs {
            title: self.title,
            kind: self.kind,
            priority: self.priority,
            labels: self.labels.into_iter().collect(),
            repositories: self.repositories.into_iter().collect(),
            body: body_text(self.body)?,
        })
    }
}

impl From<ChangeArgs> for ticket::EditArgs {
    fn from(args: ChangeArgs) -> Self {
        Self {
            title: args.title,
            kind: args.kind,
            priority: args.priority,
            labels: ticket::Diff {
                add: args.add_labels,
                remove: args.remove_labels,
            },
            repositories: ticket::Diff {
                add: args.add_repositories,
                remove: args.remove_repositories,
            },
        }
    }
}
