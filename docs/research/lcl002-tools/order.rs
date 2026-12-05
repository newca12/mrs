// Ad-hoc chain coverage: which of E's proof clauses appear (up to variable
// renaming and literal order) in an MRS run's queue dump, and where the chain
// first breaks. Analysis tool only; not part of the repository.
use std::collections::{HashMap, HashSet};
use std::fs;

#[derive(Clone, Debug)]
enum T {
    V(String),
    A(String, Vec<T>),
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn ident(&mut self) -> String {
        self.ws();
        let start = self.i;
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_alphanumeric()
                || self.s[self.i] == b'_'
                || self.s[self.i] == b'$')
        {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[start..self.i]).into_owned()
    }
    fn term(&mut self) -> T {
        let name = self.ident();
        if self.peek() == Some(b'(') {
            self.i += 1;
            let mut args = Vec::new();
            loop {
                args.push(self.term());
                match self.peek() {
                    Some(b',') => self.i += 1,
                    Some(b')') => {
                        self.i += 1;
                        break;
                    }
                    _ => break,
                }
            }
            T::A(name, args)
        } else if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            T::V(name)
        } else {
            T::A(name, Vec::new())
        }
    }
    fn literal(&mut self) -> (bool, T) {
        let mut pos = true;
        if self.peek() == Some(b'~') {
            pos = false;
            self.i += 1;
        }
        (pos, self.term())
    }
    fn clause(&mut self) -> Vec<(bool, T)> {
        let mut lits = Vec::new();
        if self.peek().is_none() {
            return lits;
        }
        loop {
            lits.push(self.literal());
            if self.peek() == Some(b'|') {
                self.i += 1;
            } else {
                break;
            }
        }
        lits
    }
}

fn shape(t: &T) -> String {
    match t {
        T::V(_) => "_".into(),
        T::A(n, args) if args.is_empty() => n.clone(),
        T::A(n, args) => format!(
            "{n}({})",
            args.iter().map(shape).collect::<Vec<_>>().join(",")
        ),
    }
}

fn full(t: &T, map: &mut HashMap<String, usize>) -> String {
    match t {
        T::V(v) => {
            let next = map.len();
            let id = *map.entry(v.clone()).or_insert(next);
            format!("V{id}")
        }
        T::A(n, args) if args.is_empty() => n.clone(),
        T::A(n, args) => format!(
            "{n}({})",
            args.iter()
                .map(|a| full(a, map))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn canonical(lits: &[(bool, T)]) -> String {
    let mut sorted: Vec<&(bool, T)> = lits.iter().collect();
    sorted.sort_by_key(|(p, t)| format!("{}{}", if *p { "" } else { "~" }, shape(t)));
    let mut map = HashMap::new();
    sorted
        .iter()
        .map(|(p, t)| format!("{}{}", if *p { "" } else { "~" }, full(t, &mut map)))
        .collect::<Vec<_>>()
        .join("|")
}

fn parse_clause(text: &str) -> String {
    let mut p = P {
        s: text.as_bytes(),
        i: 0,
    };
    canonical(&p.clause())
}

/// Balanced parenthesised group starting at the first '(' of `s`.
fn group(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let start = s.find('(')?;
    let mut depth = 0i32;
    for (k, &b) in bytes.iter().enumerate().skip(start) {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[start + 1..k], &s[k + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

struct EClause {
    name: String,
    canon: String,
    parents: Vec<String>,
}

fn parse_e(path: &str) -> Vec<EClause> {
    let mut out = Vec::new();
    for line in fs::read_to_string(path).unwrap().lines() {
        let Some(rest) = line.strip_prefix("cnf(") else {
            continue;
        };
        let Some((name, rest)) = rest.split_once(',') else {
            continue;
        };
        let Some((_role, rest)) = rest.split_once(',') else {
            continue;
        };
        let Some((body, tail)) = group(rest) else {
            continue;
        };
        let name = name.trim().to_string();
        if !name.starts_with("c_0_") {
            continue;
        }
        let parents = {
            let mut v = Vec::new();
            let mut s = tail;
            while let Some(pos) = s.find("c_0_") {
                let after = &s[pos..];
                let end = after[4..]
                    .find(|c: char| !c.is_ascii_digit())
                    .map(|e| e + 4)
                    .unwrap_or(after.len());
                let token = after[..end].to_string();
                if token != name && !v.contains(&token) {
                    v.push(token);
                }
                s = &after[end..];
            }
            v
        };
        out.push(EClause {
            name,
            canon: parse_clause(body),
            parents,
        });
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let e = parse_e(&args[1]);
    let names = ["c_0_4", "c_0_5", "c_0_6", "c_0_12", "c_0_16", "c_0_18", "c_0_22", "c_0_23", "c_0_26"];
    let canon_of: HashMap<&str, String> = e.iter().map(|c| (c.name.as_str(), c.canon.clone())).collect();
    for path in &args[2..] {
        println!("== {path}");
        let mut first_gen: HashMap<String, usize> = HashMap::new();
        let mut first_given: HashMap<String, usize> = HashMap::new();
        let mut given_count = 0usize;
        for (i, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
            let text = line.rsplit_once('\t').map(|(_, t)| t).unwrap_or(line);
            let key = parse_clause(text);
            first_gen.entry(key.clone()).or_insert(i);
            given_count = i + 1;
            first_given.entry(key).or_insert(i);
        }
        let _ = given_count;
        for n in names {
            let c = &canon_of[n];
            let g = first_gen.get(c).map(|x| x.to_string()).unwrap_or("-".into());
            let s = first_given.get(c).map(|x| x.to_string()).unwrap_or("-".into());
            println!("  {n:<8} first line in file: {s:<7} (any line of file; given-file index or generated-file index)  parents={:?}", e.iter().find(|x| x.name == n).map(|x| x.parents.clone()).unwrap_or_default());
            let _ = g;
        }
    }
}
