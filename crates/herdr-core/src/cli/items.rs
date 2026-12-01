//! `hc item …`: an agent's work cards for the owner (see ITEMS.md).

use super::*;
use crate::items::types::*;
use crate::items::{Answer, Asked, Choice};
use std::path::{Path, PathBuf};

const NOTES_ASK: &str = "Notes:
  Ask the owner here, never as text on screen or by mail: each --option and --recommended
  belongs to the --ask before it. The answer comes back as mail (<hc mail=... item=...>):
  read it with hc item show, act, then hc mail ack it.";
const NOTES_SET: &str = "Notes:
  waiting needs --note (what it waits for), cancelled needs --reason, needs-you needs --comment
  or an open question. A closed item reopens with --status planned or in-progress.
  Pass --expected-version (the version you read) to write only if nothing changed meanwhile.";

#[derive(Subcommand)]
pub(super) enum ItemCmd {
    /// Add an item for work the owner should see (the owner: only for a bot, --bot ID).
    Add(ItemAddParams),
    /// Items: yours (the owner's: all), needs-you first; --everyone, --agent t7|bot:cto, --all.
    Ls(ItemListParams),
    /// One item with its feed, its questions and the state of each mail it sent.
    Show(ItemShowParams),
    /// Change your item: fields, status, a comment with it; reopen a closed one.
    #[command(after_help = NOTES_SET)]
    Set(ItemSetParams),
    /// Comment on an item (the owner's comment goes to its agent as mail).
    Comment(ItemCommentParams),
    /// Ask the owner: --ask Q --option A --option "B | why" --recommended 2, repeatable.
    #[command(after_help = NOTES_ASK)]
    Ask(ItemAskParams),
    /// The owner answers: --question q1 --pick 2, or --text "...", repeatable.
    Answer(ItemAnswerParams),
    /// Link a URL or a line of text (PR #7, a path) to your item; --remove takes it off.
    Link(ItemLinkParams),
    /// Close an item as done, with an optional --note.
    Done(ItemDoneParams),
    /// Close an item as cancelled, with a --reason.
    Cancel(ItemCancelParams),
}

/// A `-file` twin: the file, or `-` for what is piped in.
fn read(path: &Path, max: usize) -> Result<String, RpcError> {
    let bytes = if path == Path::new("-") {
        super::file::piped(max)?
    } else {
        std::fs::read(path).map_err(|e| {
            RpcError::new("usage", format!("cannot read {}: {e}", path.display()), "give a file you can read, or -")
        })?
    };
    if bytes.len() > max {
        return Err(RpcError::invalid_params(format!("{} is over {max} bytes", path.display())));
    }
    Ok(String::from_utf8_lossy(&bytes).trim_end_matches('\n').to_string())
}

fn twin(value: &mut Option<String>, file: &Option<PathBuf>, max: usize) -> Result<(), RpcError> {
    if let Some(path) = file {
        *value = Some(read(path, max)?);
    }
    Ok(())
}

/// The matches of this very command line, for which flag came after which.
fn matches(name: &str) -> Option<clap::ArgMatches> {
    use clap::CommandFactory;
    let m = Cli::command().try_get_matches_from(std::env::args_os()).ok()?;
    m.subcommand_matches("item")?.subcommand_matches(name).cloned()
}

/// For each value of `arg`, the group (by `starts`) it follows: the last one before it.
fn groups(m: Option<&clap::ArgMatches>, starts: &str, arg: &str, n: usize, flag: &str) -> Result<Vec<usize>, RpcError> {
    let at = |a: &str| -> Vec<usize> { m.and_then(|m| m.indices_of(a)).map(Iterator::collect).unwrap_or_default() };
    let (starts, at) = (at(starts), at(arg));
    let mut out = Vec::new();
    for i in at.into_iter().take(n) {
        let group = starts.iter().rposition(|&s| s < i);
        out.push(group.ok_or_else(|| RpcError::new("usage", format!("{flag} before any group"), "see --help"))?);
    }
    // Not from the command line (no matches): all in the first group.
    out.resize(n, 0);
    Ok(out)
}

fn ask(p: &mut ItemAskParams) -> Result<(), RpcError> {
    twin(&mut p.context, &p.context_file, crate::mail::MAX_TEXT)?;
    let m = matches("ask");
    p.questions = p.ask.iter().map(|q| Asked { prompt: q.clone(), options: Vec::new(), recommended: None }).collect();
    for (o, g) in p.option.iter().zip(groups(m.as_ref(), "ask", "option", p.option.len(), "--option")?) {
        let (label, detail) = match o.split_once('|') {
            Some((l, d)) => (l.trim(), Some(d.trim()).filter(|d| !d.is_empty())),
            None => (o.trim(), None),
        };
        p.questions[g].options.push(Choice { label: label.into(), detail: detail.map(String::from) });
    }
    for (r, g) in
        p.recommended.iter().zip(groups(m.as_ref(), "ask", "recommended", p.recommended.len(), "--recommended")?)
    {
        if p.questions[g].recommended.replace(*r).is_some() {
            return Err(RpcError::new("usage", "one --recommended per --ask", "see --help"));
        }
    }
    Ok(())
}

