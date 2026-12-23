//! A calculation in plain words ("Whole years from From to To"), for someone who reads no formulas.

use super::*;

/// A piece of the sentence. `name`: it is what the author calls a field.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Phrase {
    pub text: String,
    pub name: bool,
}

impl Expression {
    pub(crate) fn in_words(&self) -> Vec<Phrase> {
        // From the text once more: the tree that was kept is the one the library runs.
        let mut c = Checker::new(&self.source, &self.shape);
        c.scan();
        let Some(tree) = c.parse() else {
            return Vec::new();
        };
        let mut s = Sentence {
            c,
            said: Vec::new(),
        };
        if self.result == Sort::YesNo && !is_field(&tree) && (1..9).contains(&rank(&tree)) {
            s.word("whether ");
        }
        s.say(&tree);
        s.word(".");
        if let Some(first) = s.said.first_mut().filter(|p| !p.name) {
            let mut rest = first.text.chars();
            let start = rest.next().map(|c| c.to_uppercase().to_string());
            first.text = start.unwrap_or_default() + rest.as_str();
        }
        s.said
    }
}

/// How firmly a part holds together: one that holds less than what it stands in needs brackets.
fn rank(e: &IdedExpr) -> u8 {
    let Expr::Call(c) = &e.expr else { return 9 };
    match c.func_name.as_str() {
        operators::CONDITIONAL => 0,
        operators::LOGICAL_OR => 1,
        operators::LOGICAL_AND | "exists" | "all" => 2,
        operators::LOGICAL_NOT => 3,
        operators::EQUALS
        | operators::NOT_EQUALS
        | operators::LESS
        | operators::LESS_EQUALS
        | operators::GREATER
        | operators::GREATER_EQUALS
        | "has" => 4,
        operators::ADD | operators::SUBSTRACT => 5,
        operators::MULTIPLY | operators::DIVIDE => 6,
        _ => 9,
    }
}

struct Sentence<'a> {
    c: Checker<'a>,
    said: Vec<Phrase>,
}

