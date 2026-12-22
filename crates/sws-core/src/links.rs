//! Entity links in Markdown text (#20, ADR-0009): `[label](swu://entity/<id>)`.

use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

/// The entity a link address points at; a query such as `?embed=card` is not part of the id.
fn entity_id(url: &str) -> Option<&str> {
    let id = url
        .strip_prefix("swu://entity/")?
        .split(['?', '#'])
        .next()?;
    (!id.is_empty()).then_some(id)
}

fn parser(body: &str) -> Parser<'_> {
    let gfm = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    Parser::new_ext(body, gfm)
}

/// The distinct entities the text links to, in order. Links inside code are not links.
pub(crate) fn targets(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for event in parser(body) {
        if let Event::Start(Tag::Link { dest_url, .. }) = event
            && let Some(id) = entity_id(&dest_url)
            && !out.iter().any(|o| o == id)
        {
            out.push(id.to_string());
        }
    }
    out
}

/// A link whose label is one run of plain text.
struct Label {
    id: String,
    text: String,
    range: Range<usize>,
    plain: bool,
}

/// Rewrites link labels: `rename(id, label)` gives the new label, or `None` to keep it. Everything else in
/// the text keeps its bytes. Returns `None` when nothing changed.
pub(crate) fn relabel(body: &str, rename: impl Fn(&str, &str) -> Option<String>) -> Option<String> {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut open: Option<Label> = None;
    // Whether formatting closed or opened since the label's last text.
    let mut broken = false;
    for (event, range) in parser(body).into_offset_iter() {
        match (event, &mut open) {
            (
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }),
                _,
            ) => {
                broken = false;
                // `[Name]` and `[Name][]` find their address by the label itself, so it must not change.
                open = matches!(link_type, LinkType::Inline | LinkType::Reference)
                    .then(|| entity_id(&dest_url))
                    .flatten()
                    .map(|id| Label {
                        id: id.into(),
                        text: String::new(),
                        range: 0..0,
                        plain: true,
                    });
            }
            (Event::End(TagEnd::Link), _) => {
                if let Some(l) = open.take()
                    && l.plain
                    && !l.text.is_empty()
                    && let Some(new) = rename(&l.id, &l.text)
                {
                    edits.push((l.range, escape(&new)));
                }
            }
            (Event::Text(t), Some(l)) => {
                if l.text.is_empty() {
                    // An escaped first character is reported without its backslash.
                    let escaped = body[..range.start].ends_with('\\');
                    l.range = range.start - usize::from(escaped)..range.end;
                } else if broken {
                    l.plain = false;
                }
                l.range.end = range.end;
                l.text.push_str(&t);
                broken = false;
            }
            (Event::SoftBreak, Some(l)) => l.text.push(' '),
            (Event::Start(Tag::Image { .. }), Some(l)) => l.plain = false,
            (Event::Start(_) | Event::End(_), Some(_)) => broken = true,
            (_, Some(l)) => l.plain = false,
            _ => {}
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut out = body.to_string();
    for (range, new) in edits.into_iter().rev() {
        out.replace_range(range, &new);
    }
    // A new name can, in contrived text, change how its surroundings read; then the text stays as it was.
    let addresses = |text: &str| -> Vec<String> {
        parser(text)
            .filter_map(|e| match e {
                Event::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
                _ => None,
            })
            .collect()
    };
    (addresses(&out) == addresses(body)).then_some(out)
}

/// A name as link text: characters Markdown would read as formatting are escaped.
fn escape(name: &str) -> String {
    let mut out = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied().unwrap_or(' ');
        let special = match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '~' | '|' => true,
            // Only where they would start a tag or an entity such as `&amp;`.
            '<' => next.is_alphabetic() || matches!(next, '/' | '!' | '?'),
            '&' => next.is_alphanumeric() || next == '#',
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_new(body: &str) -> Option<String> {
        relabel(body, |id, label| {
            (id == "x" && label == "Old N").then(|| "New".to_string())
        })
    }

    #[test]
    fn finds_entity_links_but_not_code_images_or_other_addresses() {
        let body = "[a](swu://entity/1) [b](swu://entity/2?embed=card) [c][d] `[n](swu://entity/no)` \
                    ![i](swu://entity/no) [w](https://e.x) [s](swu://scenario/no/event/1) [a](swu://entity/1)\n\n\
                    | t |\n| --- |\n| [e](swu://entity/4) |\n\n    [n](swu://entity/no)\n\n[d]: swu://entity/3\n";
        assert_eq!(targets(body), ["1", "2", "3", "4"]);
    }

    #[test]
    fn relabels_only_matching_plain_labels() {
        for (body, want) in [
            ("[Old N](swu://entity/x)", Some("[New](swu://entity/x)")),
            (
                "é [**Old N**](swu://entity/x \"t\")",
                Some("é [**New**](swu://entity/x \"t\")"),
            ),
            ("[Old\nN](swu://entity/x)", Some("[New](swu://entity/x)")),
            (r"[\Old N](swu://entity/x)", None),
            (
                "[Old N][r]\n\n[r]: swu://entity/x",
                Some("[New][r]\n\n[r]: swu://entity/x"),
            ),
            // The label is the definition's key: changing it would break the link.
            ("[Old N]\n\n[Old N]: swu://entity/x", None),
            ("[Old N][]\n\n[Old N]: swu://entity/x", None),
            // Half bold: replacing the run would leave stray asterisks.
            ("[Old **N**](swu://entity/x)", None),
            ("[Old N](swu://entity/y) `[Old N](swu://entity/x)`", None),
            ("[Old `N`](swu://entity/x)", None),
            ("[![Old N](i.png)](swu://entity/x)", None),
            // With no space left, the outer text would turn into a link of its own.
            ("[Old N]([Old N](swu://entity/x)<b>)", None),
        ] {
            assert_eq!(to_new(body).as_deref(), want, "{body}");
        }
    }

    #[test]
    fn an_escaped_name_reads_back_as_itself() {
        for name in [
            r"a\b",
            "[x]",
            "*b* _c_ `d` ~~e~~",
            "f|g",
            "<i>h</i>",
            "&amp; Salt & Sea",
            "3 < 4",
            "é",
        ] {
            let body = format!("[{}](swu://entity/x)", escape(name));
            let seen = std::cell::RefCell::new(String::new());
            relabel(&body, |_, label| {
                *seen.borrow_mut() = label.to_string();
                None
            });
            assert_eq!(*seen.borrow(), name, "{body}");
        }
        assert_eq!(escape("Salt & Sea"), "Salt & Sea");
    }
}
