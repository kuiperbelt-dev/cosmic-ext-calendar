//! Asks Google Tasks for what EDS leaves out of a task (`calendar_core::google`), on a thread of its own.
//!
//! It asks only for the lists it is told to, which are those of accounts switched on in Settings. The token comes from
//! GNOME Online Accounts for each question. It is held in memory for that question, travels in the request's header, and
//! is never written, logged or put into an address. What Google answers is kept in the cache folder, without titles.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use calendar_core::google::{self, Extras, Kept, Outcome};
use curl::easy::{Easy, List};
use eds_calendar::{Client, RawSource, cache};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use zbus::blocking::{Connection, connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const SERVER: &str = "https://tasks.googleapis.com";
/// The variable that names a server of a check script instead.
const SERVER_VAR: &str = "CALENDAR_GOOGLE_TASKS";
const FILE: &str = "google-tasks.json";
const GOA: &str = "org.gnome.OnlineAccounts";
const GOA_ACCOUNT: &str = "org.gnome.OnlineAccounts.Account";
const GOA_OAUTH2: &str = "org.gnome.OnlineAccounts.OAuth2Based";
/// Online Accounts may have to fetch a new token first.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// A hundred tasks each.
const MOST_PAGES: usize = 50;
const MOST_BYTES: usize = 4 * 1024 * 1024;

pub enum Job {
    /// The source UIDs of the lists to ask for.
    Ask(Vec<String>),
    Keep(Kept),
}

/// What came of asking for one list.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub list: String,
    /// In seconds since 1970.
    pub asked: i64,
    pub tasks: Result<Extras, Outcome>,
}

/// Has no `Debug`, so that it cannot get into a log line.
struct Token(String);

fn log(msg: &str) {
    say!("{} google: {msg}", crate::clock());
}

/// What an earlier run was told; nothing when the file is missing or cannot be read.
pub fn load() -> Kept {
    let text = cache::dir(crate::APP_ID).and_then(|d| std::fs::read(d.join(FILE)).ok());
    text.and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn save(kept: &Kept) {
    let Some(dir) = cache::dir(crate::APP_ID) else {
        return;
    };
    let saved = if kept.lists.is_empty() {
        std::fs::remove_file(dir.join(FILE))
    } else {
        let text = serde_json::to_vec(kept).map_err(std::io::Error::from);
        text.and_then(|t| cache::write_private(&dir, FILE, &t))
    };
    match saved {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            log(&format!("not kept: {}", e.kind()));
        }
        _ => {}
    }
}

/// Starts the thread; it ends when the job sender is dropped. The answers to one question come together.
pub fn start() -> (mpsc::Sender<Job>, UnboundedReceiver<Vec<Answer>>) {
    let (jobs, rx) = mpsc::channel::<Job>();
    let (tx, answers) = unbounded();
    let spawned = std::thread::Builder::new()
        .name("google".into())
        .spawn(move || run(rx, tx));
    if spawned.is_err() {
        log("the thread did not start");
    }
    (jobs, answers)
}

fn run(rx: mpsc::Receiver<Job>, tx: UnboundedSender<Vec<Answer>>) {
    while let Ok(job) = rx.recv() {
        match job {
            Job::Keep(kept) => save(&kept),
            Job::Ask(lists) => {
                let answers = answer(&lists);
                let read = answers.iter().filter_map(|a| a.tasks.as_ref().ok());
                let (count, tasks) = read.fold((0, 0), |(n, t), l| (n + 1, t + l.len()));
                log(&format!("{count} of {} lists, {tasks} tasks", lists.len()));
                if tx.unbounded_send(answers).is_err() {
                    return;
                }
            }
        }
    }
}

fn answer(lists: &[String]) -> Vec<Answer> {
    let sources = Client::connect(None, CALL_TIMEOUT).and_then(|c| c.raw_sources());
    let bus = connection::Builder::session().and_then(|b| b.method_timeout(CALL_TIMEOUT).build());
    let base = server(std::env::var(SERVER_VAR).ok());
    ask(
        &sources.unwrap_or_default(),
        lists,
        cache::now(),
        &mut |account| token(bus.as_ref().map_err(|_| Outcome::Silent)?, account),
        &mut |list, page, token| get(&google::address(&base, list, page), token),
    )
}

