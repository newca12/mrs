#!/usr/bin/env perl
# crates/mrs-bench/enrich_codex_casc31.pl
# Ingest historical CASC competition lists (CASC-14 through CASC-30),
# calculate CASC-31 candidate rankings based on TPTP v10.0.0 eligibility,
# and stage/apply SQL enrichment to codex-tptp-v10.0.0.db.

use strict;
use warnings;
use Getopt::Long;
use File::Basename qw(dirname);
use File::Spec;
use Digest::SHA qw(sha256_hex);

my $script_dir = dirname(File::Spec->rel2abs(__FILE__));
my $default_subsets_dir = File::Spec->catdir($script_dir, 'subsets');

my $db_path = $ENV{CODEX_DB_PATH} // '/home/hack/CODEX/codex-tptp-v10.0.0.db';
my $source_dir = $ENV{CASC31_SOURCES_DIR} // '/tmp/opencode/casc_data';
my $subsets_dir = $default_subsets_dir;
my $sql_out = $ENV{CASC31_SQL_OUT} // File::Spec->catfile(File::Spec->tmpdir, 'casc31_enrich.sql');
my $apply = 0;
my $check_only = 0;
my $help = 0;

GetOptions(
    'db=s'          => \$db_path,
    'sources-dir=s' => \$source_dir,
    'subsets-dir=s' => \$subsets_dir,
    'sql-out=s'     => \$sql_out,
    'apply'         => \$apply,
    'check'         => \$check_only,
    'help|h'        => \$help,
) or die "Invalid options. Run with --help for usage.\n";

die "--apply and --check are mutually exclusive\n" if $apply && $check_only;

if ($help) {
    print <<"USAGE";
Usage: $0 [OPTIONS]

Options:
  --db PATH           Path to codex database (default: $db_path)
  --sources-dir DIR   Directory holding cached CASC text lists (default: $source_dir)
  --subsets-dir DIR   Directory holding candidate subset files (default: $subsets_dir)
  --sql-out FILE      Staged SQL output path (default: $sql_out)
  --apply             Execute sqlite3 to apply the generated SQL to --db
  --check             Verify database integrity and candidate subset consistency
  --help, -h          Print this help message

Environment defaults: CODEX_DB_PATH, CASC31_SOURCES_DIR, CASC31_SQL_OUT
USAGE
    exit 0;
}

sub read_file {
    my ($path) = @_;
    open my $fh, '<:raw', $path or die "read $path: $!\n";
    local $/;
    my $text = <$fh>;
    close $fh;
    return $text;
}

sub file_sha256 {
    my ($path) = @_;
    return sha256_hex(read_file($path));
}

sub sql_text {
    my ($s) = @_;
    return 'NULL' unless defined $s;
    $s =~ s/'/''/g;
    return "'$s'";
}

sub sql_int {
    my ($n) = @_;
    die "invalid integer value\n" unless defined($n) && $n =~ /^-?\d+$/;
    return $n;
}

sub sql_real {
    my ($n) = @_;
    die "invalid real value\n" unless defined($n) && $n =~ /^-?\d+(?:\.\d+)?$/;
    return $n;
}

sub db_rows {
    my ($query) = @_;
    open my $fh, '-|', 'sqlite3', '-tabs', $db_path, $query or die "run sqlite3: $!\n";
    my @rows;
    while (my $line = <$fh>) {
        chomp $line;
        $line =~ s/\r$//;
        push @rows, [ split /\t/, $line, -1 ];
    }
    close $fh or die "sqlite3 query failed (exit=$?)\n";
    return @rows;
}

