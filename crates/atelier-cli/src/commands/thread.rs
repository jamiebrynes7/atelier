use std::io;

use atelier_core::domain::agent;
use atelier_core::paseo::updating::rename;
use atelier_core::studio::error::StudioError;
use clap::{Args, Subcommand};

use crate::commands::{Context, calling_thread, file_text};
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct ThreadArgs {
    #[command(flatten)]
    context: Context,
    #[command(subcommand)]
    command: ThreadCommand,
}

#[derive(Subcommand)]
enum ThreadCommand {
    #[command(
        about = "Name the calling thread",
        long_about = "Set the title that Paseo shows for the calling thread, the Paseo agent that runs this command. Name it after the work it does. Leave a name alone that the user chose: this replaces it without asking, because Paseo doesn't say where a title came from."
    )]
    Name {
        #[arg(help = format!("One line of 1 to {} characters", agent::Name::LONGEST))]
        name: agent::Name,
    },
    #[command(
        about = "Hand a thread over to a new one, which takes its place",
        long_about = "Start a new thread that takes over from the calling thread, or from the one named. Use it for example when the chat has become long. The new thread has the same title, model and permissions, runs in the same workspace, and holds all tickets of the old one. Runs go on. It starts with a message that names the files of each ticket, each unfinished run, the last messages of the old thread, and the note. Write decisions about a ticket into the ticket first and commit that with `atelier commit`, because the new thread trusts those files over the messages, and a ticket with uncommitted changes can't be handed over, and say in the note what is in no ticket yet. At the end the old thread is archived, so a thread that hands itself over is interrupted there: make this the last thing it does. If the new thread can't be started or can't get the tickets, nothing changes and the old one goes on. It is refused while a run of the thread is still starting, and if a ticket of it can't be read. It works without a ticket too, unless the thread works for another studio. A thread that is archived or deleted can be named if it still holds a ticket."
    )]
    Replace {
        #[arg(help = "The thread to replace, instead of the calling one")]
        thread: Option<agent::Id>,
        #[arg(
            long,
            value_name = "FILE",
            help = "A file with what the new thread should know besides the tickets, or - for stdin"
        )]
        note: Option<String>,
    },
}

impl ThreadArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        match self.command {
            ThreadCommand::Name { name } => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                rename(&thread, &name).map_err(StudioError::from)?;
                match self.context.json {
                    true => output::named_thread_json(&thread, &name)?,
                    false => output::line(&format!("named thread {thread} \"{name}\""))?,
                }
                Ok(())
            }
            ThreadCommand::Replace { thread, note } => {
                let thread = match thread {
                    Some(thread) => thread,
                    None => calling_thread()?.ok_or(Failure::OutsidePaseo)?,
                };
                let note = note.map(|file| file_text(&file).map_err(Failure::Note));
                let note = note.transpose()?;
                let note = note.map(|note| note.parse().map_err(Failure::BlankNote));
                let studio = self.context.open_studio()?;
                let handed_over = studio.replace_thread(&thread, note.transpose()?.as_ref())?;
                let replaced = &handed_over.replaced;
                output::replacing::caveats(replaced);
                let printed = match self.context.json {
                    true => output::replacing::json(replaced),
                    false => output::replacing::text(&mut io::stdout().lock(), replaced),
                };
                if let Err(reason) = handed_over.archive_previous() {
                    output::replacing::not_archived(&thread, &reason);
                }
                Ok(printed?)
            }
        }
    }
}