/// Google's server, or a check script's on this computer. Another one is not taken: it would be given a token.
fn server(named: Option<String>) -> String {
    let here = |s: &String| {
        s.strip_prefix("http://127.0.0.1:")
            .is_some_and(|port| port.parse::<u16>().is_ok())
    };
    named.filter(here).unwrap_or_else(|| SERVER.to_string())
}

/// Fetches one page of a list, by the list's id and the page's token.
type GetPage<'a> = dyn FnMut(&str, Option<&str>, &Token) -> Result<String, Outcome> + 'a;

/// Asks for each list, with one token for all lists of an account. After a list that nobody answered for, the
/// account's other lists are not tried.
fn ask(
    sources: &[RawSource],
    lists: &[String],
    now: i64,
    token: &mut dyn FnMut(&str) -> Result<Token, Outcome>,
    get: &mut GetPage<'_>,
) -> Vec<Answer> {
    let mut tokens: HashMap<String, Result<Token, Outcome>> = HashMap::new();
    let mut one = |uid: &str| {
        let place = google::place(sources, uid).ok_or(Outcome::Refused)?;
        let account = tokens
            .entry(place.account)
            .or_insert_with_key(|account| token(account));
        let tasks = match account {
            Ok(token) => pages(|page| get(&place.list, page, token)),
            Err(outcome) => Err(*outcome),
        };
        if tasks == Err(Outcome::Silent) {
            *account = Err(Outcome::Silent);
        }
        tasks
    };
    lists
        .iter()
        .map(|list| Answer {
            list: list.clone(),
            asked: now,
            tasks: one(list),
        })
        .collect()
}

/// All pages of a list. A list with a page missing is no answer.
fn pages(mut get: impl FnMut(Option<&str>) -> Result<String, Outcome>) -> Result<Extras, Outcome> {
    let mut all = Extras::new();
    let mut next = None;
    for _ in 0..MOST_PAGES {
        let text = get(next.as_deref())?;
        // Something else than Google answered, such as a network's sign-in page.
        let (tasks, after) = google::read_page(&text).ok_or(Outcome::Silent)?;
        all.extend(tasks);
        next = after;
        if next.is_none() {
            break;
        }
    }
    Ok(all)
}

/// Reads an address with the token in the request's header. The token goes to this address and to no other: a
/// redirect is not followed. libcurl checks the server's certificate against the system's.
fn get(address: &str, token: &Token) -> Result<String, Outcome> {
    if !address.starts_with("https://") && !address.starts_with("http://127.0.0.1:") {
        return Err(Outcome::Silent);
    }
    let (status, body) = request(address, token).map_err(|e| {
        // The number alone: an error's text can hold the address, and with it the list's id.
        log(&format!("no answer, curl {}", e.code()));
        Outcome::Silent
    })?;
    match status {
        200 => return String::from_utf8(body).map_err(|_| Outcome::Silent),
        _ => log(&format!("status {status}")),
    }
    Err(match status {
        400..=499 => Outcome::Refused,
        _ => Outcome::Silent,
    })
}

