use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::{OnceLock, mpsc},
    thread,
};
struct Job {
    prompt: String,
    reply: mpsc::Sender<(usize, u64)>,
}
static QUEUE: OnceLock<mpsc::SyncSender<Job>> = OnceLock::new();
pub fn init(path: &Path) {
    let dir = path.to_owned();
    if !dir.join("FlowRank.exe").is_file() {
        return;
    }
    thread::spawn(move || {
        let Ok(mut child) = Command::new(dir.join("FlowRank.exe"))
            .current_dir(&dir)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut pipe = child.stdin.take().unwrap();
        if output.next().and_then(Result::ok).as_deref() == Some("READY") {
            let (tx, rx) = mpsc::sync_channel::<Job>(1);
            let _ = QUEUE.set(tx);
            for job in rx {
                if writeln!(pipe, "{}", job.prompt)
                    .and_then(|_| pipe.flush())
                    .is_err()
                {
                    break;
                }
                let Some(Ok(line)) = output.next() else { break };
                if let Some((id, time)) = line.split_once(' ') {
                    if let (Ok(i), Ok(us)) = (id.parse(), time.parse()) {
                        let _ = job.reply.send((i, us));
                    }
                }
            }
        }
        drop(pipe);
        let _ = child.wait();
    });
}
#[derive(Debug)]
pub struct Choice {
    layouts: Vec<String>,
    reply: Option<mpsc::Receiver<(usize, u64)>>,
}
impl Choice {
    pub fn pick(self) -> String {
        let id = self
            .reply
            .and_then(|r| r.try_recv().ok())
            .map_or(0, |x| x.0);
        self.layouts.get(id).unwrap_or(&self.layouts[0]).clone()
    }
}
fn norm(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase()
}
fn count(w: &str) -> Option<usize> {
    [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ]
    .iter()
    .position(|x| *x == w)
    .or_else(|| w.parse().ok())
    .filter(|n| (2..=12).contains(n))
}
fn cap(s: &str) -> String {
    let mut it = s.chars();
    if let Some(c) = it.next() {
        c.to_uppercase().to_string() + it.as_str()
    } else {
        String::new()
    }
}
fn verb(s: &str) -> bool {
    matches!(
        s,
        "review"
            | "send"
            | "write"
            | "test"
            | "do"
            | "ask"
            | "buy"
            | "make"
            | "plan"
            | "run"
            | "check"
            | "build"
            | "create"
            | "evaluate"
            | "deploy"
            | "read"
            | "finish"
            | "update"
            | "prepare"
            | "call"
            | "email"
            | "design"
            | "release"
            | "publish"
            | "research"
            | "book"
            | "fix"
            | "add"
            | "compare"
            | "collect"
            | "schedule"
            | "get"
            | "pay"
            | "install"
            | "take"
            | "clean"
            | "launch"
            | "verify"
            | "open"
            | "close"
            | "share"
            | "discuss"
            | "order"
            | "draft"
            | "find"
            | "remove"
            | "set"
            | "compile"
            | "look"
            | "train"
            | "measure"
            | "generate"
            | "document"
    )
}
pub fn prepare(source: &str) -> Option<Choice> {
    choose(source, None)
}
pub fn choose(source: &str, early: Option<Choice>) -> Option<Choice> {
    if !(18..=3500).contains(&source.len()) || source.contains(['\n', '\r', '\t', '•']) {
        return None;
    }
    let low = source.to_ascii_lowercase();
    if !["bullet", "list", "tasks", "steps"]
        .iter()
        .any(|k| low.contains(k))
    {
        return None;
    }
    let ts: Vec<_> = source.split_whitespace().collect();
    let keys: Vec<_> = ts.iter().map(|s| norm(s)).collect();
    let w = |i: usize| keys.get(i).map(String::as_str).unwrap_or("");
    let mut start = None;
    let mut numbered = false;
    for i in 0..keys.len().min(64) {
        let before = |s: &str| keys[..i].iter().rev().take(10).any(|x| x == s);
        let pair = matches!(w(i), "bullet" | "bulleted" | "numbered")
            && matches!(w(i + 1), "points" | "list" | "items");
        if pair || matches!(w(i), "list" | "bullets" | "checklist") {
            if i > 0
                && ![
                    "make",
                    "create",
                    "give",
                    "use",
                    "put",
                    "as",
                    "into",
                    "format",
                    "want",
                    "need",
                    "please",
                    "write",
                    "turn",
                    "generate",
                    "add",
                    "these",
                    "following",
                ]
                .iter()
                .any(|v| before(v))
            {
                continue;
            }
            if keys[..i].iter().any(|x| {
                matches!(
                    &**x,
                    "don't"
                        | "don’t"
                        | "not"
                        | "never"
                        | "avoid"
                        | "without"
                        | "how"
                        | "why"
                        | "said"
                        | "says"
                        | "explain"
                        | "mention"
                        | "whether"
                )
            }) {
                return None;
            }
            numbered = w(i) == "numbered" || before("numbered");
            start = Some(i + if pair { 2 } else { 1 });
            break;
        }
    }
    if start.is_none() {
        for i in 0..keys.len().min(14) {
            if matches!(w(i), "tasks" | "steps" | "items")
                && (ts[i].ends_with(':') || w(i + 1) == "first")
                && matches!(w(0), "here" | "these" | "my" | "tasks" | "steps")
            {
                start = Some(i + 1);
                numbered = w(i) == "steps";
                break;
            }
        }
    }
    let mut a = start?;
    let mut end = ts.len();
    let mut expected = None;
    for i in 0..a {
        if matches!(
            w(i + 1),
            "things" | "bullet" | "bullets" | "tasks" | "items" | "steps"
        ) && count(w(i)).is_some()
        {
            expected = count(w(i))
        }
    }
    if end >= 3
        && matches!(w(end - 3), "these" | "those" | "the")
        && matches!(
            w(end - 1),
            "steps" | "items" | "tasks" | "things" | "points"
        )
        && count(w(end - 2)).is_some()
    {
        expected = count(w(end - 2));
        end -= 3;
    }
    let mut heading = String::new();
    for i in 1..a {
        if w(i) == "project" && !matches!(w(i - 1), "the" | "this" | "our" | "my" | "your" | "a") {
            let mut l = i - 1;
            while l > 0
                && i - l < 4
                && ts[l - 1].starts_with(char::is_uppercase)
                && !matches!(
                    w(l - 1),
                    "in" | "the" | "for" | "of" | "on" | "this" | "my" | "our"
                )
                && !ts[l - 1].ends_with('.')
            {
                l -= 1
            }
            heading = format!("{} project tasks", ts[l..i].join(" "));
        }
    }
    if a > 12
        && heading.is_empty()
        && !keys[..a]
            .iter()
            .any(|x| matches!(&**x, "tasks" | "items" | "steps" | "following"))
    {
        return None;
    }
    if keys[..a.saturating_sub(2)].iter().any(|x| {
        verb(x)
            && !matches!(
                &**x,
                "make" | "create" | "do" | "write" | "add" | "generate"
            )
    }) {
        return None;
    }
    if matches!(w(a), "first" | "firstly" | "one" | "1") {
        a += 1
    }
    if a >= end
        || end - a > 200
        || matches!(w(a), "in" | "for" | "of" | "about" | "with" | "from" | "to")
    {
        return None;
    }
    let mut edges: Vec<(usize, usize, u8)> = vec![];
    for i in a + 1..end {
        let prev = ts[i - 1];
        let word = w(i);
        if edges.last().is_some_and(|&(_, after, _)| i <= after) {
            continue;
        }
        let marker = matches!(
            word,
            "then" | "next" | "finally" | "secondly" | "thirdly" | "lastly"
        ) || matches!(word, "second" | "third" | "fourth" | "fifth" | "sixth")
            && (prev.ends_with([',', '.', ';']) || verb(w(i + 1)))
            || matches!(word, "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
                && ts[i].ends_with(['.', ')']);
        let (skip, strength) = if marker {
            (1, 10)
        } else if word == "and" && w(i + 1) == "then" {
            (2, 10)
        } else if word == "and"
            && (verb(w(i + 1)) || prev.ends_with(',') || expected.is_some() || !verb(w(a)))
        {
            (1, if prev.ends_with(',') { 6 } else { 2 })
        } else if prev.ends_with([';', '.', '?', '!'])
            && !matches!(w(i - 1), "dr" | "mr" | "mrs" | "ms" | "e.g" | "i.e")
        {
            (0, 8)
        } else if prev.ends_with(',') {
            (0, if verb(word) { 7 } else { 4 })
        } else {
            continue;
        };
        if i + skip < end {
            edges.push((i, i + skip, strength))
        }
    }
    if edges.is_empty() || edges.len() > 16 {
        return None;
    }
    let strong = edges.iter().filter(|x| x.2 >= 4).count();
    let wanted = expected.unwrap_or_else(|| {
        if strong == 0 {
            edges.len() + 1
        } else {
            strong + 1
        }
    });
    if wanted > edges.len() + 1 || !(2..=12).contains(&wanted) {
        return None;
    }
    let mut ranked: Vec<usize> = (0..edges.len()).collect();
    ranked.sort_by_key(|&i| std::cmp::Reverse(edges[i].2));
    let primary = ranked[..wanted - 1].to_vec();
    let mut options = vec![primary.clone()];
    for &extra in &ranked[wanted - 1..] {
        if options.len() >= 4 {
            break;
        }
        if expected.is_none() {
            let mut x = primary.clone();
            x.push(extra);
            options.push(x)
        }
        if let Some(&last) = primary.last() {
            if edges[last].2 < 9 && options.len() < 4 {
                let mut x = primary.clone();
                x.pop();
                x.push(extra);
                options.push(x)
            }
        }
    }
    let mut layouts = vec![];
    let mut prompt = format!("{} Dictation: {}", options.len(), source);
    for mut cuts in options {
        cuts.sort_unstable();
        let mut items = vec![];
        let mut left = a;
        for i in cuts.into_iter().chain([edges.len()]) {
            let (stop, after, _) = edges.get(i).copied().unwrap_or((end, end, 0));
            let mut item = ts[left..stop]
                .join(" ")
                .trim_matches([' ', ',', ';', ':', '.'])
                .to_owned();
            if item.is_empty() {
                return None;
            }
            if !heading.is_empty() {
                item = item.replace("the whole thing", "the whole project")
            }
            if item.starts_with("do the research on ") {
                item = item.replacen("do the research on ", "conduct research on ", 1)
            }
            items.push(cap(&item));
            left = after
        }
        prompt.push_str(&format!(
            "\t{}. {}",
            (b'A' + layouts.len() as u8) as char,
            items.join(" | ")
        ));
        let mut lines = vec![];
        if !heading.is_empty() {
            lines.push(heading.clone())
        }
        for (i, item) in items.iter().enumerate() {
            let prefix = if numbered {
                format!("{}. ", i + 1)
            } else {
                "• ".into()
            };
            let mut line = prefix + item;
            if item.split_whitespace().count() > 1 && !line.ends_with(['.', '!', '?']) {
                line.push('.')
            }
            lines.push(line)
        }
        layouts.push(lines.join("\r\n"))
    }
    if let Some(prev) = early {
        if prev.reply.is_some() && prev.layouts == layouts {
            return Some(prev);
        }
    }
    let reply = if layouts.len() > 1 {
        QUEUE.get().and_then(|tx| {
            let (reply, rx) = mpsc::channel();
            tx.try_send(Job { prompt, reply }).ok().map(|_| rx)
        })
    } else {
        None
    };
    Some(Choice { layouts, reply })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Transcript, Word, plan};
    use std::time::{Duration, Instant};
    const EXAMPLE: &str =
        "Create three bullet points. First check the budget, call Nina, then book the venue.";
    fn input(text: &str) -> Transcript {
        Transcript {
            words: vec![Word {
                text: text.into(),
                start: 0.,
                end: 0.2,
                join: false,
            }],
            speech: vec![],
        }
    }
    const EXPECTED: &str = "• Check the budget.\r\n• Call Nina.\r\n• Book the venue.";
    #[test]
    fn regressions() {
        for x in [
            "Why do we use bullet points in documents, and where?",
            "Do not create bullet points. Review it, write it.",
            "The list is important, and it is long.",
            "Can you send me the report tomorrow morning?",
            "I use a list of words, phrases and names.",
            "Please press enter to continue.",
            "Please tell me how to create bullet points in Word. First click the menu, then start.",
        ] {
            assert!(prepare(x).is_none(), "{x}")
        }
        assert_eq!(prepare(EXAMPLE).unwrap().pick(), EXPECTED);
        assert_eq!(prepare("Make a numbered list. First call Alice, then book the room, finally send the agenda.").unwrap().pick(),"1. Call Alice.\r\n2. Book the room.\r\n3. Send the agenda.");
        assert_eq!(prepare("Create three bullet points. First check the budget, call Nina, then book the venue.").unwrap().pick(),"• Check the budget.\r\n• Call Nina.\r\n• Book the venue.");
        let mut test = prepare(EXAMPLE).unwrap();
        let (_blocked, rx) = mpsc::channel();
        test.reply = Some(rx);
        assert_eq!(test.pick(), EXPECTED);
    }
    #[test]
    #[ignore]
    fn benchmark() {
        let root = Path::new(".");
        crate::dictionary::load(&root.join("dictionary.json")).unwrap();
        let now = Instant::now();
        init(&root.join("fmt"));
        let mut p = plan(input(EXAMPLE));
        p.resolve();
        assert_eq!(p.text, EXPECTED);
        println!("Fallback verified: {}", p.text);
        while QUEUE.get().is_none() && now.elapsed().as_secs() < 150 {
            thread::sleep(Duration::from_millis(50))
        }
        assert!(QUEUE.get().is_some());
        println!("Worker ready in {:?}", now.elapsed());
        let mut samples = vec![];
        for i in 0..11 {
            let mut p = plan(input(EXAMPLE));
            let choice = p.choice.take().unwrap();
            let (id, us) = choice
                .reply
                .unwrap()
                .recv_timeout(Duration::from_secs(60))
                .unwrap();
            let selected = &choice.layouts[id];
            println!("trial {i}: choice {id}, inference {us} us");
            if i == 0 {
                println!("Selected output:\n{selected}")
            } else {
                samples.push(us)
            }
            assert_eq!(selected, EXPECTED);
        }
        samples.sort_unstable();
        println!("Warm median {} us", (samples[4] + samples[5]) / 2);
        let normal =
            "Please send me the notes before lunch. We can review the report tomorrow morning.";
        let start = Instant::now();
        for _ in 0..10000 {
            assert!(prepare(std::hint::black_box(normal)).is_none())
        }
        println!(
            "Normal bypass {} ns per utterance",
            start.elapsed().as_nanos() / 10000
        );
    }
}