fn answer(p: &mut ItemAnswerParams) -> Result<(), RpcError> {
    let m = matches("answer");
    p.answers = p.question.iter().map(|q| Answer { question: q.clone(), pick: Vec::new(), text: None }).collect();
    for (k, g) in p.pick.iter().zip(groups(m.as_ref(), "question", "pick", p.pick.len(), "--pick")?) {
        p.answers[g].pick.push(*k);
    }
    let mut texts: Vec<(String, usize)> = Vec::new();
    texts.extend(p.text.iter().cloned().zip(groups(m.as_ref(), "question", "text", p.text.len(), "--text")?));
    for (f, g) in p.text_file.iter().zip(groups(m.as_ref(), "question", "text_file", p.text_file.len(), "--text-file")?)
    {
        texts.push((read(f, crate::mail::MAX_TEXT)?, g));
    }
    for (t, g) in texts {
        if p.answers[g].text.replace(t).is_some() {
            return Err(RpcError::new("usage", "one --text (or --text-file) per --question", "see --help"));
        }
    }
    Ok(())
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// `i12 needs-you  t7 release  v4  Release 1.4  · ask: Merge without the review?`
fn summary(i: &Value) -> String {
    let e = &i["last_event"];
    format!(
        "{} {:<11} {}  v{}  {}  · {}: {}",
        s(&i["id"]),
        s(&i["status"]),
        s(&i["agent"]["name"]),
        i["version"],
        s(&i["title"]),
        s(&e["kind"]),
        s(&e["text"])
    )
}

fn options(q: &Value) -> String {
    let mut out = String::new();
    for (n, o) in q["options"].as_array().into_iter().flatten().enumerate() {
        let rec = if q["recommended"] == n + 1 { " (recommended)" } else { "" };
        out.push_str(&format!(" [{}] {}{rec}", n + 1, s(&o["label"])));
    }
    out
}

/// One event as a line of the feed; a comment's text follows whole, indented.
fn event(item: &Value, e: &Value) -> String {
    let d = &e["data"];
    let question = |id: &str| item["questions"].as_array().into_iter().flatten().find(|q| q["id"] == id).cloned();
    let what = match s(&e["kind"]) {
        "created" => format!("created ({})", s(&d["status"])),
        "comment" => {
            format!("comment:\n{}", s(&d["text"]).lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n"))
        }
        "ask" => {
            let asked: Vec<String> = d["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|q| question(s(q)))
                .map(|q| format!("{}: {}{}", s(&q["id"]), s(&q["prompt"]), options(&q)))
                .collect();
            format!("ask {}", asked.join("; "))
        }
        "answer" => {
            let said: Vec<String> = d["answers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| {
                    let q = question(s(&a["question"]));
                    let label = a["pick"][0].as_u64().and_then(|k| {
                        let o = q.as_ref()?["options"].get(k as usize - 1)?.clone();
                        Some(format!("{k}. {}", s(&o["label"])))
                    });
                    let text = a["text"].as_str().map(|t| format!("\"{t}\""));
                    let said: Vec<String> = label.into_iter().chain(text).collect();
                    format!("{} → {}", s(&a["question"]), said.join(" — "))
                })
                .collect();
            format!("answer {}", said.join("; "))
        }
        "status" => {
            let why = d["note"].as_str().or(d["reason"].as_str()).map(|n| format!(": {n}")).unwrap_or_default();
            format!("status {} → {}{why}", s(&d["from"]), s(&d["to"]))
        }
        "link" => {
            let refs =
                |k: &str| d[k].as_array().into_iter().flatten().map(|l| s(&l["ref"]).to_string()).collect::<Vec<_>>();
            let (added, removed) = (refs("added"), refs("removed"));
            let mut out = Vec::new();
            if !added.is_empty() {
                out.push(format!("link {}", added.join(", ")));
            }
            if !removed.is_empty() {
                out.push(format!("unlink {}", removed.join(", ")));
            }
            out.join("; ")
        }
        other => other.to_string(),
    };
    let mail = match e["mail"]["state"].as_str() {
        Some(state) => format!("        mail {} {state}", e["mail"]["id"].as_str().unwrap_or("-")),
        None => String::new(),
    };
    let (head, rest) = what.split_once('\n').map_or((what.as_str(), None), |(h, r)| (h, Some(r)));
    let line = format!("{:<4} {:<6} {head}{mail}", s(&e["id"]), s(&e["by"]));
    match rest {
        Some(rest) => format!("{line}\n{rest}"),
        None => line,
    }
}

/// The card: head, done-when, open questions, links, description, then the feed.
fn card(r: &Value) -> String {
    let i = &r["item"];
    let mut lines = vec![format!(
        "{} {} — {}, v{}, agent {}",
        s(&i["id"]),
        s(&i["title"]),
        s(&i["status"]),
        i["version"],
        s(&i["agent"]["name"])
    )];
    if let Some(note) = i["note"].as_str() {
        lines.push(format!("Note: {note}"));
    }
    if let Some(d) = i["done_means"].as_str() {
        lines.push(format!("Done when: {d}"));
    }
    let open: Vec<String> = i["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|q| q["state"] == "open")
        .map(|q| format!("{} {}{}", s(&q["id"]), s(&q["prompt"]), options(q)))
        .collect();
    lines.push(if open.is_empty() {
        "Open questions: none".into()
    } else {
        format!("Open questions: {}", open.join("; "))
    });
    let links: Vec<String> = i["links"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| if l["kind"] == "url" { s(&l["ref"]).to_string() } else { format!("\"{}\"", s(&l["ref"])) })
        .collect();
    if !links.is_empty() {
        lines.push(format!("Links: {}", links.join(", ")));
    }
    if let Some(d) = i["description"].as_str() {
        lines.push(String::new());
        lines.push(d.to_string());
    }
    lines.push(String::new());
    lines.extend(r["events"].as_array().into_iter().flatten().map(|e| event(i, e)));
    lines.join("\n")
}

/// After a write: where the item stands, and its mail if it sent one.
fn wrote(r: &Value) -> String {
    let i = &r["item"];
    let what = if r["events"].as_array().is_some_and(Vec::is_empty) { "unchanged" } else { "now" };
    let mail = match r["mail"]["state"].as_str() {
        Some(state) => format!(", mail {} {state}", r["mail"]["id"].as_str().unwrap_or("-")),
        None => String::new(),
    };
    format!("{} {what} {}, v{}{mail}", s(&i["id"]), s(&i["status"]), i["version"])
}

pub(super) fn item(action: ItemCmd, call: impl Fn(&str, Value) -> Result<Value, RpcError>) -> Result<Out, RpcError> {
    let text = crate::mail::MAX_TEXT;
    Ok(match action {
        ItemCmd::Add(mut p) => {
            p.caller = Some(caller());
            twin(&mut p.description, &p.description_file, crate::items::MAX_DESCRIPTION * 4)?;
            twin(&mut p.done_means, &p.done_means_file, text)?;
            let r = call("item.add", to(&p))?;
            let i = &r["item"];
            let mut human = format!("added {} \"{}\" ({})", s(&i["id"]), s(&i["title"]), s(&i["status"]));
            if let Some(c) = r["conversation"].as_str() {
                human.push_str(&format!(" in {c}"));
            }
            Out { human, json: r }
        }
        ItemCmd::Ls(mut p) => {
            p.caller = Some(caller());
            let r = call("item.list", to(&p))?;
            let lines: Vec<String> = r["items"].as_array().into_iter().flatten().map(summary).collect();
            let human = if lines.is_empty() { "no items".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        ItemCmd::Show(p) => {
            let r = call("item.show", to(&p))?;
            Out { human: card(&r), json: r }
        }
        ItemCmd::Set(mut p) => {
            p.caller = Some(caller());
            twin(&mut p.description, &p.description_file, crate::items::MAX_DESCRIPTION * 4)?;
            twin(&mut p.done_means, &p.done_means_file, text)?;
            twin(&mut p.note, &p.note_file, text)?;
            twin(&mut p.reason, &p.reason_file, text)?;
            twin(&mut p.comment, &p.comment_file, text)?;
            let r = call("item.set", to(&p))?;
            Out { human: wrote(&r), json: r }
        }
        ItemCmd::Comment(mut p) => {
            p.caller = Some(caller());
            if let Some(f) = &p.text_file {
                p.text = read(f, text)?;
            }
            let r = call("item.comment", to(&p))?;
            Out { human: wrote(&r), json: r }
        }
        ItemCmd::Ask(mut p) => {
            p.caller = Some(caller());
            ask(&mut p)?;
            let r = call("item.ask", to(&p))?;
            let asked: Vec<&str> = r["questions"].as_array().into_iter().flatten().map(s).collect();
            Out { human: format!("asked {}: {}", asked.join(", "), wrote(&r)), json: r }
        }
        ItemCmd::Answer(mut p) => {
            p.caller = Some(caller());
            answer(&mut p)?;
            let r = call("item.answer", to(&p))?;
            let how = if r["duplicate"] == true { "already answered, nothing new written:" } else { "answered:" };
            Out { human: format!("{how} {}", wrote(&r)), json: r }
        }
        ItemCmd::Link(mut p) => {
            p.caller = Some(caller());
            let r = call("item.link", to(&p))?;
            Out { human: wrote(&r), json: r }
        }
        ItemCmd::Done(mut p) => {
            p.caller = Some(caller());
            twin(&mut p.note, &p.note_file, text)?;
            let r = call("item.done", to(&p))?;
            Out { human: wrote(&r), json: r }
        }
        ItemCmd::Cancel(mut p) => {
            p.caller = Some(caller());
            if let Some(f) = &p.reason_file {
                p.reason = read(f, text)?;
            }
            let r = call("item.cancel", to(&p))?;
            Out { human: wrote(&r), json: r }
        }
    })
}
