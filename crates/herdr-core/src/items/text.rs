//! Words for people and agents: the mail an owner's write sends, and an
//! event as one line.
use super::*;
use crate::mail::CLI;

/// A comment longer than this is cut in mail: the rest is one `show` away.
pub const MAIL_COMMENT: usize = 2 * 1024;

fn cut(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.to_string();
    }
    text.chars().take(max).collect()
}

/// `2. Wait for Monday — "only after CI"`, or `"only after CI"`.
pub fn answer(q: Option<&Question>, pick: &[u32], text: Option<&str>) -> String {
    let label = pick.first().and_then(|&k| {
        let o = q?.asked.options.get((k as usize).checked_sub(1)?)?;
        Some(format!("{k}. {}", o.label))
    });
    match (label, text) {
        (Some(l), Some(t)) => format!("{l} — \"{t}\""),
        (Some(l), None) => l,
        (None, Some(t)) => format!("\"{t}\""),
        (None, None) => String::new(),
    }
}

/// The mail an owner's write sends its agent: what the owner did, and where
/// the item stands after it. Never longer than mail takes.
pub fn mail(item: &Item, events: &[Event]) -> String {
    let head = format!("{} \"{}\"", item.id, item.title);
    let mut lines = Vec::new();
    let mut answered = false;
    for e in events {
        match &e.what {
            What::Answer { answers } => {
                answered = true;
                lines.push(format!("{head}: the owner answered."));
                for a in answers {
                    let q = item.question(&a.question);
                    let prompt = q.map_or("", |q| q.asked.prompt.as_str());
                    lines.push(format!("{} {prompt} → {}", a.question, answer(q, &a.pick, a.text.as_deref())));
                }
            }
            What::Comment { text } => {
                lines.push(format!("{head}: the owner commented:"));
                if text.chars().count() > MAIL_COMMENT {
                    lines.push(format!("{}… (read all: {CLI} item show {})", cut(text, MAIL_COMMENT), item.id));
                } else {
                    lines.push(text.clone());
                }
            }
            What::Status { to: Status::Done, note, .. } => {
                let note = note.as_ref().map(|n| format!(": {n}")).unwrap_or_default();
                lines.push(format!("{head}: the owner marked it done{note}."));
            }
            What::Status { to: Status::Cancelled, reason, .. } => {
                let reason = reason.as_ref().map(|r| format!(": {r}")).unwrap_or_default();
                lines.push(format!("{head}: the owner cancelled it{reason}."));
            }
            _ => {}
        }
    }
    let open: Vec<&str> = item.open_questions().map(|q| q.id.as_str()).collect();
    let rest = match (answered, open.is_empty()) {
        (true, true) => " Nothing else is open.".to_string(),
        (_, false) => format!(" Still open: {}.", open.join(", ")),
        (false, true) => String::new(),
    };
    lines.push(format!("Status: {}, version {}.{rest}", item.status.name(), item.version));
    lines.join("\n")
}

/// The first line that says something, at most 140 characters.
fn first_line(text: &str) -> String {
    cut(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default(), 140)
}

/// An event as one short line: a comment's first line, an ask's first question,
/// `q1 → Wait for Monday`, `→ done: shipped`, the title, the first link.
pub fn line(item: &Item, e: &Event) -> String {
    let text = match &e.what {
        What::Created { title, .. } => title.clone(),
        What::Edited { title, description, done_means } => {
            let names = [(title, "title"), (description, "description"), (done_means, "done-means")];
            let names: Vec<&str> = names.iter().filter(|(v, _)| v.is_some()).map(|(_, n)| *n).collect();
            format!("edited {}", names.join(", "))
        }
        What::Status { to, note, reason, .. } => match note.as_ref().or(reason.as_ref()) {
            Some(n) => format!("→ {}: {n}", to.name()),
            None => format!("→ {}", to.name()),
        },
        What::Comment { text } => text.clone(),
        What::Ask { questions, .. } => {
            questions.first().and_then(|q| item.question(q)).map(|q| q.asked.prompt.clone()).unwrap_or_default()
        }
        What::Answer { answers } => match answers.first() {
            Some(a) => {
                let q = item.question(&a.question);
                let picked = a.pick.first().and_then(|&k| q?.asked.options.get((k as usize).checked_sub(1)?));
                let said = picked.map(|o| o.label.clone()).or_else(|| a.text.clone()).unwrap_or_default();
                format!("{} → {said}", a.question)
            }
            None => String::new(),
        },
        What::Link { added, removed } => match (added.first(), removed.first()) {
            (Some(l), _) => l.reference.clone(),
            (None, Some(l)) => format!("removed {}", l.reference),
            _ => String::new(),
        },
    };
    first_line(&text)
}