impl Sentence<'_> {
    fn put(&mut self, text: &str, name: bool) {
        match self.said.last_mut() {
            Some(last) if last.name == name => last.text += text,
            _ => self.said.push(Phrase {
                text: text.into(),
                name,
            }),
        }
    }

    fn word(&mut self, text: &str) {
        self.put(text, false);
    }

    fn sort(&mut self, e: &IdedExpr) -> Option<Sort> {
        Some(self.c.walk(e)?.sort)
    }

    /// In brackets if it holds together less than `least`.
    fn part(&mut self, e: &IdedExpr, least: u8, say: fn(&mut Self, &IdedExpr)) {
        let brackets = rank(e) < least;
        if brackets {
            self.word("(");
        }
        say(self, e);
        if brackets {
            self.word(")");
        }
    }

    fn say(&mut self, e: &IdedExpr) {
        let c = match &e.expr {
            Expr::Literal(LiteralValue::String(s)) => {
                return match s.inner() {
                    "" => self.word("nothing"),
                    " " => self.word("a space"),
                    text => self.word(&format!("“{text}”")),
                };
            }
            Expr::Literal(LiteralValue::Double(n)) => return self.word(&n.inner().to_string()),
            Expr::Literal(LiteralValue::Int(n)) => return self.word(&n.inner().to_string()),
            Expr::Literal(LiteralValue::Boolean(b)) => {
                return self.word(if *b.inner() { "yes" } else { "no" });
            }
            Expr::Call(c) if !is_field(e) => c,
            _ => return self.field(e),
        };
        match (c.func_name.as_str(), c.args.as_slice()) {
            (operators::CONDITIONAL, [condition, one, other]) => {
                self.word("if ");
                self.part(condition, 1, Self::so);
                self.word(", then ");
                self.part(one, 1, Self::say);
                self.word("; otherwise ");
                self.say(other);
            }
            (operators::ADD, _) if self.sort(e) == Some(Sort::Text) => {
                let mut parts = Vec::new();
                joined(e, &mut parts);
                let last = parts.len() - 1;
                for (i, part) in parts.into_iter().enumerate() {
                    self.word(match i {
                        0 => "",
                        _ if i == last => " and ",
                        _ => ", ",
                    });
                    self.part(part, 1, Self::say);
                }
            }
            (
                sign @ (operators::ADD
                | operators::SUBSTRACT
                | operators::MULTIPLY
                | operators::DIVIDE),
                [a, b],
            ) => {
                let own = rank(e);
                self.part(a, own, Self::say);
                self.word(match sign {
                    operators::ADD => " plus ",
                    operators::SUBSTRACT => " minus ",
                    operators::MULTIPLY => " times ",
                    _ => " divided by ",
                });
                self.part(b, own + 1, Self::say);
            }
            (operators::NEGATE, [a]) => {
                self.word("minus ");
                self.part(a, 9, Self::say);
            }
            ("count", [list]) => {
                self.word("the number of ");
                self.say(list);
            }
            ("sum", [list]) => {
                self.word("the sum of ");
                self.say(list);
            }
            (word @ ("years" | "days"), [a, b]) => {
                self.word(match word {
                    "years" => "whole years from ",
                    _ => "days from ",
                });
                self.part(a, 1, Self::say);
                self.word(" to ");
                self.part(b, 1, Self::say);
            }
            ("year", [date]) => {
                self.word("the year of ");
                self.part(date, 1, Self::say);
            }
            ("inYear", [year]) => {
                self.word("year ");
                self.part(year, 9, Self::say);
            }
            ("filter", [_, body]) => {
                self.list(c);
                self.word(" where ");
                self.with_loop(c, |s| s.part(body, 2, Self::so));
            }
            ("map", [_, body]) => {
                self.with_loop(c, |s| s.say(body));
                self.word(" of all ");
                self.list(c);
            }
            _ => self.so(e),
        }
    }

    fn list(&mut self, c: &CallExpr) {
        if let Some(list) = &c.target {
            self.say(list);
        }
    }

    /// Says something in which the loop's name is known.
    fn with_loop(&mut self, c: &CallExpr, say: impl FnOnce(&mut Self)) {
        let (Some(list), Some(Expr::Ident(name))) = (&c.target, c.args.first().map(|x| &x.expr))
        else {
            return;
        };
        let Some(node) = self.c.walk(list) else {
            return;
        };
        let Sort::List(of) = node.sort else { return };
        self.c.loops.push(Loop {
            name: name.clone(),
            sort: *of,
            path: node.path,
            label: node.label,
        });
        say(self);
        self.c.loops.pop();
    }

    /// `entry.house.words`: "the Words of House".
    fn field(&mut self, e: &IdedExpr) {
        let (of, key) = match &e.expr {
            Expr::Select(s) => (&*s.operand, s.field.as_str()),
            Expr::Call(c) => match c.args.as_slice() {
                [of, key] => (of, literal(key).unwrap_or_default()),
                _ => return,
            },
            _ => return,
        };
        let Some(Sort::Entry(shape)) = self.sort(of) else {
            return;
        };
        let label = shape.names.get(key).map_or("", |(label, _)| label);
        if matches!(of.expr, Expr::Ident(_)) {
            return self.put(label, true);
        }
        match (is_date_field(&shape), key) {
            (true, "from") => self.word("the start"),
            (true, _) => self.word("the end"),
            _ => {
                self.word("the ");
                self.put(label, true);
            }
        }
        self.word(" of ");
        self.field(of);
    }

    fn so(&mut self, e: &IdedExpr) {
        self.claim(e, true);
    }

    /// A yes or no as something that is so, or (`yes` is false) isn't.
    fn claim(&mut self, e: &IdedExpr, yes: bool) {
        if is_field(e) {
            self.field(e);
            return self.word(if yes { " is yes" } else { " is no" });
        }
        let Expr::Call(c) = &e.expr else {
            return self.say(e);
        };
        match (c.func_name.as_str(), c.args.as_slice()) {
            (operators::LOGICAL_NOT, [a]) => self.claim(a, !yes),
            ("has", [field]) => {
                self.field(field);
                self.word(match yes {
                    true => " is filled in",
                    false => " isn't filled in",
                });
            }
            _ if !yes => {
                self.word("it isn't true that ");
                self.part(e, 3, Self::so);
            }
            (operators::CONDITIONAL, _) => self.say(e),
            (sign @ (operators::LOGICAL_AND | operators::LOGICAL_OR), [a, b]) => {
                let own = rank(e);
                self.part(a, own, Self::so);
                self.word(match sign {
                    operators::LOGICAL_AND => " and ",
                    _ => " or ",
                });
                self.part(b, own, Self::so);
            }
            (word @ ("exists" | "all"), [_, body]) => {
                self.word(match word {
                    "all" => "for all ",
                    _ => "for at least one of ",
                });
                self.list(c);
                self.word(", ");
                self.with_loop(c, |s| s.part(body, 2, Self::so));
            }
            (sign, [a, b]) => self.compared(sign, a, b),
            _ => {}
        }
    }

    fn compared(&mut self, sign: &str, a: &IdedExpr, b: &IdedExpr) {
        let (one, other) = (self.sort(a), self.sort(b));
        self.side(a, &other);
        self.word(match (sign, one == Some(Sort::Date)) {
            (operators::EQUALS, _) => " is ",
            (operators::NOT_EQUALS, _) => " is not ",
            (operators::LESS, true) => " is before ",
            (operators::LESS_EQUALS, true) => " is not after ",
            (operators::GREATER, true) => " is after ",
            (operators::GREATER_EQUALS, true) => " is not before ",
            (operators::LESS, _) => " is less than ",
            (operators::LESS_EQUALS, _) => " is at most ",
            (operators::GREATER, _) => " is more than ",
            _ => " is at least ",
        });
        self.side(b, &one);
    }

    /// One side of a comparison; an option of the other side by its label.
    fn side(&mut self, e: &IdedExpr, other: &Option<Sort>) {
        if let (Some(Sort::Choice(options)), Some(key)) = (other, literal(e))
            && let Some(option) = options.iter().find(|o| o.key == key)
        {
            return self.word(&option.label);
        }
        self.part(e, 5, Self::say);
    }
}

/// The parts of `a + b + c`.
fn joined<'e>(e: &'e IdedExpr, parts: &mut Vec<&'e IdedExpr>) {
    match &e.expr {
        Expr::Call(c) if c.func_name == operators::ADD => {
            c.args.iter().for_each(|a| joined(a, parts));
        }
        _ => parts.push(e),
    }
}
