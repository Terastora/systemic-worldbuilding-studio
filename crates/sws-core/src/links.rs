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

pub(crate) fn parser(body: &str) -> Parser<'_> {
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
    (addresses(&out) == addresses(body)).then_some(out)
}

fn addresses(text: &str) -> Vec<String> {
    let links = parser(text).filter_map(|e| match e {
        Event::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
        _ => None,
    });
    links.collect()
}

/// Puts `line(checksum, caption)` in the place of each stored picture, `![caption](swu://asset/<sha256> …)`.
pub(crate) fn without_pictures(body: &str, line: impl Fn(&str, &str) -> String) -> String {
    let mut edits: Vec<(Range<usize>, String)> = vec![];
    let mut open: Option<(String, Range<usize>, String)> = None;
    for (event, range) in parser(body).into_offset_iter() {
        match (event, &mut open) {
            (Event::Start(Tag::Image { dest_url, .. }), None) => {
                let sha = dest_url.strip_prefix("swu://asset/");
                open = sha.map(|sha| (sha.to_string(), range, String::new()));
            }
            (Event::End(TagEnd::Image), Some((_, all, _))) if range == *all => {
                if let Some((sha, all, caption)) = open.take() {
                    edits.push((all, line(&sha, &caption)));
                }
            }
            (Event::Text(t) | Event::Code(t), Some((.., caption))) => caption.push_str(&t),
            (Event::SoftBreak | Event::HardBreak, Some((.., caption))) => caption.push(' '),
            _ => {}
        }
    }
    let mut out = body.to_string();
    for (range, new) in edits.into_iter().rev() {
        out.replace_range(range, &new);
    }
    out
}

/// Gives links to entries another address: `to(id)` is the entry's name and that address, or `None` to leave the
/// link as it is. Returns `None` when nothing changed.
pub(crate) fn readdress(
    body: &str,
    to: impl Fn(&str) -> Option<(String, String)>,
) -> Option<String> {
    let new = |url: &str| to(entity_id(url)?);
    // Where `url` is written, after the label.
    let place = |url: &str, within: Range<usize>| -> Option<(Range<usize>, String)> {
        let at = within.start + body.get(within)?.find(url)?;
        let (_, address) = new(url)?;
        let address = match body[..at].ends_with('<') {
            true => address,
            false => format!("<{address}>"),
        };
        Some((at..at + url.len(), address))
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let events = parser(body).into_offset_iter();
    for (label, definition) in events.reference_definitions().iter() {
        let span = &definition.span;
        let after = (span.start + label.len()).min(span.end)..span.end;
        edits.extend(place(&definition.dest, after));
    }
    let mut open: Option<(String, usize)> = None;
    for (event, range) in events {
        match (event, &mut open) {
            (
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }),
                _,
            ) => {
                match link_type {
                    LinkType::Inline => open = Some((dest_url.to_string(), range.start)),
                    LinkType::Autolink => edits.extend(new(&dest_url).map(|(name, address)| {
                        (range, format!("[{}](<{address}>)", escape(&name)))
                    })),
                    _ => {}
                }
            }
            (Event::End(TagEnd::Link), _) => {
                if let Some((url, label_end)) = open.take() {
                    edits.extend(place(&url, label_end..range.end));
                }
            }
            (_, Some((_, label_end))) => *label_end = range.end,
            _ => {}
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = body.to_string();
    for (range, address) in edits.into_iter().rev() {
        out.replace_range(range, &address);
    }
    // As in `relabel`: only if every link still is one, and leads to where it should.
    let wanted = addresses(body)
        .into_iter()
        .map(|url| new(&url).map_or(url, |(_, address)| address));
    (addresses(&out) == wanted.collect::<Vec<_>>()).then_some(out)
}

/// A name as link text: characters Markdown would read as formatting are escaped.
pub(crate) fn escape(name: &str) -> String {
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
    fn readdresses_every_kind_of_link_to_a_known_entry() {
        let to = |id: &str| (id == "x").then(|| ("X *y*".to_string(), "../A b.md".to_string()));
        for (body, want) in [
            ("[a](swu://entity/x)", Some("[a](<../A b.md>)")),
            (
                "é [**a** ![i](p.png)](<swu://entity/x?embed=card> \"swu://entity/x\")",
                Some("é [**a** ![i](p.png)](<../A b.md> \"swu://entity/x\")"),
            ),
            (
                "[swu://entity/x](swu://entity/x)",
                Some("[swu://entity/x](<../A b.md>)"),
            ),
            ("[](swu://entity/x)", Some("[](<../A b.md>)")),
            (
                "[a][r] [r]\n\n[r]: swu://entity/x 't'",
                Some("[a][r] [r]\n\n[r]: <../A b.md> 't'"),
            ),
            ("<swu://entity/x>", Some(r"[X \*y\*](<../A b.md>)")),
            (
                "| t |\n| --- |\n| [e](swu://entity/x) |",
                Some("| t |\n| --- |\n| [e](<../A b.md>) |"),
            ),
            ("[a](swu://entity/y) [b](https://e.x)", None),
            ("`[a](swu://entity/x)`", None),
        ] {
            assert_eq!(readdress(body, to).as_deref(), want, "{body}");
        }
    }

    proptest::proptest! {
        #[test]
        fn readdressing_takes_any_text_and_changes_nothing_but_addresses(
            parts in proptest::collection::vec(0..18usize, 0..14)
        ) {
            let all = ["[", "]", "(", ")", "<", ">", "!", "`", "\\", "\n", "\n\n[é]: ", "[é]", " ", "\"", "| ",
                "é", "swu://entity/x", "[a](swu://entity/x)"];
            let body: String = parts.into_iter().map(|p| all[p]).collect();
            let to = |id: &str| (id == "x").then(|| ("X".to_string(), "a b.md".to_string()));
            if let Some(new) = readdress(&body, to) {
                let kept = addresses(&body).into_iter().zip(addresses(&new));
                proptest::prop_assert!(kept.into_iter().all(|(old, new)| old == new || new == "a b.md"));
            }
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
