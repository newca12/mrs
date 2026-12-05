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
    let e_path = &args[1];
    let mrs_path = &args[2];

    let mut mrs_set: HashSet<String> = HashSet::new();
    let mut mrs_lines = 0usize;
    for line in fs::read_to_string(mrs_path).unwrap().lines() {
        mrs_lines += 1;
        let text = line.rsplit_once('\t').map(|(_, t)| t).unwrap_or(line);
        mrs_set.insert(parse_clause(text));
    }

    let e = parse_e(e_path);
    let by_name: HashMap<&str, usize> = e
        .iter()
        .enumerate()
        .map(|(i, c)| (c.name.as_str(), i))
        .collect();
    let mut found: Vec<bool> = vec![false; e.len()];
    for i in 0..e.len() {
        let copy_of_present = e[i].parents.len() == 1
            && by_name
                .get(e[i].parents[0].as_str())
                .is_some_and(|&j| e[j].canon == e[i].canon && found[j]);
        found[i] = e[i].parents.is_empty()
            || mrs_set.contains(&e[i].canon)
            || copy_of_present;
    }
    let parents_found = |i: usize| {
        e[i].parents.iter().all(|p| match by_name.get(p.as_str()) {
            Some(&j) => found[j],
            None => true,
        })
    };

    println!("mrs dump lines: {mrs_lines}, distinct canonical clauses: {}", mrs_set.len());
    println!(
        "E derivation clauses (c_0_*): {}, present in MRS dump: {}",
        e.len(),
        found.iter().filter(|&&f| f).count()
    );
    let frontier = (0..e.len()).find(|&i| !found[i] && parents_found(i));
    match frontier {
        Some(i) => println!(
            "first missing clause whose parents were generated (chain break): {} parents {:?}\n  {}",
            e[i].name, e[i].parents, e[i].canon
        ),
        None => println!("no chain break: every clause with generated parents is present"),
    }
    if args.len() > 3 {
        given_report(&e, &args[3]);
    }
    if args.len() > 3 {
        weight_report(&e, mrs_path, &args[3]);
    }
    println!("missing clauses in derivation order (first 25):");
    let mut shown = 0;
    for i in 0..e.len() {
        if !found[i] {
            println!(
                "  {:<10} parents_found={:<5} {}",
                e[i].name,
                parents_found(i),
                e[i].canon
            );
            shown += 1;
            if shown == 25 {
                break;
            }
        }
    }
}

// Given-clause dump check: for each E clause, whether it was ever selected.
#[allow(dead_code)]
pub fn given_report(e: &[EClause], given_path: &str) {
    let mut given: HashSet<String> = HashSet::new();
    for line in fs::read_to_string(given_path).unwrap().lines() {
        let text = line.rsplit_once('\t').map(|(_, t)| t).unwrap_or(line);
        given.insert(parse_clause(text));
    }
    println!("given dump distinct canonical clauses: {}", given.len());
    for c in e {
        let flag = if given.contains(&c.canon) { "GIVEN" } else { "-" };
        if c.name == "c_0_6" || c.name == "c_0_23" || c.name == "c_0_26" || c.name == "c_0_4" || c.name == "c_0_24" || c.name == "c_0_27" || c.name == "c_0_18" || c.name == "c_0_22" {
            println!("  {:<8} {:<6} parents={:?}", c.name, flag, c.parents);
        }
    }
}

// Weight report: priorities of E's chain clauses versus the clauses that were
// actually selected as given clauses.
pub fn weight_report(e: &[EClause], gen_path: &str, given_path: &str) {
    let mut weights: HashMap<String, (u32, u32)> = HashMap::new();
    for line in fs::read_to_string(gen_path).unwrap().lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(w), Some(g), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let text = line.rsplit_once('\t').map(|(_, t)| t).unwrap_or(line);
        let key = parse_clause(text);
        let entry = (w.parse().unwrap_or(0), g.parse().unwrap_or(0));
        weights.entry(key).or_insert(entry);
    }
    let mut given_w: Vec<(u32, u32)> = Vec::new();
    for line in fs::read_to_string(given_path).unwrap().lines() {
        let text = line.rsplit_once('\t').map(|(_, t)| t).unwrap_or(line);
        if let Some(&wg) = weights.get(&parse_clause(text)) {
            given_w.push(wg);
        }
    }
    given_w.sort();
    let max_given = given_w.iter().map(|(w, _)| *w).max().unwrap_or(0);
    let median = given_w.get(given_w.len() / 2).copied().unwrap_or((0, 0));
    println!(
        "given clauses with known weight: {}, max weight {}, median (weight,goal) {:?}",
        given_w.len(),
        max_given,
        median
    );
    for c in e {
        if let Some(&(w, g)) = weights.get(&c.canon) {
            if matches!(c.name.as_str(), "c_0_6" | "c_0_23" | "c_0_26" | "c_0_18" | "c_0_22") {
                println!("  {:<8} weight={} goal_dist={}", c.name, w, g);
            }
        }
    }
    let chain: Vec<u32> = e
        .iter()
        .filter_map(|c| weights.get(&c.canon).map(|(w, _)| *w))
        .collect();
    let mut sorted = chain.clone();
    sorted.sort();
    println!(
        "E chain clauses with known weight: {}, weight quartiles {:?}",
        chain.len(),
        [sorted.len() / 4, sorted.len() / 2, 3 * sorted.len() / 4]
            .iter()
            .filter_map(|&i| sorted.get(i))
            .collect::<Vec<_>>()
    );
}