fn request(address: &str, token: &Token) -> Result<(u32, Vec<u8>), curl::Error> {
    let mut headers = List::new();
    headers.append(&format!("Authorization: Bearer {}", token.0))?;
    let mut easy = Easy::new();
    easy.url(address)?;
    easy.http_headers(headers)?;
    easy.follow_location(false)?;
    easy.timeout(REQUEST_TIMEOUT)?;
    easy.useragent("cosmic-ext-calendar")?;
    let mut body = Vec::new();
    let mut transfer = easy.transfer();
    transfer.write_function(|part| {
        // Taking less than was given ends the transfer with an error.
        if body.len() + part.len() > MOST_BYTES {
            return Ok(0);
        }
        body.extend_from_slice(part);
        Ok(part.len())
    })?;
    transfer.perform()?;
    drop(transfer);
    Ok((easy.response_code()?, body))
}

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// The access token of the account with this id. Online Accounts renews one that has run out.
fn token(bus: &Connection, account: &str) -> Result<Token, Outcome> {
    let silent = |what: &'static str| {
        move |_: zbus::Error| {
            log(what);
            Outcome::Silent
        }
    };
    let reply = bus
        .call_method(
            Some(GOA),
            "/org/gnome/OnlineAccounts",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .map_err(silent("Online Accounts does not answer"))?;
    let objects: Objects = reply
        .body()
        .deserialize()
        .map_err(silent("Online Accounts answers something else"))?;
    let path = objects.iter().find_map(|(path, faces)| {
        let props = faces.get(GOA_ACCOUNT)?;
        let text = |k: &str| props.get(k).and_then(|v| <&str>::try_from(v).ok());
        let set = |k: &str| props.get(k).and_then(|v| bool::try_from(v).ok()) == Some(true);
        let usable = text("Id") == Some(account)
            && text("ProviderType") == Some("google")
            && faces.contains_key(GOA_OAUTH2)
            && !set("AttentionNeeded")
            && !set("CalendarDisabled");
        usable.then_some(path)
    });
    let Some(path) = path else {
        log("the account is not signed in");
        return Err(Outcome::Refused);
    };
    let reply = bus
        .call_method(Some(GOA), path, Some(GOA_OAUTH2), "GetAccessToken", &())
        .map_err(|e| {
            log("no token");
            match e {
                zbus::Error::MethodError(name, ..) if name.ends_with(".NotAuthorized") => {
                    Outcome::Refused
                }
                _ => Outcome::Silent,
            }
        })?;
    let (token, _seconds): (String, i32) = reply
        .body()
        .deserialize()
        .map_err(silent("Online Accounts answers something else"))?;
    Ok(Token(token))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;

    fn list(uid: &str, id: &str, account: &str) -> RawSource {
        RawSource {
            uid: uid.into(),
            data: format!(
                "[Data Source]\nParent={account}\n[Resource]\nIdentity=gtasks::{id}\n\
                 [GNOME Online Accounts]\nAccountId={account}\n"
            ),
            status: String::new(),
        }
    }

    const ONE: &str =
        r#"{"items": [{"id": "t", "deadline": {"date": {"year": 2027, "month": 3, "day": 12}}}]}"#;

    #[test]
    fn an_account_is_asked_for_one_token_and_a_silent_one_is_left_alone() {
        let sources = [
            list("a1", "A1", "a"),
            list("a2", "A2", "a"),
            list("b1", "B1", "b"),
            list("b2", "B2", "b"),
            list("c1", "C1", "c"),
        ];
        let lists = ["a1", "a2", "b1", "b2", "c1", "gone"].map(str::to_string);
        let (tokens, gets) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let answers = ask(
            &sources,
            &lists,
            77,
            &mut |account| {
                tokens.borrow_mut().push(account.to_string());
                match account {
                    "c" => Err(Outcome::Refused),
                    _ => Ok(Token(format!("token-{account}"))),
                }
            },
            &mut |list, _, token| {
                gets.borrow_mut().push(format!("{list} {}", token.0));
                match list {
                    "A1" => Err(Outcome::Refused),
                    "B1" => Err(Outcome::Silent),
                    _ => Ok(ONE.to_string()),
                }
            },
        );
        assert_eq!(*tokens.borrow(), ["a", "b", "c"]);
        assert_eq!(*gets.borrow(), ["A1 token-a", "A2 token-a", "B1 token-b"]);
        let got: Vec<_> = answers
            .iter()
            .map(|a| (a.list.as_str(), a.asked, a.tasks.as_ref().map(|t| t.len())))
            .collect();
        assert_eq!(
            got,
            [
                ("a1", 77, Err(&Outcome::Refused)),
                ("a2", 77, Ok(1)),
                ("b1", 77, Err(&Outcome::Silent)),
                ("b2", 77, Err(&Outcome::Silent)),
                ("c1", 77, Err(&Outcome::Refused)),
                ("gone", 77, Err(&Outcome::Refused)),
            ]
        );
    }

    #[test]
    fn every_page_is_read_and_a_missing_one_is_no_answer() {
        let page = |id: &str, next: &str| {
            format!(r#"{{"nextPageToken": "{next}", "items": [{{"id": "{id}"}}]}}"#)
        };
        let all = pages(|p| {
            Ok(match p {
                None => page("a", "2"),
                Some("2") => page("b", "3"),
                _ => page("c", ""),
            })
        });
        let ids: Vec<String> = all.unwrap().into_keys().collect();
        assert_eq!(ids, ["a", "b", "c"]);
        let cut = pages(|p| match p {
            None => Ok(page("a", "2")),
            Some(_) => Err(Outcome::Silent),
        });
        assert_eq!(cut, Err(Outcome::Silent));
        assert_eq!(
            pages(|_| Ok("<html>Welcome to the hotel</html>".into())),
            Err(Outcome::Silent)
        );
        // A server that never stops naming a next page is left after a while.
        assert_eq!(pages(|_| Ok(page("a", "again"))).unwrap().len(), 1);
    }

    /// Answers one request with `head` and `body`; gives back what it was sent.
    fn serve(head: &str, body: &str) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let text = format!(
            "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
                .collect();
            // The other side may stop reading.
            let _ = stream.write_all(text.as_bytes());
            request
        });
        (base, served)
    }

    #[test]
    fn the_token_travels_in_the_header_alone() {
        let (base, served) = serve("200 OK", ONE);
        let address = google::address(&base, "list1", None);
        let text = get(&address, &Token("made-up".into())).unwrap();
        assert_eq!(text, ONE);
        let request = served.join().unwrap();
        assert!(
            request[0].starts_with("GET /tasks/v1/lists/list1/tasks?"),
            "{request:?}"
        );
        let with_token: Vec<String> = request
            .iter()
            .filter(|l| l.contains("made-up"))
            .map(|l| l.to_lowercase())
            .collect();
        assert_eq!(with_token, ["authorization: bearer made-up"]);
    }

    #[test]
    fn a_refusal_waits_longer_than_a_failure_and_no_redirect_is_followed() {
        // One that would answer.
        let (other, _served) = serve("200 OK", ONE);
        let elsewhere = format!("302 Found\r\nLocation: {other}/");
        for (head, outcome) in [
            ("401 Unauthorized", Outcome::Refused),
            ("403 Forbidden", Outcome::Refused),
            ("429 Too Many Requests", Outcome::Refused),
            ("503 Service Unavailable", Outcome::Silent),
            (&elsewhere, Outcome::Silent),
        ] {
            let (base, served) = serve(head, "{}");
            let got = get(&base, &Token("made-up".into()));
            assert_eq!(got, Err(outcome), "{head}");
            served.join().unwrap();
        }
    }

    #[test]
    fn only_this_computer_can_stand_in_for_google() {
        let named = |s: &str| server(Some(s.to_string()));
        assert_eq!(named("http://127.0.0.1:8080"), "http://127.0.0.1:8080");
        for other in [
            "http://127.0.0.1:80@example.test",
            "http://127.0.0.1.example.test",
            "https://example.test",
            "",
        ] {
            assert_eq!(named(other), "https://tasks.googleapis.com", "{other}");
        }
        assert_eq!(server(None), "https://tasks.googleapis.com");
    }

    #[test]
    fn a_plain_connection_leaves_this_computer_for_nobody() {
        let (base, _served) = serve("200 OK", ONE);
        let token = Token("made-up".into());
        let elsewhere = base.replace("127.0.0.1", "localhost");
        assert_eq!(get(&elsewhere, &token), Err(Outcome::Silent));
        assert!(get(&base, &token).is_ok());
    }

    /// Without the system's library the build makes one of its own, which knows no https.
    #[test]
    fn the_library_can_make_secure_connections() {
        assert!(curl::Version::get().feature_ssl());
    }

    #[test]
    fn an_endless_answer_is_given_up() {
        let (base, served) = serve("200 OK", &" ".repeat(MOST_BYTES + 1));
        let got = get(&base, &Token("made-up".into()));
        assert_eq!(got, Err(Outcome::Silent));
        let _ = served.join();
    }
}
