//! Split requests before resolving objects. Keep a cabinet's list of
//! features together, distinguish quantities from dimensions, and bind
//! pronouns only to an unambiguous result from the preceding instruction.
use super::*;

pub(in crate::assistant) struct Step {
    pub text: String,
    pub count: usize,
    pub action: Option<Intent>,
    /// An omitted "add" shares a location with the preceding item.
    pub continued: bool,
}

pub(in crate::assistant) fn instructions(prompt: &str) -> Result<Vec<Step>> {
    let mut clauses: Vec<Step> = Vec::new();
    let mut start = 0;
    let mut total = 0;
    for (pos, c) in prompt
        .char_indices()
        .chain(std::iter::once((prompt.len(), '\n')))
    {
        if !(matches!(c, ';' | '\n' | '!' | '?')
            || c == '.' && prompt[pos + 1..].starts_with(char::is_whitespace))
        {
            continue;
        }
        let text = local::request(&prompt[start..pos]);
        start = pos + 1;
        let mut last_add = false;
        for clause in text.split(" and ").flat_map(|s| s.split(" then ")) {
            let clause = clause.trim().trim_start_matches("then ");
            if clause.is_empty() || clause == "and" {
                continue;
            }
            if last_add
                && storage_design::continuation(clause)
                && let Some(previous) = clauses.last_mut()
            {
                previous.text.push(' ');
                previous.text.push_str(clause);
                continue;
            }
            let mut action = intent(&clause.split_whitespace().collect::<Vec<_>>()).ok();
            let continued = action.is_none() && last_add;
            let mut text = clause.to_owned();
            if continued {
                text.insert_str(0, "add ");
                action = Some(Intent::Add);
            }
            last_add = action == Some(Intent::Add);
            let count = if last_add { copies(&mut text)? } else { 1 };
            total += count;
            if total > 512 {
                return Err("Propose up to 512 edits at a time.".into());
            }
            clauses.push(Step {
                text,
                count,
                action,
                continued,
            });
        }
    }
    if clauses.is_empty() {
        return Err("Use an action such as add, move, rotate, paint or furnish.".into());
    }
    Ok(clauses)
}

fn copies(text: &mut String) -> Result<usize> {
    let mut words = text.split_whitespace().collect::<Vec<_>>();
    // Read a quantity immediately after an add verb. "210 x 60 x 220 cm"
    // and "two shelves" later in a request are specifications of one item.
    let Some(verb) = words
        .iter()
        .position(|&w| matches!(w, "add" | "place" | "put" | "insert" | "create"))
    else {
        return Ok(1);
    };
    let index = verb + 1;
    let [number, next, ..] = &words[index..] else {
        return Ok(1);
    };
    if factor(next).is_some() || matches!(*next, "x" | "wide" | "high" | "deep") {
        return Ok(1);
    }
    let count = storage_design::number(number)
        .map(usize::from)
        .or_else(|| number.parse::<usize>().ok());
    let Some(count) = count else { return Ok(1) };
    if !(1..=24).contains(&count) {
        return Err("Add 1 to 24 matching pieces at a time.".into());
    }
    words.remove(index);
    *text = words.join(" ");
    Ok(count)
}

pub(in crate::assistant) fn focus(first: Id, next: Id, edits: &[Command]) -> Option<Id> {
    if next == first.saturating_add(1) {
        return Some(first);
    }
    if first != next || edits.iter().any(|e| matches!(e, Command::Delete { .. })) {
        return None;
    }
    let id = edits.first()?.target()?;
    edits.iter().all(|e| e.target() == Some(id)).then_some(id)
}
