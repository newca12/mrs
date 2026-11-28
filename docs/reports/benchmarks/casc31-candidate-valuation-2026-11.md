# CASC-31 Candidate Problem Valuation and Codex Enrichment (2026-11)

> Status: Benchmark and candidate-stratification report. The candidate rankings
> and difficulty valuations are derived from historical CASC competition
> archives (CASC-14 through CASC-30) cross-referenced against the current
> standard release (**TPTP v10.0.0**). The read-only SQL queries below generate
> disposable candidate lists for `certification_campaign.sh --subset`; no
> database, generated subset files, or enrichment script is checked in.
> **This is an empirical forecast, not an official CASC-31 selection or guarantee.**

**Date:** November 21, 2026<br>
**Target Competition:** CASC-31 (to be held at CADE-31)<br>
**Base Corpus:** TPTP v10.0.0 (27,053 problems)<br>
**Database:** External Codex SQLite database with the enrichment described below (not checked in)<br>
**Candidate Set ID:** `casc31-tptp-v10-history-v1`<br>
**Ingested Editions:** 28 CASC competitions (1997–2025)<br>

---

## 1. Overview and Problem Selection Rules

The annual CADE ATP System Competition ([casc.tptp.org](https://casc.tptp.org/))
selects problems from the latest TPTP release subject to strict criteria defined
in the official CASC Design and Organization documents:

1. **Logical Status & Language**:
   - **UEQ**: Unit equality CNF clause normal form; must have status `Unsatisfiable`.
   - **FEQ**: First-order formula (FOF/CNF) theorems with equality; must have status `Theorem`.
   - **FNE**: First-order formula (FOF/CNF) theorems without equality; must have status `Theorem`.
2. **Difficulty Rating Window**:
   - Only problems with a TPTP difficulty rating in **$[0.21, 0.99]$** are eligible.
   - Problems with rating $< 0.21$ are excluded as trivial (solved by almost all provers in seconds).
   - Rating $1.00$ problems (unsolved) are excluded unless insufficient eligible problems exist.
3. **Syntactic & Presentation Constraints**:
   - Purely propositional problems (`*_PRP`) are excluded from first-order divisions.
   - Problems tagged as `Biased` in TPTP headers are excluded.
4. **Historical Recurrence & Rotation**:
   - The pool of eligible, non-trivial, non-biased first-order problems in TPTP is bounded (especially in UEQ and FNE). Consequently, core benchmark problems recur across consecutive CASC editions.

---

## 2. Ingested Historical Corpus (28 Competitions)

Official problem selection pages from [casc.tptp.org](https://casc.tptp.org/) were ingested for all 28 competitions with published selection lists:

| Edition | Year | UEQ Problems | FEQ Problems | FNE Problems | Source Reference |
|:---|:---:|---:|---:|---:|:---|
| **CASC-30** | 2025 | 300 | 400 | 100 | `30/SelectedProblems.html` |
| **CASC-J12** | 2024 | 300 | 425 | 75 | `J12/SelectedProblems.html` |
| **CASC-29** | 2023 | 300 | 425 | 75 | `29/SelectedProblems.html` |
| **CASC-J11** | 2022 | 250 | 400 | 100 | `J11/SelectedProblems.html` |
| **CASC-28** | 2021 | 250 | 400 | 100 | `28/SelectedProblems.html` |
| **CASC-J10** | 2020 | 250 | 0 | 100 | `J10/SelectedProblems.html` |
| **CASC-27** | 2019 | 200 | 400 | 100 | `27/SelectedProblems.html` *(see note)* |
| **CASC-J9** | 2018 | 0 | 375 | 125 | `J9/SelectedProblems.html` |
| **CASC-26** | 2017 | 0 | 300 | 200 | `26/SelectedProblems.html` |
| **CASC-J8** | 2016 | 0 | 300 | 200 | `J8/SelectedProblems.html` |
| **CASC-25** | 2015 | 0 | 250 | 150 | `25/SelectedProblems.html` |
| **CASC-J7** | 2014 | 200 | 250 | 150 | `J7/SelectedProblems.html` |
| **CASC-24** | 2013 | 0 | 200 | 100 | `24/SelectedProblems.html` |
| **CASC-J6** | 2012 | 0 | 200 | 100 | `J6/SelectedProblems.html` |
| **CASC-23** | 2011 | 200 | 175 | 100 | `23/SelectedProblems.html` |
| **CASC-J5** | 2010 | 100 | 125 | 50 | `J5/SelectedProblems.html` |
| **CASC-22** | 2009 | 200 | 200 | 100 | `22/SelectedProblems.html` |
| **CASC-J4** | 2008 | 80 | 150 | 50 | `J4/SelectedProblems.html` |
| **CASC-21** | 2007 | 100 | 240 | 60 | `21/SelectedProblems.html` |
| **CASC-J3** | 2006 | 100 | 115 | 35 | `J3/SelectedProblems.html` |
| **CASC-20** | 2004 | 120 | 115 | 35 | `20/SelectedProblems.html` |
| **CASC-19** | 2003 | 70 | 55 | 15 | `19/SelectedProblems.html` |
| **CASC-18** | 2002 | 70 | 60 | 10 | `18/SelectedProblems.html` |
| **CASC-JC** | 2001 | 90 | 50 | 40 | `JC/SelectedProblems.html` |
| **CASC-17** | 2000 | 30 | 30 | 30 | `17/SelectedProblems.html` |
| **CASC-16** | 1999 | 30 | 15 | 15 | `16/SelectedProblems.html` |
| **CASC-15** | 1998 | 30 | 20 | 20 | `15/{UEQ,FEQ,FNE}Selected` |
| **CASC-14** | 1997 | 50 | 0 | 0 | `14/UEQSelected` |
| **Total** | | **3,220** | **5,995** | **2,015** | **11,230 appearance records** |

> **Source Note (CASC-27):** The official CASC-27 index links `27/SelectedProblems.html`
> as the selected list, but the page title reads "Eligible Problems". The exact
> list contents and SHA-256 digest are recorded in `casc_competition_problem_lists`.

---

## 3. TPTP v10.0.0 Cross-Reference & Valuation

Cross-referencing all historically used problems against the TPTP v10.0.0
distribution (`Documents/ProblemAndSolutionStatistics`) yields:

| Division | Unique Historical Problems | Present in TPTP v10.0.0 | Eligible Rating $[0.21, 0.99]$ | Too Easy ($< 0.21$) | Unsolved ($1.00$) |
|:---|---:|---:|---:|---:|---:|
| **UEQ** | 771 | 771 | **404** | 348 | 18 |
| **FEQ** | 2,331 | 2,318 | **1,834** | 192 | 29 |
| **FNE** | 770 | 764 | **398** | 361 | 4 |

### Valuation Scoring Formula
To rank candidates by likelihood of appearing in CASC-31, each eligible problem
receives a weighted score:

$$\text{Score}(p) = \sum_{e \in \text{Appearances}(p)} W(e) + 2 \cdot \mathbb{I}_{[0.35, 0.85]}(\text{rating}(p))$$

Where weights $W(e)$ reflect proximity to current competition editions:
- **CASC-30**: 20 points
- **CASC-J12**: 15 points
- **CASC-29**: 12 points
- **CASC-J11**: 9 points
- **CASC-28**: 7 points
- **CASC-J10 / CASC-27**: 4–5 points
- **CASC-24 through CASC-26 / J6 through J9**: 2 points
- **Older editions**: 1 point
- **Sweet-spot bonus**: $+2$ points if rating is between $0.35$ and $0.85$ (the most discriminative competition range).

---

## 4. Database Schema Additions

The external Codex database used for this analysis contains the following
relational structures. The database itself is not part of this repository; the
schema below documents the analyzed database and is not a migration. The export
queries in §6 assume these tables and views are already present.

```sql
-- 1. Metadata for each historical competition division list (75 rows)
CREATE TABLE casc_competition_problem_lists (
    edition_code       TEXT NOT NULL,
    competition_label  TEXT NOT NULL,
    division           TEXT NOT NULL CHECK (division IN ('UEQ','FEQ','FNE')),
    source_url         TEXT NOT NULL,
    source_page_title  TEXT NOT NULL,
    source_sha256      TEXT NOT NULL CHECK (length(source_sha256)=64),
    problem_count      INTEGER NOT NULL CHECK (problem_count >= 0),
    source_note        TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (edition_code, division)
) WITHOUT ROWID;

-- 2. Every individual historical problem appearance (11,230 rows)
CREATE TABLE casc_problem_appearances (
    edition_code          TEXT NOT NULL,
    division              TEXT NOT NULL,
    problem_id            TEXT NOT NULL,
    source_rank           INTEGER NOT NULL CHECK (source_rank > 0),
    profile_problem_name  TEXT,
    PRIMARY KEY (edition_code, division, problem_id),
    FOREIGN KEY (edition_code, division)
        REFERENCES casc_competition_problem_lists(edition_code, division),
    FOREIGN KEY (profile_problem_name)
        REFERENCES problem_profiles(problem_name)
) WITHOUT ROWID;

-- 3. Set-level metadata for candidate valuations
CREATE TABLE casc31_candidate_sets (
    candidate_set_id    TEXT PRIMARY KEY NOT NULL,
    target_competition  TEXT NOT NULL,
    source_corpus       TEXT NOT NULL,
    created_on          TEXT NOT NULL,
    ranking_method      TEXT NOT NULL,
    eligibility_rule    TEXT NOT NULL,
    source_subset_hash  TEXT NOT NULL CHECK (length(source_subset_hash)=64),
    source_note         TEXT NOT NULL
) WITHOUT ROWID;

-- 4. Complete ranked candidate rankings (2,636 rows)
CREATE TABLE casc31_candidate_rankings (
    candidate_set_id         TEXT NOT NULL,
    division                 TEXT NOT NULL CHECK (division IN ('UEQ','FEQ','FNE')),
    candidate_rank           INTEGER NOT NULL CHECK (candidate_rank > 0),
    problem_id               TEXT NOT NULL,
    problem_name             TEXT NOT NULL,
    subset_entry             TEXT NOT NULL,
    tptp_rating              REAL NOT NULL,
    tptp_status              TEXT NOT NULL,
    profile_division         TEXT NOT NULL,
    ranking_score            INTEGER NOT NULL,
    total_casc_appearances   INTEGER NOT NULL CHECK (total_casc_appearances >= 0),
    recent_casc_appearances  INTEGER NOT NULL CHECK (recent_casc_appearances >= 0),
    past_editions            TEXT NOT NULL,
    PRIMARY KEY (candidate_set_id, division, candidate_rank),
    UNIQUE (candidate_set_id, division, problem_id),
    FOREIGN KEY (candidate_set_id)
        REFERENCES casc31_candidate_sets(candidate_set_id),
    FOREIGN KEY (problem_name)
        REFERENCES problem_profiles(problem_name)
) WITHOUT ROWID;
```

### Views:
- **`casc_problem_history`**: Aggregates appearances per problem across all competitions.
- **`v_casc31_candidates`**: Joins candidate rankings with structural domain and rating metadata from `problem_profiles`.
- **`v_casc31_subset_entries`**: Produces exact `division/problem.p` rows for on-demand export to `casc.sh --subset`.

`crates/mrs-bench/enrich_codex_casc31.pl` stages the schema and ranking rows as SQL,
validates the historical source counts and candidate subsets, and provides a read-only
`--check` mode. It does not write to the external database unless explicitly invoked
with `--apply`; use `--db`, `--sources-dir`, and `--subsets-dir` to select the inputs.

---

## 5. Top Candidate Rankings

### 5.1 UEQ Division Top 15 Candidates

| Rank | Problem ID | TPTP Rating | Score | Recent CASCs (Last 5) | Total CASCs | Past Editions |
|:---:|:---|:---:|:---:|:---:|:---:|:---|
| 1 | `GRP505-1` | 0.56 | 73 | 5 / 5 | 9 | 19, 20, 22, J10, 28, J11, 29, J12, 30 |
| 2 | `GRP695-1` | 0.78 | 73 | 5 / 5 | 8 | J5, J7, J10, 28, J11, 29, J12, 30 |
| 3 | `RNG021-6` | 0.22 | 72 | 5 / 5 | 10 | 16, 18, JC, 23, J10, 28, J11, 29, J12, 30 |
| 4 | `REL045-2` | 0.33 | 72 | 5 / 5 | 9 | 22, 23, J7, J10, 28, J11, 29, J12, 30 |
| 5 | `REL020-2` | 0.67 | 72 | 5 / 5 | 7 | J7, J10, 28, J11, 29, J12, 30 |
| 6 | `GRP666-4` | 0.83 | 71 | 5 / 5 | 7 | 22, J10, 28, J11, 29, J12, 30 |
| 7 | `REL017-1` | 0.83 | 70 | 5 / 5 | 6 | J10, 28, J11, 29, J12, 30 |
| 8 | `COL043-3` | 0.39 | 70 | 4 / 5 | 13 | 17, 18, JC, 20, J3, J4, 22, 23, J10, 28, 29, J12, 30 |
| 9 | `COL006-5` | 0.39 | 70 | 4 / 5 | 11 | 15, 16, 18, J3, 21, J5, J10, J11, 29, J12, 30 |
| 10 | `LAT092-1` | 0.28 | 69 | 4 / 5 | 10 | 19, 20, 21, 22, 27, J10, J11, 29, J12, 30 |
| 11 | `LCL113-10` | 0.50 | 69 | 4 / 5 | 6 | 27, 28, J11, 29, J12, 30 |
| 12 | `COL044-7` | 0.28 | 68 | 4 / 5 | 12 | 16, 17, 18, JC, 21, J5, J7, 27, J11, 29, J12, 30 |
| 13 | `LCL109-2` | 0.28 | 68 | 4 / 5 | 11 | 16, 17, J3, J5, 22, 27, J10, 28, 29, J12, 30 |
| 14 | `GRP663-1` | 0.72 | 68 | 4 / 5 | 7 | 22, J7, 27, J10, J11, 29, 30 |
| 15 | `KLE110-10` | 0.44 | 67 | 4 / 5 | 6 | 27, J10, 28, 29, J12, 30 |

### 5.2 FEQ Division Top 15 Candidates

| Rank | Problem ID | TPTP Rating | Score | Recent CASCs (Last 5) | Total CASCs | Past Editions |
|:---:|:---|:---:|:---:|:---:|:---:|:---|
| 1 | `ALG210+2` | 0.30 | 74 | 5 / 5 | 12 | 21, J4, 22, J7, 25, 26, J9, 28, J11, 29, J12, 30 |
| 2 | `SWB058+1` | 0.56 | 74 | 5 / 5 | 9 | 23, 24, J7, 27, 28, J11, 29, J12, 30 |
| 3 | `SWB069+1` | 0.78 | 74 | 5 / 5 | 9 | J6, 24, 25, 27, 28, J11, 29, J12, 30 |
| 4 | `GEO089+1` | 0.59 | 73 | 4 / 5 | 13 | 18, 21, J4, 23, J6, 24, 26, J9, 27, J11, 29, J12, 30 |
| 5 | `KLE170+1.002` | 0.37 | 73 | 5 / 5 | 9 | 24, 25, J8, J9, 28, J11, 29, J12, 30 |
| 6 | `SWW350+1` | 0.59 | 73 | 5 / 5 | 8 | 25, J8, 27, 28, J11, 29, J12, 30 |
| 7 | `GRA007+2` | 0.44 | 72 | 5 / 5 | 10 | 20, J3, J4, J7, 25, 28, J11, 29, J12, 30 |
| 8 | `SWB097+1` | 0.52 | 70 | 5 / 5 | 8 | 26, J7, J9, 28, J11, 29, J12, 30 |
| 9 | `SWW470+6` | 0.74 | 69 | 5 / 5 | 7 | 25, J9, 28, J11, 29, J12, 30 |
| 10 | `SWW900+1` | 0.74 | 69 | 5 / 5 | 6 | 27, 28, J11, 29, J12, 30 |
| 11 | `SWW473+1` | 0.26 | 67 | 5 / 5 | 7 | 26, J7, 28, J11, 29, J12, 30 |
| 12 | `NUM695+4` | 0.96 | 67 | 5 / 5 | 6 | 27, 28, J11, 29, J12, 30 |
| 13 | `SWB050+1` | 0.37 | 67 | 4 / 5 | 12 | 21, 22, 23, 24, J7, 25, 26, 27, 28, J11, J12, 30 |
| 14 | `GEO127+1` | 0.48 | 67 | 4 / 5 | 13 | 18, 20, 21, 22, J5, J7, 24, 25, 27, 28, J11, J12, 30 |
| 15 | `SWV468+1` | 0.41 | 66 | 4 / 5 | 11 | 24, 25, 26, J8, J9, 27, 28, J11, 29, J12, 30 |

### 5.3 FNE Division Top 15 Candidates

| Rank | Problem ID | TPTP Rating | Score | Recent CASCs (Last 5) | Total CASCs | Past Editions |
|:---:|:---|:---:|:---:|:---:|:---:|:---|
| 1 | `SYN353+1` | 0.80 | 93 | 5 / 5 | 20 | 15, 17, JC, 19, 22, 23, J6, 24, J7, 25, J8, 26, J9, 27, J10, 28, J11, 29, J12, 30 |
| 2 | `SYN986+1.004` | 0.60 | 88 | 5 / 5 | 16 | 22, J5, 23, J6, J7, 25, J8, 26, J9, 27, J10, 28, J11, 29, J12, 30 |
| 3 | `BOO109+1` | 0.60 | 88 | 5 / 5 | 15 | J4, J6, 24, J7, 25, J8, 26, J9, 27, J10, 28, J11, 29, J12, 30 |
| 4 | `LCL876+1` | 0.80 | 84 | 5 / 5 | 12 | J7, 25, J8, 26, J9, 27, J10, 28, J11, 29, J12, 30 |
| 5 | `GEO167+1` | 0.80 | 80 | 5 / 5 | 11 | J7, 25, J8, 26, J9, J10, 28, J11, 29, J12, 30 |
| 6 | `NLP262+1` | 0.60 | 79 | 5 / 5 | 9 | 26, J9, 27, J10, 28, J11, 29, J12, 30 |
| 7 | `NLP260+1` | 0.60 | 79 | 5 / 5 | 9 | 26, J9, 27, J10, 28, J11, 29, J12, 30 |
| 8 | `GEO168+1` | 0.80 | 78 | 4 / 5 | 13 | 22, J6, 24, J7, 25, J8, 26, J9, 27, J10, 28, 29, 30 |
| 9 | `SWB012+3` | 0.40 | 74 | 4 / 5 | 13 | 23, J6, 24, J7, 25, 26, J9, 27, J10, 28, J11, J12, 30 |
| 10 | `NUN066+1` | 0.60 | 73 | 5 / 5 | 7 | 27, J10, 28, J11, 29, J12, 30 |
| 11 | `CSR034+2` | 0.40 | 72 | 4 / 5 | 11 | J4, 22, 23, 24, 26, 27, J10, 28, 29, J12, 30 |
| 12 | `CSR060+2` | 0.40 | 71 | 4 / 5 | 10 | J5, 22, 23, 26, 27, J10, J11, 29, J12, 30 |
| 13 | `LCL656+1.015` | 0.40 | 68 | 4 / 5 | 9 | J7, J8, 26, J9, 27, J10, 28, 29, 30 |
| 14 | `SWV014+1` | 0.60 | 66 | 3 / 5 | 17 | 18, JC, 20, J3, J5, 22, J6, 24, J7, 25, J8, 26, J9, J10, 28, J12, 30 |
| 15 | `MGT067+1` | 0.40 | 66 | 4 / 5 | 8 | J8, 26, 27, J10, 28, J11, J12, 30 |

---

## 6. Querying the Codex Database for Candidate Lists

The database must already contain the tables and views described in §4. Set
`CODEX_DB` to that external database and choose a temporary output directory;
the commands below only read the database and create disposable campaign input
files. They do not update the database or add generated lists to the repository.

```bash
export CODEX_DB=/path/to/codex-tptp-v10.0.0.db
OUT_DIR=/tmp/casc31-candidates
mkdir -p "$OUT_DIR"
```

Check the available candidate counts (UEQ 404, FEQ 1,834, FNE 398):

```bash
sqlite3 -header -column "$CODEX_DB" "
SELECT division, COUNT(*) AS candidates
FROM casc31_candidate_rankings
WHERE candidate_set_id = 'casc31-tptp-v10-history-v1'
GROUP BY division
ORDER BY CASE division WHEN 'UEQ' THEN 1 WHEN 'FEQ' THEN 2 WHEN 'FNE' THEN 3 END;
"
```

Export every ranked candidate for each division, plus one combined list. The
rows are ordered by candidate rank (and, for the combined list, UEQ, FEQ, FNE):

```bash
sqlite3 -batch -noheader "$CODEX_DB" "
SELECT subset_entry
FROM v_casc31_subset_entries
WHERE candidate_set_id = 'casc31-tptp-v10-history-v1'
  AND division = 'UEQ'
ORDER BY candidate_rank;
" > "$OUT_DIR/casc31_subset_ueq.txt"

sqlite3 -batch -noheader "$CODEX_DB" "
SELECT subset_entry
FROM v_casc31_subset_entries
WHERE candidate_set_id = 'casc31-tptp-v10-history-v1'
  AND division = 'FEQ'
ORDER BY candidate_rank;
" > "$OUT_DIR/casc31_subset_feq.txt"

sqlite3 -batch -noheader "$CODEX_DB" "
SELECT subset_entry
FROM v_casc31_subset_entries
WHERE candidate_set_id = 'casc31-tptp-v10-history-v1'
  AND division = 'FNE'
ORDER BY candidate_rank;
" > "$OUT_DIR/casc31_subset_fne.txt"

sqlite3 -batch -noheader "$CODEX_DB" "
SELECT subset_entry
FROM v_casc31_subset_entries
WHERE candidate_set_id = 'casc31-tptp-v10-history-v1'
ORDER BY CASE division WHEN 'UEQ' THEN 1 WHEN 'FEQ' THEN 2 WHEN 'FNE' THEN 3 END,
         candidate_rank;
" > "$OUT_DIR/casc31_subset_all.txt"
```

To select a fixed-size top-ranked candidate sample instead of a full division
pool, add a `LIMIT` after `ORDER BY candidate_rank` (for example, `LIMIT 300`
for 300 UEQ entries, `LIMIT 400` for FEQ, or `LIMIT 100` for FNE).

Use a generated list with `certification_campaign.sh` as usual:

```bash
# Evaluate all ranked UEQ candidates, sequentially, with the CASC time budget.
crates/mrs-bench/certification_campaign.sh \
    --edition casc-30 --divisions ueq \
    --subset "$OUT_DIR/casc31_subset_ueq.txt" \
    --casc-times --jobs 1 \
    --output results/campaign-casc31-ueq-candidates-$(date +%Y%m%d)
```

> **Corpus Resolution Note:** When running against `--edition casc-30`, `casc.sh`
> resolves only problems that exist within that edition's directory tree. To
> evaluate candidates from other editions or throughout TPTP v10.0.0, set
> `CASC_PROBLEMS_ROOT` to the full TPTP problem directory.