if ($check_only) {
    print "Checking database: $db_path\n";
    my ($integrity) = db_rows("PRAGMA integrity_check;");
    die "integrity check failed\n" unless $integrity->[0] eq 'ok';
    my @fk_violations = db_rows("PRAGMA foreign_key_check;");
    die "foreign key violations detected\n" if @fk_violations;

    my %candidate_counts;
    for my $row (db_rows("SELECT division, COUNT(*) FROM casc31_candidate_rankings WHERE candidate_set_id='casc31-tptp-v10-history-v1' GROUP BY division;")) {
        $candidate_counts{$row->[0]} = 0 + $row->[1];
    }
    print "Candidate counts in DB: UEQ=" . ($candidate_counts{UEQ}//0) .
          ", FEQ=" . ($candidate_counts{FEQ}//0) .
          ", FNE=" . ($candidate_counts{FNE}//0) . "\n";

    my @expected_all;
    for my $div (qw(ueq feq fne)) {
        my $uc_div = uc($div);
        my $subset_file = File::Spec->catfile($subsets_dir, "casc31_subset_${div}.txt");
        open my $fh, '<', $subset_file or die "read $subset_file: $!\n";
        my @expected;
        while (<$fh>) {
            chomp; s/\r$//; s/^\s+|\s+$//g;
            next if !length || /^#/;
            push @expected, $_;
        }
        close $fh;
        push @expected_all, @expected;

        my @db_entries;
        for my $r (db_rows("SELECT subset_entry FROM v_casc31_subset_entries WHERE candidate_set_id='casc31-tptp-v10-history-v1' AND division='$uc_div' ORDER BY candidate_rank;")) {
            push @db_entries, $r->[0];
        }

        die "count mismatch for $uc_div: expected " . scalar(@expected) . ", got " . scalar(@db_entries) . "\n"
            unless @expected == @db_entries;
        for my $i (0 .. $#expected) {
            die "mismatch at rank " . ($i + 1) . " for $uc_div: expected $expected[$i], got $db_entries[$i]\n"
                unless $expected[$i] eq $db_entries[$i];
        }
        print "Verified $uc_div subset matches database exactly (" . scalar(@expected) . " entries).\n";
    }
    my $all_subset_file = File::Spec->catfile($subsets_dir, 'casc31_subset_all.txt');
    open my $all_fh, '<', $all_subset_file or die "read $all_subset_file: $!\n";
    my @actual_all;
    while (<$all_fh>) {
        chomp; s/\r$//; s/^\s+|\s+$//g;
        next if !length || /^#/;
        push @actual_all, $_;
    }
    close $all_fh;
    die "combined subset count mismatch: expected " . scalar(@expected_all) .
        ", got " . scalar(@actual_all) . "\n"
        unless @expected_all == @actual_all;
    for my $i (0 .. $#expected_all) {
        die "combined subset mismatch at rank " . ($i + 1) .
            ": expected $expected_all[$i], got $actual_all[$i]\n"
            unless $expected_all[$i] eq $actual_all[$i];
    }
    print "Verified combined subset matches the division files exactly (" . scalar(@actual_all) . " entries).\n";
    print "All integrity and consistency checks passed.\n";
    exit 0;
}

if ($apply) {
    my @existing = db_rows(q{
        SELECT name FROM sqlite_master
        WHERE type='table' AND name IN (
            'casc_competition_problem_lists', 'casc_problem_appearances',
            'casc31_candidate_sets', 'casc31_candidate_rankings'
        )
    });
    die "CASC-31 enrichment tables already exist; use --check or choose another database\n"
        if @existing;
}

# 1. Load problem profiles from database
my %profile_by_id;
my %profile_by_problem;
for my $row (db_rows(q{
    SELECT problem_name,
           COALESCE(canonical_name,''),
           COALESCE(casc_division,''),
           COALESCE(header_status,''),
           COALESCE(printf('%.2f',header_rating),'')
    FROM problem_profiles
    ORDER BY problem_name
})) {
    my ($problem_name, $canonical_name, $division, $status, $rating) = @$row;
    $profile_by_problem{$problem_name} = {
        problem_name => $problem_name,
        canonical_name => $canonical_name,
        profile_division => $division,
        status => $status,
        rating => $rating,
    };
    next unless length $canonical_name;
    my ($base) = $canonical_name =~ m{(?:^|/)([^/]+)\.p$}i;
    next unless defined $base;
    $base = uc $base;
    die "duplicate TPTP basename in problem_profiles: $base\n"
        if exists $profile_by_id{$base};
    $profile_by_id{$base} = $profile_by_problem{$problem_name};
}

die "problem_profiles appears empty\n" unless keys %profile_by_problem;

# 2. Ingest past CASC edition selected problem lists (28 editions)
my @editions = qw(14 15 16 17 18 JC 19 20 J3 21 J4 22 J5 23 J6 24 J7 25 J8 26 J9 27 J10 28 J11 29 J12 30);
my %edition_label = map { $_ => ($_ =~ /^J/ ? "CASC-$_" : ($_ eq 'JC' ? 'CASC-JC' : "CASC-$_")) } @editions;
my %edition_weight = (
    '30' => 20, 'J12' => 15, '29' => 12, 'J11' => 9, '28' => 7,
    'J10' => 5, '27' => 4,
    'J9' => 2, '26' => 2, 'J8' => 2, '25' => 2, 'J7' => 2, '24' => 2,
);
my %recent = map { $_ => 1 } qw(30 J12 29 J11 28);
my %appearances;
my %list_meta;

sub push_list {
    my ($edition, $division, $ids, $source_url, $source_path, $title, $note) = @_;
    my %seen;
    my @unique = grep { !$seen{$_}++ } @$ids;
    die "no problem IDs found in $source_path for $edition/$division\n" unless @unique;
    $appearances{$division}{$_}{$edition} = 1 for @unique;
    $list_meta{$edition}{$division} = {
        url => $source_url,
        path => $source_path,
        title => $title,
        sha256 => file_sha256($source_path),
        ids => \@unique,
        note => $note,
    };
}

sub ids_from_plain {
    my ($path) = @_;
    my $text = read_file($path);
    my @ids;
    while ($text =~ /(?<![A-Z0-9])([A-Z]{3}\d+[-+_=]\d+(?:\.\d+)*)\b/g) {
        push @ids, uc $1;
    }
    return @ids;
}

sub parse_selected_page {
    my ($edition, $path, $url) = @_;
    my $content = read_file($path);
    my ($title) = $content =~ m{<TITLE>\s*(.*?)\s*</TITLE>}is;
    $title //= 'Selected Problems';
    $title =~ s/<[^>]*>//g;
    my @sections;
    while ($content =~ m{<h[1234]\b[^>]*>(.*?)</h[1234]>|^###\s+(.*)}gim) {
        my $header = defined($1) ? $1 : $2;
        $header =~ s/<[^>]*>//g;
        $header =~ s/&amp;/&/gi;
        $header =~ s/^\s+|\s+$//g;
        push @sections, [pos($content), $header];
    }
    my %ids_for_division;
    for (my $i = 0; $i < @sections; $i++) {
        my ($start, $header) = @{$sections[$i]};
        my $end = $i + 1 < @sections ? $sections[$i + 1][0] : length($content);
        my $body = substr($content, $start, $end - $start);
        my $division = '';
        if ($header =~ /\bUEQ\b/i) {
            $division = 'UEQ';
        } elsif ($header =~ /\bFEQ\b/i && $header !~ /Turing/i) {
            $division = 'FEQ';
        } elsif ($header =~ /\bFNE\b/i && $header !~ /Turing/i) {
            $division = 'FNE';
        }
        next unless length $division;
        while ($body =~ /(?<![A-Z0-9])([A-Z]{3}\d+[-+_=]\d+(?:\.\d+)*)\b/g) {
            push @{$ids_for_division{$division}}, uc $1;
        }
    }
    my $note = '';
    if ($edition eq '27' && $title =~ /Eligible/i) {
        $note = 'The official CASC-27 index links this URL as the selected-problems list, but the page title says Eligible Problems; list contents and page identity are retained as published.';
    }
    for my $division (qw(UEQ FEQ FNE)) {
        next unless @{$ids_for_division{$division} // []};
        push_list($edition, $division, $ids_for_division{$division}, $url, $path, $title, $note);
    }
}

for my $spec (
    ['14','UEQ','14_UEQ.txt','https://tptp.org/CASC/14/UEQSelected'],
    ['15','UEQ','15_UEQ.txt','https://tptp.org/CASC/15/UEQSelected'],
    ['15','FEQ','15_FEQ.txt','https://tptp.org/CASC/15/FEQSelected'],
    ['15','FNE','15_FNE.txt','https://tptp.org/CASC/15/FNESelected'],
) {
    my ($edition,$division,$file,$url) = @$spec;
    my $path = File::Spec->catfile($source_dir, $file);
    die "missing archived source $path\n" unless -f $path;
    my @ids = ids_from_plain($path);
    push_list($edition,$division,\@ids,$url,$path,'Selected Problems (plain-text endpoint)','');
}

for my $edition (@editions) {
    next if $edition eq '14' || $edition eq '15';
    my $path = File::Spec->catfile($source_dir, "$edition.txt");
    die "missing archived official list $path\n" unless -f $path;
    my $url = "https://tptp.org/CASC/$edition/SelectedProblems.html";
    parse_selected_page($edition,$path,$url);
}

my %expected_counts = (
    '30'  => [300,400,100], 'J12' => [300,425,75], '29' => [300,425,75],
    'J11' => [250,400,100], '28'  => [250,400,100], 'J10' => [250,0,100],
    '27'  => [200,400,100], 'J9'  => [0,375,125], '26'  => [0,300,200],
    'J8'  => [0,300,200], '25'  => [0,250,150], 'J7'  => [200,250,150],
    '24'  => [0,200,100], 'J6'  => [0,200,100], '23'  => [200,175,100],
    'J5'  => [100,125,50], '22' => [200,200,100], 'J4' => [80,150,50],
    '21'  => [100,240,60], 'J3'  => [100,115,35], '20' => [120,115,35],
    '19'  => [70,55,15], '18' => [70,60,10], 'JC' => [90,50,40],
    '17'  => [30,30,30], '16' => [30,15,15], '15' => [30,20,20],
    '14'  => [50,0,0],
);
for my $edition (@editions) {
    my @actual = map { my $m = $list_meta{$edition} && $list_meta{$edition}{$_}; $m ? scalar(@{$m->{ids}}) : 0 } qw(UEQ FEQ FNE);
    my $want = $expected_counts{$edition} or die "no expected count for $edition\n";
    for my $i (0..2) {
        die "source count mismatch for $edition/@{[qw(UEQ FEQ FNE)]->[$i]}: got $actual[$i], expected $want->[$i]\n"
            if $actual[$i] != $want->[$i];
    }
}

# 3. Ingest candidate rankings and compute verification scores
my @subset_specs = (
    ['UEQ','casc31_subset_ueq.txt'],
    ['FEQ','casc31_subset_feq.txt'],
    ['FNE','casc31_subset_fne.txt'],
);
my @candidate_rows;
my %candidate_count;
for my $spec (@subset_specs) {
    my ($division,$file) = @$spec;
    my $path = File::Spec->catfile($subsets_dir, $file);
    die "missing candidate subset $path\n" unless -f $path;
    my $text = read_file($path);
    my $sha = sha256_hex($text);
    my $expected_prefix = lc($division);
    my %seen;
    my $rank = 0;
    for my $line (split /\n/, $text) {
        $line =~ s/\r$//; $line =~ s/^\s+|\s+$//g;
        next if !length($line) || $line =~ /^#/;
        my ($entry_div,$file_name) = $line =~ m{^([a-z]+)/([^/]+\.p)$}i;
        die "invalid subset entry '$line' in $path\n" unless defined $file_name;
        die "subset division mismatch '$line' in $path\n" unless lc($entry_div) eq $expected_prefix;
        my $id = uc $file_name;
        $id =~ s/\.P$//;
        die "duplicate candidate $division/$id in $path\n" if $seen{$id}++;
        my $profile = $profile_by_id{$id} or die "candidate $division/$id has no TPTP-v10 profile\n";
        # The supplied historical subset determines its competition division;
        # profile_division is retained as metadata and is not an eligibility filter.
        die "candidate $division/$id has no rating\n" unless length $profile->{rating};
        my $want_status = $division eq 'UEQ' ? 'Unsatisfiable' : 'Theorem';
        die "status mismatch for $division/$id: $profile->{status}, expected $want_status\n"
            unless $profile->{status} eq $want_status;
        my $rating = 0 + $profile->{rating};
        die "rating outside included interval for $division/$id: $rating\n"
            unless $rating >= 0.21 && $rating <= 0.99;

        my @past = grep { $appearances{$division}{$id}{$_} } @editions;
        my $score = 0;
        my $recent_count = 0;
        for my $edition (@past) {
            $score += exists($edition_weight{$edition}) ? $edition_weight{$edition} : 1;
            $recent_count++ if $recent{$edition};
        }
        $score += 2 if $rating >= 0.35 && $rating <= 0.85;
        $rank++;
        push @candidate_rows, {
            set_id => 'casc31-tptp-v10-history-v1',
            division => $division,
            rank => $rank,
            id => $id,
            problem_name => $profile->{problem_name},
            subset_entry => $line,
            rating => $profile->{rating},
            status => $profile->{status},
            profile_division => $profile->{profile_division},
            score => $score,
            total => scalar(@past),
            recent => $recent_count,
            past => join(',', @past),
            source_file => $file,
            source_hash => $sha,
        };
    }
    $candidate_count{$division} = $rank;
    my %expected_count = (UEQ => 404, FEQ => 1834, FNE => 398);
    die "candidate count changed for $division: $rank, expected $expected_count{$division}\n"
        unless $rank == $expected_count{$division};
}

my @expected_all = map { $_->{subset_entry} } @candidate_rows;
my $all_subset_file = File::Spec->catfile($subsets_dir, 'casc31_subset_all.txt');
open my $all_fh, '<', $all_subset_file or die "read $all_subset_file: $!\n";
my @actual_all;
while (<$all_fh>) {
    chomp; s/\r$//; s/^\s+|\s+$//g;
    next if !length || /^#/;
    push @actual_all, $_;
}
close $all_fh;
die "combined subset does not match the division files\n"
    unless @expected_all == @actual_all
        && !grep { $expected_all[$_] ne $actual_all[$_] } 0 .. $#expected_all;

# 4. Generate SQL
my @set_hash_parts;
for my $spec (@subset_specs) {
    my ($division,$file) = @$spec;
    my ($row) = grep { $_->{division} eq $division } @candidate_rows;
    push @set_hash_parts, "$division=$row->{source_hash}";
}
my $set_hash = sha256_hex(join("\n", @set_hash_parts));

open my $out, '>', $sql_out or die "write $sql_out: $!\n";
print {$out} <<'SQL_HEAD';
PRAGMA foreign_keys=ON;
BEGIN IMMEDIATE;
CREATE TABLE casc_competition_problem_lists (
    edition_code TEXT NOT NULL,
    competition_label TEXT NOT NULL,
    division TEXT NOT NULL CHECK (division IN ('UEQ','FEQ','FNE')),
    source_url TEXT NOT NULL,
    source_page_title TEXT NOT NULL,
    source_sha256 TEXT NOT NULL CHECK (length(source_sha256)=64),
    problem_count INTEGER NOT NULL CHECK (problem_count >= 0),
    source_note TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (edition_code, division)
) WITHOUT ROWID;
CREATE TABLE casc_problem_appearances (
    edition_code TEXT NOT NULL,
    division TEXT NOT NULL,
    problem_id TEXT NOT NULL,
    source_rank INTEGER NOT NULL CHECK (source_rank > 0),
    profile_problem_name TEXT,
    PRIMARY KEY (edition_code, division, problem_id),
    FOREIGN KEY (edition_code, division)
        REFERENCES casc_competition_problem_lists(edition_code, division),
    FOREIGN KEY (profile_problem_name)
        REFERENCES problem_profiles(problem_name)
) WITHOUT ROWID;
CREATE TABLE casc31_candidate_sets (
    candidate_set_id TEXT PRIMARY KEY NOT NULL,
    target_competition TEXT NOT NULL,
    source_corpus TEXT NOT NULL,
    created_on TEXT NOT NULL,
    ranking_method TEXT NOT NULL,
    eligibility_rule TEXT NOT NULL,
    source_subset_hash TEXT NOT NULL CHECK (length(source_subset_hash)=64),
    source_note TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE casc31_candidate_rankings (
    candidate_set_id TEXT NOT NULL,
    division TEXT NOT NULL CHECK (division IN ('UEQ','FEQ','FNE')),
    candidate_rank INTEGER NOT NULL CHECK (candidate_rank > 0),
    problem_id TEXT NOT NULL,
    problem_name TEXT NOT NULL,
    subset_entry TEXT NOT NULL,
    tptp_rating REAL NOT NULL,
    tptp_status TEXT NOT NULL,
    profile_division TEXT NOT NULL,
    ranking_score INTEGER NOT NULL,
    total_casc_appearances INTEGER NOT NULL CHECK (total_casc_appearances >= 0),
    recent_casc_appearances INTEGER NOT NULL CHECK (recent_casc_appearances >= 0),
    past_editions TEXT NOT NULL,
    PRIMARY KEY (candidate_set_id, division, candidate_rank),
    UNIQUE (candidate_set_id, division, problem_id),
    FOREIGN KEY (candidate_set_id)
        REFERENCES casc31_candidate_sets(candidate_set_id),
    FOREIGN KEY (problem_name)
        REFERENCES problem_profiles(problem_name)
) WITHOUT ROWID;
SQL_HEAD

print {$out} "INSERT INTO casc31_candidate_sets VALUES (" . join(',',
    sql_text('casc31-tptp-v10-history-v1'),
    sql_text('CASC-31 (forecast; not a claim of certain selection)'),
    sql_text('TPTP v10.0.0'),
    sql_text('2026-11-21'),
    sql_text('Legacy saved ranking: weighted past CASC appearances plus rating bonus; candidates are stored in the exact order of the supplied subset files. Weights: CASC-30=20, J12=15, CASC-29=12, J11=9, CASC-28=7, J10=5, CASC-27=4, J9/CASC-26/J8/CASC-25/J7/CASC-24=2 each, all older included editions=1; add 2 when rating is 0.35-0.85 inclusive. Ties are kept in source-file order.'),
    sql_text('TPTP v10.0.0 header rating 0.21-0.99 inclusive; UEQ header status Unsatisfiable, FEQ/FNE header status Theorem; the saved candidate files also excluded SPC classes marked propositional.'),
    sql_text($set_hash),
    sql_text('Ranks are imported from casc31_subset_{ueq,feq,fne}.txt under the supplied subset directory and are preserved exactly for reproducible SQL export. Official historical list pages were ingested for 28 editions. CASC-14 had no separate FEQ/FNE divisions; CASC-27 SelectedProblems.html has a stale Eligible Problems page title although the CASC-27 index links it as the selected list. Historical recurrence and the resulting score are heuristic, not official CASC-31 selection probabilities.')
) . ");\n";

for my $edition (@editions) {
    for my $division (qw(UEQ FEQ FNE)) {
        my $meta = $list_meta{$edition}{$division} or next;
        print {$out} 'INSERT INTO casc_competition_problem_lists VALUES (' . join(',',
            sql_text($edition), sql_text($edition_label{$edition}), sql_text($division),
            sql_text($meta->{url}), sql_text($meta->{title}), sql_text($meta->{sha256}),
            sql_int(scalar @{$meta->{ids}}), sql_text($meta->{note})
        ) . ");\n";
        my $rank = 0;
        for my $id (@{$meta->{ids}}) {
            $rank++;
            my $profile = $profile_by_id{$id};
            my $profile_problem = $profile ? $profile->{problem_name} : undef;
            print {$out} 'INSERT INTO casc_problem_appearances VALUES (' . join(',',
                sql_text($edition), sql_text($division), sql_text($id),
                sql_int($rank), sql_text($profile_problem)
            ) . ");\n";
        }
    }
}

for my $row (@candidate_rows) {
    print {$out} 'INSERT INTO casc31_candidate_rankings VALUES (' . join(',',
        sql_text($row->{set_id}), sql_text($row->{division}), sql_int($row->{rank}),
        sql_text($row->{id}), sql_text($row->{problem_name}), sql_text($row->{subset_entry}),
        sql_real($row->{rating}), sql_text($row->{status}), sql_text($row->{profile_division}),
        sql_int($row->{score}), sql_int($row->{total}), sql_int($row->{recent}), sql_text($row->{past})
    ) . ");\n";
}

print {$out} <<'SQL_TAIL';
CREATE INDEX idx_casc_appearances_division_problem
    ON casc_problem_appearances(division, problem_id);
CREATE INDEX idx_casc_appearances_profile
    ON casc_problem_appearances(profile_problem_name, division);
CREATE INDEX idx_casc31_rankings_division_score
    ON casc31_candidate_rankings(candidate_set_id, division, ranking_score DESC);
CREATE INDEX idx_casc31_rankings_problem
    ON casc31_candidate_rankings(problem_name, candidate_set_id);
CREATE VIEW casc_problem_history AS
SELECT a.division,
       a.problem_id,
       a.profile_problem_name,
       COUNT(DISTINCT a.edition_code) AS total_casc_appearances,
       SUM(CASE WHEN a.edition_code IN ('30','J12','29','J11','28') THEN 1 ELSE 0 END)
           AS recent_casc_appearances,
       GROUP_CONCAT(a.edition_code, ',' ORDER BY CASE a.edition_code
           WHEN '14' THEN 1 WHEN '15' THEN 2 WHEN '16' THEN 3 WHEN '17' THEN 4
           WHEN '18' THEN 5 WHEN 'JC' THEN 6 WHEN '19' THEN 7 WHEN '20' THEN 8
           WHEN 'J3' THEN 9 WHEN '21' THEN 10 WHEN 'J4' THEN 11 WHEN '22' THEN 12
           WHEN 'J5' THEN 13 WHEN '23' THEN 14 WHEN 'J6' THEN 15 WHEN '24' THEN 16
           WHEN 'J7' THEN 17 WHEN '25' THEN 18 WHEN 'J8' THEN 19 WHEN '26' THEN 20
           WHEN 'J9' THEN 21 WHEN '27' THEN 22 WHEN 'J10' THEN 23 WHEN '28' THEN 24
           WHEN 'J11' THEN 25 WHEN '29' THEN 26 WHEN 'J12' THEN 27 WHEN '30' THEN 28
       END) AS past_editions
FROM casc_problem_appearances a
GROUP BY a.division, a.problem_id, a.profile_problem_name;
CREATE VIEW v_casc31_candidates AS
SELECT r.candidate_set_id,
       r.division,
       r.candidate_rank,
       r.problem_id,
       r.problem_name,
       p.canonical_name,
       p.domain,
       r.tptp_rating,
       r.tptp_status,
       r.profile_division,
       r.ranking_score,
       r.total_casc_appearances,
       r.recent_casc_appearances,
       r.past_editions,
       r.subset_entry
FROM casc31_candidate_rankings r
JOIN problem_profiles p ON p.problem_name = r.problem_name;
CREATE VIEW v_casc31_subset_entries AS
SELECT candidate_set_id, division, candidate_rank, subset_entry
FROM casc31_candidate_rankings
ORDER BY CASE division WHEN 'UEQ' THEN 1 WHEN 'FEQ' THEN 2 WHEN 'FNE' THEN 3 ELSE 4 END, candidate_rank;
COMMIT;
SQL_TAIL
close $out or die "close $sql_out: $!\n";

print "Staged enrichment SQL to $sql_out\n";

if ($apply) {
    print "Applying SQL to $db_path...\n";
    open my $sql_fh, '<', $sql_out or die "read $sql_out: $!\n";
    open my $sqlite_fh, '|-', 'sqlite3', '-bail', $db_path or die "start sqlite3: $!\n";
    while (my $line = <$sql_fh>) {
        print {$sqlite_fh} $line or die "write SQL to sqlite3: $!\n";
    }
    close $sql_fh or die "close $sql_out: $!\n";
    close $sqlite_fh or die "sqlite3 execution failed (exit=$?)\n";
    print "Applied successfully.\n";
}
