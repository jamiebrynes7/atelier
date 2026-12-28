use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

use atelier_core::studio::Studio;
use atelier_core::studio::tickets::TicketFilter;

const TICKETS: usize = 10_000;
const WORKSTREAMS: usize = 100;
const OPEN_IN: usize = 5;
const ROUNDS: usize = 9;

fn main() {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir_all(directory.path().join(".atelier")).unwrap();
    fs::write(directory.path().join(".atelier/config.toml"), "").unwrap();
    generate(directory.path());
    let studio = Studio::open(directory.path()).unwrap();

    let everything = TicketFilter {
        include_archived: true,
        ..TicketFilter::default()
    };
    let search = TicketFilter {
        text: Some("Needle".to_owned()),
        ..everything.clone()
    };
    let last = format!("t-{}", TICKETS - 1).parse().unwrap();
    assert_eq!(studio.tickets(&everything).unwrap().tickets.len(), TICKETS);
    assert_eq!(studio.tickets(&search).unwrap().tickets.len(), 1);

    println!("{TICKETS} tickets, 1 in {OPEN_IN} open, median of {ROUNDS} rounds");
    measure("list open", || {
        studio.tickets(&TicketFilter::default()).unwrap()
    });
    measure("list with the archive", || {
        studio.tickets(&everything).unwrap()
    });
    measure("search with the archive", || {
        studio.tickets(&search).unwrap()
    });
    measure("look up by id", || studio.ticket(&last).unwrap());
}

fn measure<T>(name: &str, mut run: impl FnMut() -> T) {
    let mut times: Vec<Duration> = (0..ROUNDS)
        .map(|_| {
            let start = Instant::now();
            black_box(run());
            start.elapsed()
        })
        .collect();
    times.sort();
    println!("{name:24} {:8.1?}", times[ROUNDS / 2]);
}

fn generate(root: &Path) {
    for workstream in 0..WORKSTREAMS {
        let folder = root.join(format!("workstreams/w-{workstream}-goal"));
        fs::create_dir_all(&folder).unwrap();
        let fields = format!(
            "---\nid: w-{workstream}\ntitle: Goal\nstatus: open\ncreated_at: 2026-12-28T10:00:00Z\n---\n"
        );
        fs::write(folder.join("workstream.md"), fields).unwrap();
    }
    let paragraph = "What to build, and why it matters to the user.\n".repeat(40);
    for ticket in 0..TICKETS {
        let (place, status) = match ticket % OPEN_IN {
            0 => ("", "ready"),
            _ => ("archive/", "done"),
        };
        let workstream = ticket % WORKSTREAMS;
        let folder = root.join(format!(
            "{place}workstreams/w-{workstream}-goal/tickets/t-{ticket}-title"
        ));
        fs::create_dir_all(&folder).unwrap();
        let needle = if ticket == TICKETS / 2 {
            "needle\n"
        } else {
            ""
        };
        let blocker = ticket / 2;
        let content = format!(
            "---\nid: t-{ticket}\ntitle: Title {ticket}\nstatus: {status}\npriority: normal\ncreated_at: 2026-12-28T10:00:00Z\nblockers: [t-{blocker}]\n---\n{paragraph}{needle}"
        );
        fs::write(folder.join("ticket.md"), content).unwrap();
    }
}
