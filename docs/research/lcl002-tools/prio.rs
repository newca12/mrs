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

struct Info {
    first: usize,
    weight: u32,
    goal: u32,
    nodes: u32,
    lits: u32,
    depth: u32,
}

fn walk(t: &T, d: u32, nodes: &mut u32, maxd: &mut u32) {
    *maxd = (*maxd).max(d);
    *nodes += 1;
    if let T::A(_, args) = t {
        for a in args {
            walk(a, d + 1, nodes, maxd);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let e = parse_e(&args[1]);
    let gen = fs::read_to_string(&args[2]).unwrap();
    let mut infos: HashMap<String, Info> = HashMap::new();
    for (idx, line) in gen.lines().enumerate() {
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let weight: u32 = parts[0].parse().unwrap_or(0);
        let goal: u32 = parts[1].parse().unwrap_or(0);
        let mut p = P {
            s: parts[3].as_bytes(),
            i: 0,
        };
        let lits = p.clause();
        let key = canonical(&lits);
        if infos.contains_key(&key) {
            continue;
        }
        let mut nodes = 0;
        let mut maxd = 0;
        for (_, t) in &lits {
            walk(t, 1, &mut nodes, &mut maxd);
        }
        infos.insert(
            key,
            Info {
                first: idx,
                weight,
                goal,
                nodes,
                lits: lits.len() as u32,
                depth: maxd,
            },
        );
    }
    println!("distinct generated clauses: {}", infos.len());

    let e_present: Vec<(&str, &str)> = e
        .iter()
        .filter(|c| infos.contains_key(&c.canon))
        .map(|c| (c.name.as_str(), c.canon.as_str()))
        .collect();
    println!(
        "E derivation clauses present in generated set: {} of {}",
        e_present.len(),
        e.len()
    );

    type KeyFn = fn(&Info) -> (u64, u64);
    let prios: Vec<(&str, KeyFn)> = vec![
        ("weight (current)", |i| (i.weight as u64, i.first as u64)),
        ("generation order (FIFO)", |i| (i.first as u64, 0)),
        ("symbol occurrences", |i| (i.nodes as u64, i.first as u64)),
        ("literals, then symbols", |i| {
            (i.lits as u64 * 100_000 + i.nodes as u64, i.first as u64)
        }),
        ("term depth, then symbols", |i| {
            (i.depth as u64 * 100_000 + i.nodes as u64, i.first as u64)
        }),
        ("goal distance, then weight", |i| {
            (i.goal as u64 * 100_000 + i.weight as u64, i.first as u64)
        }),
    ];

    let c23 = e.iter().find(|c| c.name == "c_0_23").map(|c| c.canon.clone());
    for (name, f) in &prios {
        let mut order: Vec<(&String, &Info)> = infos.iter().collect();
        order.sort_by_key(|&(_, i)| f(i));
        let rank: HashMap<&str, usize> = order
            .iter()
            .enumerate()
            .map(|(r, &(k, _))| (k.as_str(), r))
            .collect();
        let mut ranks: Vec<usize> = e_present
            .iter()
            .filter_map(|(_, c)| rank.get(c).copied())
            .collect();
        ranks.sort();
        let within = |n: usize| ranks.iter().filter(|&&r| r < n).count();
        let c23_rank = c23
            .as_deref()
            .and_then(|c| rank.get(c).copied())
            .map(|r| r.to_string())
            .unwrap_or_else(|| "-".into());
        println!(
            "{:<28} best={:<8} median={:<8} chain<1k={:<3} chain<10k={:<3} chain<50k={:<3} c_0_23 rank={}",
            name,
            ranks.first().copied().unwrap_or(0),
            ranks.get(ranks.len() / 2).copied().unwrap_or(0),
            within(1000),
            within(10_000),
            within(50_000),
            c23_rank
        );
    }
}
