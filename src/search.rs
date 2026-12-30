//! The search worker: its own thread and EDS connection, so reading years of events and comparing
//! them never holds up the window or the reads of the view on show.

use cosmic_ext_log::{debug, error};
use std::collections::HashSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use calendar_core::search::{Found, Index};
use calendar_core::{Entry, make_entry, range};
use chrono::NaiveDate;
use chrono_tz::Tz;
use eds_calendar::{Client, Source};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

/// How many matches are listed.
const LIMIT: usize = 100;
/// How far back and ahead of today search looks. A series without an end has no last occurrence.
const BACK_MONTHS: i32 = 5 * 12;
const AHEAD_MONTHS: i32 = 2 * 12;
const CALL_TIMEOUT: Duration = Duration::from_secs(20);

pub enum Job {
    /// Read these calendars. Queries answer from what was read last.
    Load {
        sources: Vec<Source>,
        zone: Tz,
        today: NaiveDate,
    },
    Query {
        seq: u64,
        text: String,
        today: NaiveDate,
        hidden: HashSet<String>,
    },
    /// Read what these calendars hold from today on that has an organizer and guests.
    Invitations {
        sources: Vec<Source>,
        zone: Tz,
        today: NaiveDate,
    },
    /// Let go of what was read.
    Close,
}

/// What the worker sends back.
#[derive(Clone, Debug)]
pub enum Out {
    Answer(Answer),
    Invitations(Vec<Entry>),
}

#[derive(Clone, Debug)]
pub struct Answer {
    /// The `seq` of the query answered.
    pub seq: u64,
    pub found: Found,
    /// Calendars that could not be read.
    pub failed: usize,
}

/// Starts the worker; it ends when the job sender is dropped.
pub fn start() -> (mpsc::Sender<Job>, UnboundedReceiver<Out>) {
    let (jobs, rx) = mpsc::channel::<Job>();
    let (tx, answers) = unbounded();
    let spawned = std::thread::Builder::new()
        .name("search".into())
        .spawn(move || run(rx, tx));
    if spawned.is_err() {
        error!("worker-failed", "the worker did not start");
    }
    (jobs, answers)
}

fn run(rx: mpsc::Receiver<Job>, tx: UnboundedSender<Out>) {
    let mut index = Index::default();
    let mut failed = 0;
    while let Ok(first) = rx.recv() {
        // Of what piled up while the last job ran, only the newest of each kind matters.
        let (mut load, mut query, mut invitations) = (None, None, None);
        let mut next = Some(first);
        while let Some(job) = next.take().or_else(|| rx.try_recv().ok()) {
            match job {
                Job::Load { .. } => load = Some(job),
                Job::Query { .. } => query = Some(job),
                Job::Invitations { .. } => invitations = Some(job),
                Job::Close => {
                    (load, query) = (None, None);
                    index = Index::default();
                    failed = 0;
                }
            }
        }
        if let Some(Job::Invitations {
            sources,
            zone,
            today,
        }) = invitations
        {
            let started = Instant::now();
            let (mut entries, _) = read_range(
                &sources,
                zone,
                today,
                range::add_months(today, AHEAD_MONTHS),
            );
            entries.retain(|e| e.event.organizer.is_some() && !e.event.attendees.is_empty());
            debug!(
                "search",
                "{} events with guests read in {} ms",
                entries.len(),
                started.elapsed().as_millis()
            );
            if tx.unbounded_send(Out::Invitations(entries)).is_err() {
                return;
            }
        }
        if let Some(Job::Load {
            sources,
            zone,
            today,
        }) = load
        {
            let started = Instant::now();
            (index, failed) = read(&sources, zone, today);
            debug!(
                "search",
                "{} events read in {} ms, {failed} calendars failed",
                index.len(),
                started.elapsed().as_millis()
            );
        }
        if let Some(Job::Query {
            seq,
            text,
            today,
            hidden,
        }) = query
        {
            let started = Instant::now();
            let found = index.find(&text, today, LIMIT, |s| !hidden.contains(s));
            debug!(
                "search",
                "{} listed, {} more, in {} us",
                found.len(),
                found.more,
                started.elapsed().as_micros()
            );
            if tx
                .unbounded_send(Out::Answer(Answer { seq, found, failed }))
                .is_err()
            {
                return;
            }
        }
    }
}

fn read(sources: &[Source], zone: Tz, today: NaiveDate) -> (Index, usize) {
    let (entries, failed) = read_range(
        sources,
        zone,
        range::add_months(today, -BACK_MONTHS),
        range::add_months(today, AHEAD_MONTHS),
    );
    (Index::new(entries), failed)
}

/// The events of the days from `first` to `end`, and how many calendars could not be read.
fn read_range(
    sources: &[Source],
    zone: Tz,
    first: NaiveDate,
    end: NaiveDate,
) -> (Vec<Entry>, usize) {
    let from = range::day_start(first, zone);
    let to = range::day_start(end, zone);
    let Ok(client) = Client::connect(None, CALL_TIMEOUT) else {
        return (Vec::new(), sources.len());
    };
    let mut entries = Vec::new();
    let mut failed = 0;
    for source in sources {
        match client.read_calendar(source, zone, from, to) {
            Ok(read) => entries.extend(
                read.events
                    .into_iter()
                    .filter(|e| e.status != eds_calendar::Status::Canceled)
                    .map(|e| make_entry(e, zone)),
            ),
            Err(_) => failed += 1,
        }
    }
    (entries, failed)
}
