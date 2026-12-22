//! Recognising the parts of a multi-part upload from their titles alone.
//!
//! Channels that serialise a story across several videos mark the parts in no
//! agreed way: some prepend `(2)`, some append `- Part 2`, some write `Ep. 2`
//! or `#2`, and some change nothing at all and upload the identical title
//! twice. What every one of those has in common is that stripping the marker
//! leaves the same stem behind, so that stem -- the *core* -- is what siblings
//! are matched on.

use std::collections::{HashMap, HashSet};

/// A title reduced to the stem it shares with its siblings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Normalized {
    /// Lowercased, marker-free, punctuation-free, single-spaced.
    pub core: String,
    /// Whether a part marker was found and removed.
    pub had_marker: bool,
}

/// Part-number keywords, longest first so the alternation cannot settle for a
/// prefix (`ch` where `chapter` was meant).
const KW: &str = r"(?:episode|chapter|volume|part|book|vol|pt|ep|ch)";

/// Spelled-out part numbers, longest first (`nine` must not win over
/// `nineteen`). Twenty parts is well past what any real series reaches.
const NUMWORD: &str = r"(?:seventeen|eighteen|thirteen|fourteen|nineteen|fifteen|sixteen|twenty|eleven|twelve|three|seven|eight|four|five|nine|one|two|six|ten)";

/// Roman numerals as an explicit list rather than a general pattern: a real
/// roman regex also matches ordinary words spelled from those letters -- `mix`
/// is a valid numeral, and stripping it from `Song (Mix)` would be wrong.
const ROMAN: &str = r"(?:xviii|viii|xiii|xvii|iii|vii|xii|xiv|xvi|xix|ii|iv|vi|ix|xi|xv|xx|i|v|x)";

/// The same list without bare `i`, `v` and `x`, which carry no part-number
/// sense on their own inside brackets.
const ROMAN_BARE: &str = r"(?:xviii|viii|xiii|xvii|iii|vii|xii|xiv|xvi|xix|ii|iv|vi|ix|xi|xv|xx)";

/// Every way a part number is written, in the order they must be removed:
/// bracketed and keyword forms first, so that the bare leading and trailing
/// number patterns only ever see what those left behind.
fn marker_sources() -> Vec<String> {
    let count = r"(?:\s*(?:of|/)\s*\d+)?";
    // A single upload often covers several parts at once: `1-3`, `1+2`.
    let range = r"(?:\s*[-\u{2013}\u{2014}+]\s*\d+)?";
    vec![
        // (Part 2), [Ep. 3], {Chapter IV}
        format!(r"[\(\[\{{]\s*{KW}\s*\.?\s*(?:\d+{range}|{NUMWORD}|{ROMAN}){count}\s*[\)\]\}}]"),
        // (2), [3], (2/7), (IV)
        format!(r"[\(\[\{{]\s*(?:\d+{range}|{ROMAN_BARE}){count}\s*[\)\]\}}]"),
        // Part 2, Pt.2, Chapter 122-123, Episode 2 of 7
        format!(r"\b{KW}\s*\.?\s*\d+{range}\b{count}"),
        // Part Two, Part III -- a word or numeral needs a real separator,
        // otherwise `Chi` reads as chapter one.
        format!(r"\b{KW}(?:\s*\.\s*|\s+)(?:{NUMWORD}|{ROMAN})\b"),
        // #4, but only at one end: mid-title it is a ranking (`the #1 genius`).
        r"(?:^\s*#\s*\d+|#\s*\d+\s*$)".to_string(),
        // Leading `2 - `, `2. `, `2) `. Capped at three digits so a title
        // opening with a year (`1984: A Novel`) keeps it.
        r"^\s*\d{1,3}\s*[-\u{2013}\u{2014}.:)\]]\s*".to_string(),
        // Trailing ` 2`, ` - 2`, ` 1-3`. Three digits for the same reason.
        format!(r"[\s\-\u{{2013}}\u{{2014}}:|]+\d{{1,3}}{range}\s*$"),
    ]
}

/// The patterns compiled for [`normalize`], whose input is already lowercased.
fn marker_patterns() -> &'static [regex::Regex] {
    static RES: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    RES.get_or_init(|| {
        marker_sources()
            .iter()
            .map(|p| regex::Regex::new(p).expect("literal pattern compiles"))
            .collect()
    })
}

/// The same patterns made case-insensitive, for stripping a marker from a
/// title that has *not* been lowercased -- see [`display_stem`].
fn display_markers() -> &'static [regex::Regex] {
    static RES: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    RES.get_or_init(|| {
        marker_sources()
            .iter()
            .map(|p| regex::Regex::new(&format!("(?i){p}")).expect("literal pattern compiles"))
            .collect()
    })
}

/// `2 of 7` and `2/7` outside brackets, where a bare pair of numbers is only a
/// part marker if it counts up to a plausible total -- `24/7` and `100/100` are
/// prose, and wrongly marking them lets the fuzzy rule loose on the title.
fn bare_count() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        // Case-insensitive so the display path, which never lowercases, shares it.
        regex::Regex::new(r"(?i)\b(\d{1,3})\s*(?:of|/)\s*(\d{1,3})\b")
            .expect("literal pattern compiles")
    })
}

/// Strips every `N of M` that counts up, reporting whether it stripped any.
fn strip_bare_counts(s: &str) -> (String, bool) {
    let mut hit = false;
    let out = bare_count().replace_all(s, |c: &regex::Captures| {
        let part = c[1].parse::<u32>().unwrap_or(0);
        let total = c[2].parse::<u32>().unwrap_or(0);
        if part >= 1 && part < total {
            hit = true;
            " ".to_string()
        } else {
            c[0].to_string()
        }
    });
    (out.into_owned(), hit)
}

/// Drops everything that is not a letter, a digit or a space, then squeezes the
/// result down to single spaces. Apostrophes vanish rather than splitting a
/// word, so `don't` stays one token.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\'' | '\u{2019}' => {}
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reduces a title to the stem it would share with its siblings.
pub fn normalize(title: &str) -> Normalized {
    let lowered = title.to_lowercase();
    let (mut s, mut had_marker) = strip_bare_counts(&lowered);
    for re in marker_patterns() {
        if re.is_match(&s) {
            had_marker = true;
            s = re.replace_all(&s, " ").into_owned();
        }
    }
    Normalized { core: tidy(&s), had_marker }
}

/// How many titles [`normalize_memo`] remembers before starting over. Several
/// times a real library (3,400 videos), so in practice it never empties.
const MEMO_CAP: usize = 20_000;

/// [`normalize`], remembered by title.
///
/// The grouped feed rebuilds every channel's [`Atoms`] on each page it serves,
/// and running eight regexes over all 3,400 titles of a real library was about
/// half of that walk's time -- for titles that almost never change between one
/// page and the next. Keyed on the title alone because `normalize` is a pure
/// function of it, so there is nothing to invalidate: a retitled video simply
/// looks up a different key. Past [`MEMO_CAP`] the whole map is dropped rather
/// than evicted piecemeal; a cold walk is only the cost every walk used to pay.
fn normalize_memo(title: &str) -> Normalized {
    static MEMO: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Normalized>>> =
        std::sync::OnceLock::new();
    let memo = MEMO.get_or_init(Default::default);
    if let Some(hit) = memo.lock().unwrap().get(title) {
        return hit.clone();
    }
    // Outside the lock: two walks racing on a new title both compute it, which
    // costs less than holding every other walk up behind the regexes.
    let fresh = normalize(title);
    let mut map = memo.lock().unwrap();
    if map.len() >= MEMO_CAP {
        map.clear();
    }
    map.insert(title.to_string(), fresh.clone());
    fresh
}

/// A shared leading run must be at least this many words, and cover at least
/// this share of the shorter title, before two differing titles are called
/// siblings. Tuned to reject anthology entries that merely open with the same
/// show name.
const MIN_PREFIX_WORDS: usize = 2;
const MIN_PREFIX_PERCENT: usize = 60;

/// Whether two normalised titles look like parts of the same upload.
///
/// A convenience over [`Stem`] for one-off comparisons; [`Atoms`] locates each
/// title's words once and compares the stems directly.
pub fn is_sibling(a: &Normalized, b: &Normalized) -> bool {
    Stem::new(a.clone()).matches(&Stem::new(b.clone()))
}

/// A [`Normalized`] title with its words located once.
///
/// Grouping compares every title on a channel against every other one it might
/// join, and splitting both cores into fresh word vectors on each of those
/// comparisons made allocation the bulk of the walk's cost. The words are byte
/// ranges into `core` rather than owned strings, since `tidy` has already
/// squeezed it to single spaces and a space is never part of a multi-byte char.
struct Stem {
    norm: Normalized,
    words: Vec<std::ops::Range<usize>>,
}

impl Stem {
    fn new(norm: Normalized) -> Self {
        let mut words = Vec::new();
        let mut start = 0;
        for (i, b) in norm.core.bytes().enumerate() {
            if b == b' ' {
                words.push(start..i);
                start = i + 1;
            }
        }
        words.push(start..norm.core.len());
        Self { norm, words }
    }

    fn word(&self, i: usize) -> &str {
        &self.norm.core[self.words[i].clone()]
    }

    /// The rule [`is_sibling`] names.
    fn matches(&self, other: &Stem) -> bool {
        let (a, b) = (&self.norm, &other.norm);
        if a.core.is_empty() || b.core.is_empty() {
            // Titles that are nothing but a part number (`(1)`, `(2)`) still belong
            // together, but an untitled video matches nothing.
            return a.core.is_empty() && b.core.is_empty() && a.had_marker && b.had_marker;
        }
        if a.core == b.core {
            return true;
        }
        // Beyond an exact stem match, only a title that actually carries a part
        // marker may match on a shared opening -- one side is enough, since part
        // one is so often unnumbered. Without that guard, every anthology sharing a
        // show name would read as one enormous series.
        if !(a.had_marker || b.had_marker) {
            return false;
        }
        let shorter = self.words.len().min(other.words.len());
        let shared = (0..shorter).take_while(|&i| self.word(i) == other.word(i)).count();
        shared >= MIN_PREFIX_WORDS && shared * 100 >= shorter * MIN_PREFIX_PERCENT
    }
}

/// A word reduced to what makes it comparable: its letters and digits,
/// lowercased. Dropping punctuation is what lets `Tapes:` and `Tapes` count as
/// the same word, so a shared opening survives the different separators that
/// different channels put after it.
fn word_key(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// A title as it should be *shown* once its part marker is gone: the patterns
/// [`normalize`] uses, applied to the original text so its casing and its
/// punctuation both survive.
///
/// Matching case-insensitively on the original, rather than mapping match
/// ranges back from a lowercased copy, is deliberate: `to_lowercase()` can
/// change a string's length (Turkish dotted capital I becomes two chars) and
/// every range past that point would then name the wrong bytes.
fn strip_markers_for_display(title: &str) -> String {
    let (mut s, _) = strip_bare_counts(title);
    for re in display_markers() {
        s = re.replace_all(&s, " ").into_owned();
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name for the series these titles form: the words they all share from the
/// start, once their part markers are stripped.
///
/// This is the display counterpart to [`normalize`], whose `core` is lowercased
/// and stripped of punctuation and so can never be shown. `None` when the
/// titles share nothing usable -- titles that are *only* a part number leave an
/// empty stem behind -- and the caller then falls back to a title of its own
/// choosing.
pub fn display_stem(titles: &[&str]) -> Option<String> {
    let stripped: Vec<String> = titles.iter().map(|t| strip_markers_for_display(t)).collect();
    let words: Vec<Vec<&str>> = stripped.iter().map(|s| display_words(s)).collect();
    let titles: Vec<&[&str]> = words.iter().map(Vec::as_slice).collect();
    stem_of(&titles)
}

/// A title's words once [`strip_markers_for_display`] has squeezed it.
fn display_words(stripped: &str) -> Vec<&str> {
    stripped.split(' ').filter(|w| !w.is_empty()).collect()
}

/// How many words two stripped titles share from the start, compared by
/// [`word_key`].
fn shared_words(a: &[&str], b: &[&str]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| word_key(x) == word_key(y)).count()
}

/// [`display_stem`]'s rule over titles already stripped and split into words,
/// so [`series_stem`] can weigh many names while stripping each only once.
fn stem_of(titles: &[&[&str]]) -> Option<String> {
    let words = *titles.first()?;

    let mut shared = words.len();
    for theirs in &titles[1..] {
        shared = shared.min(shared_words(words, theirs));
    }
    if shared == 0 {
        return None;
    }

    // When every part strips down to the same title, that title *is* the series
    // name and whatever punctuation sits inside it belongs to the name. When
    // they differ, the shared run has to stop at the first standalone
    // separator: that is where the removed marker stood, so everything past it
    // -- `The Blackwood Tapes : The` out of two differing subtitles -- belongs
    // to one part rather than to the series.
    let identical = shared == words.len() && titles.iter().all(|o| o.len() == words.len());
    if !identical {
        if let Some(cut) = words[..shared].iter().position(|w| word_key(w).is_empty()) {
            shared = cut;
        }
    }
    if shared == 0 {
        return None;
    }

    // The words are the first title's, so the stem keeps that title's casing --
    // and, at its end, whatever separator ran into the marker that was removed.
    let stem = words[..shared].join(" ");
    let stem = stem
        .trim_end_matches(|c: char| {
            matches!(c, ':' | '-' | '\u{2013}' | '\u{2014}' | '|' | ',' | '\u{00b7}' | '.' | ' ')
        })
        .trim();
    if stem.is_empty() { None } else { Some(stem.to_string()) }
}

/// [`display_stem`] for parts that may each have carried several names:
/// `parts[0]` is the card's leader, and each part lists its names with its
/// current title first.
///
/// A part renamed to chase the algorithm stays on its card through its old
/// name, but `EVERYTHING CHANGED` shares nothing with the parts beside it, so
/// the current titles alone name nothing and the card would fall back to its
/// leader's title. The series still has a name -- `The Blackwood Tapes Pt 2`
/// carries it -- and finding it means picking one name per part: the pick that
/// leaves the longest stem, counted in words.
///
/// Trying every combination would be exponential in the parts, and the stem
/// never needs it. [`display_stem`] reads only three things: the first title's
/// words, how far the run each other title shares with them reaches, and
/// whether every title is that run exactly. So once the leader's name is
/// fixed, every other part is chosen on its own -- the name sharing the
/// longest run with the leader's, and between equals one that *is* the
/// leader's, since only a card whose parts all strip to one title keeps a
/// separator inside its name (`Hardcore | The Blackwood Tapes`). That pick is
/// the best there is for that leader name, not an approximation of it, which
/// leaves only the leader's own few names to try: one pass over every other
/// part's names for each.
///
/// Every tie goes to the earlier name, current titles first. Another part's
/// former name is picked only when it fits the leader's name better than the
/// current one does, and the leader's only when it gives a longer stem -- so
/// with one name per part this is exactly [`display_stem`] over the current
/// titles, and a rename that changes nothing about the stem changes nothing
/// about the card. The words, and so the casing, are the leader's chosen name's.
///
/// A part with no names is skipped, as though the card did not hold it: it has
/// nothing to say about what the others share, and refusing the whole card
/// over it would throw away a name they agree on. Every row has a current
/// title, so this only guards a caller's slip.
pub fn series_stem(parts: &[Vec<&str>]) -> Option<String> {
    let stripped: Vec<Vec<String>> = parts
        .iter()
        .filter(|names| !names.is_empty())
        .map(|names| names.iter().map(|t| strip_markers_for_display(t)).collect())
        .collect();
    let words: Vec<Vec<Vec<&str>>> = stripped
        .iter()
        .map(|names| names.iter().map(|s| display_words(s)).collect())
        .collect();
    let (leader, rest) = words.split_first()?;

    let mut best: Option<(usize, String)> = None;
    for lead in leader {
        let mut chosen: Vec<&[&str]> = Vec::with_capacity(words.len());
        chosen.push(lead);
        chosen.extend(rest.iter().map(|names| closest_name(lead, names)));
        let Some(stem) = stem_of(&chosen) else { continue };
        // Words, not tokens: a standalone `|` names nothing.
        let len = stem.split(' ').filter(|w| !word_key(w).is_empty()).count();
        if best.as_ref().map_or(true, |(most, _)| len > *most) {
            best = Some((len, stem));
        }
    }
    best.map(|(_, stem)| stem)
}

/// The one of a part's names that leaves the most of `lead` standing as the
/// series name: the longest shared run first, then a name that is `lead`
/// exactly, then the earliest. `names` is never empty -- [`series_stem`] has
/// already dropped a part with none.
fn closest_name<'n, 'w>(lead: &[&str], names: &'n [Vec<&'w str>]) -> &'n [&'w str] {
    let fit = |name: &[&str]| {
        let shared = shared_words(lead, name);
        (shared, shared == lead.len() && name.len() == lead.len())
    };
    let mut best = names[0].as_slice();
    let mut best_fit = fit(best);
    for name in &names[1..] {
        let f = fit(name);
        if f > best_fit {
            (best, best_fit) = (name, f);
        }
    }
    best
}

/// One video as the grouping rule sees it.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    /// Every name the video carried before `title` (`video_titles`, v12).
    /// Empty for nearly every row; a renamed video matches on all of them.
    pub former_titles: Vec<String>,
    /// Key shared with every video marked its sibling by hand. `None` -- the
    /// ordinary case -- leaves the title matcher to work alone.
    pub group: Option<String>,
    /// The videos its description links (`videos.part_links`), any channel,
    /// in library or not -- the rule keeps only those among the entries.
    pub links: Vec<String>,
    /// The user unlinked it (`part_links_refused`): its description links
    /// count for nothing either way, and no title places it.
    pub refused: bool,
}

/// One channel's videos, bucketed into the indivisible units the grouping rule
/// works in.
///
/// Titles are all the matcher above has, and they run out exactly where a
/// YouTuber renames a follow-up to chase the algorithm: `The Blackwood Tapes
/// Pt 3` and `EVERYTHING CHANGED` are the same show and share nothing. Marking
/// them siblings by hand records what the titles cannot.
///
/// An *atom* is a set of videos that belong on one card whatever the titles
/// say: a manual group, or -- for all but a handful of rows -- a single video
/// on its own. Two rules follow from a manual link being a promise:
///
/// - **An atom is never split**, and an atom pulled into a group arrives whole.
///   Half a promise is worse than none.
/// - **Only the leader's atom seeds.** Every title in it is matched against
///   every other atom, so marking a renamed part teaches the matcher that name;
///   but an atom that joins does *not* then widen the net further. Without that
///   ceiling one loose fuzzy match would weld two unrelated series into a card
///   there is no good way to take apart.
///
/// With no keys anywhere every atom is a single video and the result is exactly
/// what the matcher did before manual marking existed.
///
/// A video renamed after upload is the other way two names come to share a
/// card, and it is treated like a hand-marked atom: every name it ever carried
/// is matched, so the old one keeps the bond a clickbait rename would otherwise
/// break, and a renamed video drawn into a card seeds with its *other* names --
/// never the ones it joined through -- so a part uploaded later under the new
/// name still brings the whole series, while the old name reaches no further
/// than it did before the rename. YouTube vouches for those names belonging
/// together -- it is one video -- which is a stronger promise than any fuzzy
/// match. A video with one name still seeds nothing when it joins; the
/// ceiling is unchanged. Nor does a
/// rename that leaves the stem as it was -- `Part 1` added once part two came
/// out, a title re-cased -- or one to a name that matches nothing: a second
/// name has to be able to reach titles the first cannot before it vouches
/// for anything.
///
/// **Descriptions** are the third way, and the strongest after a hand mark.
/// Recap channels now give each part a fresh clickbait title but still list
/// the other parts in its description (see [`crate::part_links`]), and a
/// video whose description links another entry is that entry's sibling
/// whatever either is called. A link is a *claim*; two entries claiming each
/// other are *mutual*. Every connected run of claims is one atom, unioned
/// with any hand group it touches, and is never split -- an atom holding a
/// claim is *backed*. Three rules keep that from welding two shows:
///
/// - **Only when sure.** A video claimed one way by two entries that are not
///   connected once it is taken out is linked from two separate shows (a
///   plug for show A's part in show B's description), and is linked to
///   neither. A claimant with no other link counts with the other lone ones,
///   so a star -- every part naming part one only -- is one show. That is the user's rule, verbatim; it is computed for every
///   video at once from the claim graph's biconnected components, so a chain
///   (each part names the one before) or prev/next links (mutual) are never
///   mistaken for it, and a description not fetched yet cannot cause it --
///   only a description that was read makes a claim.
/// - **Islands.** That contested video, and one the user unlinked
///   (`refused`), take no part in title matching: no name of theirs matches
///   or seeds, so only a hand mark places them. Otherwise a title would put
///   back exactly what the user, or the descriptions' disagreement, took out.
/// - **Shows, and homes.** Backed atoms whose names share an *identical*
///   stem are one show and always share a card: a gap in the links (a part
///   whose description is not in yet, a chain part that skipped its link)
///   must not split a series its titles have always held together. A mere
///   shared opening -- how two different shows of one recap channel get
///   welded today -- joins no backed atom to another. An atom no description
///   backs gets a *home*: the one show its names match best (an identical
///   stem beats a shared opening), and it may only ever join that show's
///   card; one matching two shows equally joins neither. Homes are what make
///   the answer independent of which atom happens to be looked at first.
///
/// With no claims and no refusals every atom is unbacked with no home to
/// choose, and the result is exactly what the matcher did before.
pub struct Atoms {
    ids: Vec<String>,
    /// Each entry's distinct names, its current title first unless that is
    /// one of the inert ones dropped in [`Atoms::new`]. Two names with one
    /// core (a rename that only changed case, punctuation or the part marker)
    /// are one stem, and a name that can match nothing is none, so neither
    /// costs a comparison nor counts as a second name for seeding. An
    /// untitled video has no stem at all, and neither has an island.
    stems: Vec<Vec<Stem>>,
    /// Which atom each entry landed in.
    atom_of: Vec<usize>,
    /// Entry indices per atom, in the order the entries came in.
    atoms: Vec<Vec<usize>>,
    by_id: HashMap<String, usize>,
    /// Per atom, the show it belongs to when a description link backs it
    /// (the representative atom's index), else `None`.
    show: Vec<Option<usize>>,
    /// Per unbacked atom, where its titles place it among the shows.
    home: Vec<Home>,
    /// Per entry, whether a description link of its own put it on its card.
    linked: Vec<bool>,
}

/// Where an atom no description backs belongs, judged by its titles alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Home {
    /// It resembles no show the descriptions assembled; titles place it
    /// exactly as they did before descriptions were read.
    Free,
    /// The one show it resembles best.
    Show(usize),
    /// Two shows resemble it equally well: not sure, so it joins neither.
    Torn,
}

/// A union-find over entry or atom indices, path-halving.
struct Unions(Vec<usize>);

impl Unions {
    fn new(n: usize) -> Self {
        Self((0..n).collect())
    }

    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        // The lower index wins, so a root never depends on the order of joins.
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }
}

/// One undirected link between two entries, `a < b`, and who claims whom.
struct Link {
    a: usize,
    b: usize,
    a_claims_b: bool,
    b_claims_a: bool,
}

impl Link {
    /// The other end of the link from `x`, and whether that end claims `x`
    /// one way -- `x` not claiming it back.
    fn one_way_onto(&self, x: usize) -> (usize, bool) {
        if x == self.a {
            (self.b, self.b_claims_a && !self.a_claims_b)
        } else {
            (self.a, self.a_claims_b && !self.b_claims_a)
        }
    }
}

/// Which biconnected component each link lies in (Tarjan, iterative).
///
/// Two neighbours `u` and `w` of `x` stay connected once `x` is removed
/// exactly when the links `{u,x}` and `{w,x}` share a component, which is
/// the question "linked from two separate shows" asks of every video: one
/// pass answers it for all of them, where a search per video would cost a
/// pass each -- and a full-list series has a claimed video for nearly every
/// part.
fn link_blocks(adj: &[Vec<(usize, usize)>], links: usize) -> Vec<usize> {
    let n = adj.len();
    let mut disc = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut block = vec![usize::MAX; links];
    let (mut next_block, mut time) = (0, 0);
    let mut pending: Vec<usize> = Vec::new();
    // Each frame: the vertex, the link it was reached by, the next neighbour.
    let mut frames: Vec<(usize, usize, usize)> = Vec::new();
    for root in 0..n {
        if disc[root] != usize::MAX || adj[root].is_empty() {
            continue;
        }
        disc[root] = time;
        low[root] = time;
        time += 1;
        frames.push((root, usize::MAX, 0));
        while let Some(top) = frames.last_mut() {
            let (v, via) = (top.0, top.1);
            if top.2 < adj[v].len() {
                let (w, k) = adj[v][top.2];
                top.2 += 1;
                if k == via {
                    continue;
                }
                if disc[w] == usize::MAX {
                    pending.push(k);
                    disc[w] = time;
                    low[w] = time;
                    time += 1;
                    frames.push((w, k, 0));
                } else if disc[w] < disc[v] {
                    pending.push(k);
                    low[v] = low[v].min(disc[w]);
                }
                continue;
            }
            frames.pop();
            if let Some(&(u, _, _)) = frames.last() {
                low[u] = low[u].min(low[v]);
                if low[v] >= disc[u] {
                    while let Some(e) = pending.pop() {
                        block[e] = next_block;
                        if e == via {
                            break;
                        }
                    }
                    next_block += 1;
                }
            }
        }
    }
    block
}

/// The description half of the grouping rule, on its own: who claims whom,
/// who is contested, and whose own link survived. Titles play no part, so a
/// reader that only needs to know which videos a description linked
/// ([`description_linked`]) never normalises one.
struct Claims {
    links: Vec<Link>,
    contested: Vec<bool>,
    linked: Vec<bool>,
}

impl Claims {
    fn of(entries: &[Entry], by_id: &HashMap<String, usize>) -> Self {
        let n = entries.len();
        // The claims, deduplicated into one link per pair. A refused video's
        // count for nothing in either direction: the user took it out.
        let mut links: Vec<Link> = Vec::new();
        let mut link_of: HashMap<(usize, usize), usize> = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            if e.refused {
                continue;
            }
            for target in &e.links {
                let Some(&j) = by_id.get(target) else { continue };
                if j == i || entries[j].refused {
                    continue;
                }
                let (a, b) = (i.min(j), i.max(j));
                let k = *link_of.entry((a, b)).or_insert_with(|| {
                    links.push(Link { a, b, a_claims_b: false, b_claims_a: false });
                    links.len() - 1
                });
                if i == a { links[k].a_claims_b = true } else { links[k].b_claims_a = true }
            }
        }
        let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (k, l) in links.iter().enumerate() {
            adj[l.a].push((l.b, k));
            adj[l.b].push((l.a, k));
        }
        let blocks = link_blocks(&adj, links.len());
        // A claimant whose only link is this one -- a star's parts, each
        // naming part one and nothing else -- is no evidence of a show of its
        // own: alone it is connected to nothing, so the lone ones count as
        // one group between them, and only a claimant with links elsewhere
        // brings its block. That is what tells "watch part 1 here" from a
        // plug in another show's description.
        const LONE: usize = usize::MAX;
        let contested: Vec<bool> = (0..n)
            .map(|x| {
                let mut seen: Option<usize> = None;
                adj[x].iter().any(|&(_, k)| {
                    let (u, one_way) = links[k].one_way_onto(x);
                    if !one_way {
                        return false;
                    }
                    let group = if adj[u].len() < 2 { LONE } else { blocks[k] };
                    match seen {
                        None => { seen = Some(group); false }
                        Some(g) => g != group,
                    }
                })
            })
            .collect();

        let mut linked = vec![false; n];
        for l in &links {
            if !contested[l.a] && !contested[l.b] {
                linked[l.a] = true;
                linked[l.b] = true;
            }
        }
        Claims { links, contested, linked }
    }

    /// The links that survive the contest, the ones atoms are built from.
    fn kept(&self) -> impl Iterator<Item = &Link> {
        self.links.iter().filter(|l| !self.contested[l.a] && !self.contested[l.b])
    }
}

/// Every entry a description link of its own puts on a card -- what
/// [`Atoms::linked_ids`] answers, without reading a title: the menu's
/// "Unlink from siblings" and the unlink itself only need this much, and a
/// whole [`Atoms`] (every title normalised, every home matched) for a page of
/// downloads would be the grouped walk's cost paid for one flag.
pub fn description_linked(entries: &[Entry]) -> HashSet<String> {
    let by_id: HashMap<String, usize> =
        entries.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
    let claims = Claims::of(entries, &by_id);
    entries.iter().zip(&claims.linked)
        .filter(|(_, &linked)| linked)
        .map(|(e, _)| e.id.clone())
        .collect()
}

impl Atoms {
    pub fn new(entries: Vec<Entry>) -> Self {
        let n = entries.len();
        let mut by_id = HashMap::with_capacity(n);
        for (i, e) in entries.iter().enumerate() {
            by_id.insert(e.id.clone(), i);
        }

        let claims = Claims::of(&entries, &by_id);
        let mut unions = Unions::new(n);
        for l in claims.kept() {
            unions.join(l.a, l.b);
        }
        let Claims { contested, linked, .. } = claims;
        let mut buckets: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            if let Some(k) = &e.group {
                buckets.entry(k.as_str()).or_default().push(i);
            }
        }
        for members in buckets.values() {
            // A key left holding one live member -- the rest deleted since --
            // is not a group, and honouring it would pin a lone card in place.
            if members.len() < 2 {
                continue;
            }
            for &i in &members[1..] {
                unions.join(members[0], i);
            }
        }

        let mut atom_of = vec![usize::MAX; n];
        let mut atoms: Vec<Vec<usize>> = Vec::new();
        let mut atom_at_root: HashMap<usize, usize> = HashMap::new();
        for i in 0..n {
            let root = unions.find(i);
            let a = *atom_at_root.entry(root).or_insert_with(|| {
                atoms.push(Vec::new());
                atoms.len() - 1
            });
            atom_of[i] = a;
            atoms[a].push(i);
        }

        let (mut ids, mut stems) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (i, e) in entries.into_iter().enumerate() {
            // Folded on the core alone, keeping a marker if either name had one:
            // `Stem::matches` reads the marker only to let a *different* core
            // in, so a marked stem matches everything its unmarked twin does,
            // and the pair is one name. Keyed on the whole `Normalized`, the
            // `Part 1` a first part so often gains once part two is up would
            // make it two names, and a seed that reaches nothing new.
            let mut names: Vec<Stem> = Vec::with_capacity(1 + e.former_titles.len());
            if !(contested[i] || e.refused) {
                for title in std::iter::once(&e.title).chain(&e.former_titles) {
                    let norm = normalize_memo(title);
                    match names.iter_mut().find(|s| s.norm.core == norm.core) {
                        Some(same) => same.norm.had_marker |= norm.had_marker,
                        None => names.push(Stem::new(norm)),
                    }
                }
            }
            // An empty stem with no marker matches no title at all (see
            // `Stem::matches`), so a rename to nothing but emoji is not a
            // second name either. Before former titles this was never more
            // than one inert stem per untitled video; dropping it changes no
            // match.
            names.retain(|s| !s.norm.core.is_empty() || s.norm.had_marker);
            stems.push(names);
            ids.push(e.id);
        }

        let mut atoms_out = Self {
            ids,
            stems,
            atom_of,
            atoms,
            by_id,
            show: Vec::new(),
            home: Vec::new(),
            linked,
        };
        atoms_out.place_shows();
        atoms_out
    }

    /// Settles [`Atoms::show`] and [`Atoms::home`]: backed atoms sharing an
    /// identical stem are one show, and every other atom finds the one show
    /// its names match best, if any.
    fn place_shows(&mut self) {
        let count = self.atoms.len();
        let backed: Vec<bool> = self.atoms.iter()
            .map(|members| members.iter().any(|&i| self.linked[i]))
            .collect();
        let mut shows = Unions::new(count);
        let mut by_core: HashMap<&str, usize> = HashMap::new();
        for a in (0..count).filter(|&a| backed[a]) {
            for &i in &self.atoms[a] {
                for name in &self.stems[i] {
                    if name.norm.core.is_empty() {
                        continue;
                    }
                    match by_core.get(name.norm.core.as_str()) {
                        Some(&b) => shows.join(a, b),
                        None => { by_core.insert(&name.norm.core, a); }
                    }
                }
            }
        }
        let show: Vec<Option<usize>> =
            (0..count).map(|a| backed[a].then(|| shows.find(a))).collect();

        let any_backed = backed.contains(&true);
        let home: Vec<Home> = (0..count)
            .map(|a| {
                if backed[a] || !any_backed {
                    return Home::Free;
                }
                let names = || self.atoms[a].iter().flat_map(|&i| &self.stems[i]);
                let pick = |found: HashSet<usize>| match found.len() {
                    0 => None,
                    1 => found.into_iter().next().map(Home::Show),
                    _ => Some(Home::Torn),
                };
                let exact: HashSet<usize> = names()
                    .filter(|s| !s.norm.core.is_empty())
                    .filter_map(|s| by_core.get(s.norm.core.as_str()))
                    .filter_map(|&b| show[b])
                    .collect();
                if let Some(h) = pick(exact) {
                    return h;
                }
                let loose: HashSet<usize> = (0..count)
                    .filter(|&b| backed[b])
                    .filter(|&b| {
                        names().any(|s| {
                            self.atoms[b].iter().any(|&j| self.stems[j].iter().any(|t| s.matches(t)))
                        })
                    })
                    .filter_map(|b| show[b])
                    .collect();
                pick(loose).unwrap_or(Home::Free)
            })
            .collect();
        self.show = show;
        self.home = home;
    }

    /// Every video a description link of its own put on its card -- what the
    /// menu's "Unlink from siblings" can take back. A contested video is not
    /// among them, nor one the user already unlinked.
    pub fn linked_ids(&self) -> HashSet<&str> {
        (0..self.ids.len())
            .filter(|&i| self.linked[i])
            .map(|i| self.ids[i].as_str())
            .collect()
    }

    /// Whether an unbacked atom may join a card whose show is `show`: only
    /// its own show's, or -- while its titles resemble no show at all -- any.
    fn may_join(&self, atom: usize, show: Option<usize>) -> bool {
        match self.home[atom] {
            Home::Free => true,
            Home::Show(s) => show == Some(s),
            Home::Torn => show.is_none(),
        }
    }

    /// Ids of every video belonging on the card `anchor` leads. The anchor
    /// comes first -- callers treat it as the leader -- and the rest follow in
    /// entry order, so the answer never depends on how the atoms happened to be
    /// bucketed.
    ///
    /// Empty when the anchor is not among the entries at all, which is not the
    /// same as a video with no siblings: that one comes back alone.
    pub fn group_led_by(&self, anchor: &str) -> Vec<&str> {
        let Some(&ai) = self.by_id.get(anchor) else { return Vec::new() };
        let home = self.atom_of[ai];

        let mut joined = vec![false; self.atoms.len()];
        joined[home] = true;
        // Which atoms' titles seed the search: the leader's, plus every
        // hand-marked atom drawn in after it. Marking a renamed part records
        // *both* its names, and both keep working from then on -- so pulling in
        // that pair has to bring what its other title reaches, or the series it
        // was marked to join would still arrive in pieces.
        //
        // A renamed video is the same case with YouTube doing the vouching,
        // with one difference: it seeds with its *other* names, never the ones
        // it joined through. Those it shares with what was already here, and
        // seeding with them is exactly what a one-name joiner is refused --
        // were it allowed, a rename to anything at all would let the old name
        // start pulling in titles it never reached before the rename. So a
        // part joining through its old name brings what its new name reaches
        // (a later upload under the new name), and one joining through its new
        // name brings what its old name reaches (the parts uploaded before),
        // and a rename changes nothing else about any card.
        //
        // A singleton with one name that joins adds nothing. That is the
        // ceiling: only names someone vouched for can widen a group, so one
        // loose fuzzy match cannot cascade through a channel.
        let mut seeds = vec![Seed { atom: home, spent: Vec::new() }];
        // The show the card stands for, when descriptions assembled one: the
        // leader's own, or the one its titles call home. Every backed atom of
        // it is on the card from the start, and seeds; no other backed atom
        // ever joins by title, and an unbacked one only if this is its home.
        let show = self.show[home].or(match self.home[home] {
            Home::Show(s) => Some(s),
            _ => None,
        });
        if let Some(s) = show {
            for a in 0..self.atoms.len() {
                if !joined[a] && self.show[a] == Some(s) {
                    joined[a] = true;
                    seeds.push(Seed { atom: a, spent: Vec::new() });
                }
            }
        }
        let mut next = 0;
        while next < seeds.len() {
            let seed = seeds[next].clone();
            next += 1;
            for a in 0..self.atoms.len() {
                if joined[a]
                    || self.show[a].is_some()
                    || !self.may_join(a, show)
                    || !self.seed_matches(&seed, a)
                {
                    continue;
                }
                joined[a] = true;
                if self.atoms[a].len() > 1 {
                    seeds.push(Seed { atom: a, spent: Vec::new() });
                    continue;
                }
                let names = &self.stems[self.atoms[a][0]];
                if names.len() > 1 {
                    let spent: Vec<bool> = names
                        .iter()
                        .map(|name| self.live_names(&seed).any(|s| s.matches(name)))
                        .collect();
                    if spent.contains(&false) {
                        seeds.push(Seed { atom: a, spent });
                    }
                }
            }
        }

        let mut out = vec![self.ids[ai].as_str()];
        for i in 0..self.ids.len() {
            if i != ai && joined[self.atom_of[i]] {
                out.push(self.ids[i].as_str());
            }
        }
        out
    }

    /// The names a seed searches with: every name of every video in its atom,
    /// less those a renamed video joined through.
    fn live_names<'s>(&'s self, seed: &'s Seed) -> impl Iterator<Item = &'s Stem> + 's {
        self.atoms[seed.atom].iter().flat_map(move |&i| {
            self.stems[i]
                .iter()
                .enumerate()
                .filter(move |(k, _)| !seed.spent.get(*k).copied().unwrap_or(false))
                .map(|(_, stem)| stem)
        })
    }

    /// Whether any name the seed searches with reads as a part of the same
    /// upload as any name in the atom. The atom's side is compared whole: a
    /// manual group's titles are precisely the extra seeds the user supplied,
    /// and a renamed video's former names are the ones YouTube no longer shows.
    fn seed_matches(&self, seed: &Seed, atom: usize) -> bool {
        self.live_names(seed).any(|s| {
            self.atoms[atom].iter().any(|&j| self.stems[j].iter().any(|name| s.matches(name)))
        })
    }
}

/// The cards of one or more channels: each channel's [`Atoms`], matched on its
/// own exactly as if the others were not there, and joined only where the user
/// marked videos on different channels siblings by hand.
///
/// A creator who moves a series to a second channel leaves two cards no title
/// rule should weld -- two channels sharing a title is usually a coincidence.
/// So titles and descriptions never cross a channel; a shared hand-made key
/// does, and it brings the whole card of the video that carries it. That is
/// what lets a later part on either channel land on the joined card: it joins
/// its own channel's half as it always did.
///
/// With no key spanning two channels this is each channel's `Atoms`, verbatim.
pub struct Cards {
    channels: Vec<Atoms>,
    /// Which of `channels` each video is on.
    channel_of: HashMap<String, usize>,
    /// Per key held on more than one channel, one video holding it on each.
    /// One is enough: those sharing a key on one channel are one atom.
    bridges: Vec<Vec<(usize, String)>>,
    /// The bridge each video holding such a key belongs to.
    bridge_of: HashMap<String, usize>,
}

impl Cards {
    /// `channels` holds one channel's entries each.
    pub fn new(channels: Vec<Vec<Entry>>) -> Self {
        let mut channel_of = HashMap::new();
        let mut holders: HashMap<String, Vec<(usize, String)>> = HashMap::new();
        for (c, entries) in channels.iter().enumerate() {
            for e in entries {
                channel_of.insert(e.id.clone(), c);
                if let Some(key) = &e.group {
                    holders.entry(key.clone()).or_default().push((c, e.id.clone()));
                }
            }
        }
        let (mut bridges, mut bridge_of) = (Vec::new(), HashMap::new());
        for mut held in holders.into_values() {
            // Pushed a channel at a time, so the channels are in order.
            if held.first().map(|h| h.0) == held.last().map(|h| h.0) { continue; }
            bridge_of.extend(held.iter().map(|(_, id)| (id.clone(), bridges.len())));
            held.dedup_by_key(|h| h.0);
            bridges.push(held);
        }
        Self {
            channels: channels.into_iter().map(Atoms::new).collect(),
            channel_of,
            bridges,
            bridge_of,
        }
    }

    /// [`Atoms::linked_ids`] over every channel.
    pub fn linked_ids(&self) -> HashSet<&str> {
        self.channels.iter().flat_map(Atoms::linked_ids).collect()
    }

    /// [`Atoms::group_led_by`], with the cards on other channels a hand mark
    /// joins to it. The anchor still comes first, then the rest of its own
    /// channel's card.
    pub fn group_led_by(&self, anchor: &str) -> Vec<&str> {
        let Some(&c) = self.channel_of.get(anchor) else { return Vec::new() };
        let mut card = self.channels[c].group_led_by(anchor);
        if self.bridges.is_empty() { return card; }

        let mut on_card: HashSet<&str> = card.iter().copied().collect();
        let mut crossed = vec![false; self.bridges.len()];
        let mut next = 0;
        // Grows as it goes: a card brought in can hold a bridge of its own, to
        // a third channel.
        while next < card.len() {
            let bridge = self.bridge_of.get(card[next]);
            next += 1;
            let Some(&b) = bridge else { continue };
            if std::mem::replace(&mut crossed[b], true) { continue; }
            // The anchor's own channel too: a marked video's titles seed there,
            // as a marked atom's do, so the card is the same from either side.
            for (c, id) in &self.bridges[b] {
                for m in self.channels[*c].group_led_by(id) {
                    if on_card.insert(m) { card.push(m); }
                }
            }
        }
        card
    }
}

/// An atom [`Atoms::group_led_by`] searches from.
#[derive(Clone)]
struct Seed {
    atom: usize,
    /// For a renamed video drawn in, which of its names (by index into its
    /// stems) it joined through and so does not seed with. Empty for the
    /// leader's atom and a hand-marked one, which seed with every name.
    spent: Vec<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sib(a: &str, b: &str) -> bool {
        is_sibling(&normalize(a), &normalize(b))
    }

    #[test]
    fn an_unchanged_title_uploaded_twice_is_a_sibling() {
        // The plainest case: the channel numbers nothing at all.
        assert!(sib("The Blackwood Tapes", "The Blackwood Tapes"));
    }

    #[test]
    fn a_prepended_number_is_stripped() {
        assert!(sib("(2) The Blackwood Tapes", "The Blackwood Tapes"));
        assert!(sib("(2) The Blackwood Tapes", "(7) The Blackwood Tapes"));
        assert!(sib("[3] The Blackwood Tapes", "The Blackwood Tapes"));
    }

    #[test]
    fn an_appended_marker_is_stripped() {
        assert!(sib("The Blackwood Tapes - Part 7", "The Blackwood Tapes"));
        assert!(sib("The Blackwood Tapes Part 7", "The Blackwood Tapes Part 1"));
        assert!(sib("The Blackwood Tapes (Part 7)", "The Blackwood Tapes"));
    }

    #[test]
    fn the_common_keyword_spellings_are_all_markers() {
        for marked in [
            "The Blackwood Tapes pt 2",
            "The Blackwood Tapes pt. 2",
            "The Blackwood Tapes Pt.2",
            "The Blackwood Tapes ep 2",
            "The Blackwood Tapes Ep. 2",
            "The Blackwood Tapes Episode 2",
            "The Blackwood Tapes Chapter 2",
            "The Blackwood Tapes Ch. 2",
            "The Blackwood Tapes Vol 2",
            "The Blackwood Tapes Volume 2",
            "The Blackwood Tapes Book 2",
        ] {
            assert!(sib(marked, "The Blackwood Tapes"), "{marked}");
        }
    }

    #[test]
    fn a_hash_number_is_a_marker() {
        assert!(sib("The Blackwood Tapes #4", "The Blackwood Tapes"));
        assert!(sib("#4 The Blackwood Tapes", "The Blackwood Tapes"));
    }

    #[test]
    fn a_count_of_total_is_a_marker() {
        assert!(sib("The Blackwood Tapes 2 of 7", "The Blackwood Tapes"));
        assert!(sib("The Blackwood Tapes (2/7)", "The Blackwood Tapes"));
        assert!(sib("The Blackwood Tapes Part 2 of 7", "The Blackwood Tapes"));
    }

    #[test]
    fn a_spelled_out_part_number_is_a_marker() {
        assert!(sib("The Blackwood Tapes Part Two", "The Blackwood Tapes"));
        assert!(sib("The Blackwood Tapes, Part Thirteen", "The Blackwood Tapes"));
    }

    #[test]
    fn a_roman_part_number_is_a_marker() {
        assert!(sib("The Blackwood Tapes Part III", "The Blackwood Tapes"));
        assert!(sib("The Blackwood Tapes (IV)", "The Blackwood Tapes"));
    }

    #[test]
    fn a_leading_number_with_a_separator_is_a_marker() {
        assert!(sib("2 - The Blackwood Tapes", "The Blackwood Tapes"));
        assert!(sib("2. The Blackwood Tapes", "The Blackwood Tapes"));
        assert!(sib("2) The Blackwood Tapes", "The Blackwood Tapes"));
    }

    #[test]
    fn a_trailing_bare_number_is_a_marker() {
        assert!(sib("The Blackwood Tapes 2", "The Blackwood Tapes"));
        assert!(sib("The Blackwood Tapes - 2", "The Blackwood Tapes"));
    }

    #[test]
    fn punctuation_and_case_do_not_separate_siblings() {
        assert!(sib("THE BLACKWOOD TAPES!", "the blackwood tapes"));
        assert!(sib("The Blackwood Tapes: Part 2", "The  Blackwood   Tapes"));
    }

    #[test]
    fn a_marked_series_matches_across_different_subtitles() {
        // The common shape: a shared stem, a part marker, then a per-part
        // subtitle that differs every time.
        assert!(sib(
            "The Blackwood Tapes Part 1: The Arrival",
            "The Blackwood Tapes Part 2: The Cellar",
        ));
    }

    #[test]
    fn an_unmarked_first_part_still_matches_a_marked_one() {
        // Part one very often carries no number at all.
        assert!(sib(
            "The Blackwood Tapes: The Arrival",
            "The Blackwood Tapes Part 2: The Cellar",
        ));
    }

    #[test]
    fn an_anthology_with_a_shared_show_name_is_not_a_series() {
        // No part marker anywhere, so a shared opening is just branding.
        assert!(!sib("Creepy Tales: The Diner", "Creepy Tales: The Manor"));
    }

    #[test]
    fn a_short_shared_opening_is_not_enough() {
        // Two words shared, but they cover less than the stem should.
        assert!(!sib(
            "Top 10 Horror Stories Part 1",
            "Top 10 Comedy Stories Part 1",
        ));
    }

    #[test]
    fn different_stories_with_the_same_marker_are_not_siblings() {
        assert!(!sib("The Blackwood Tapes Part 1", "The Ashford Letters Part 1"));
    }

    #[test]
    fn unrelated_titles_are_not_siblings() {
        assert!(!sib("How to Bake Bread", "How to Bake Cakes"));
        assert!(!sib("The Blackwood Tapes", "Something Else Entirely"));
    }

    #[test]
    fn a_title_that_is_only_a_part_number_matches_its_own_kind() {
        assert!(sib("(1)", "(2)"));
        // ...but an untitled video is not everyone's sibling.
        assert!(!sib("", ""));
        assert!(!sib("", "(2)"));
    }

    /// Prints what the matcher would actually do to the real library, so the
    /// thresholds above can be judged against real titles rather than invented
    /// ones. Read-only, and opt-in:
    ///
    ///     cargo test cluster_the_real_library -- --ignored --nocapture
    ///
    /// Set `MYTUBE_DB` to point at a copy if the app is running, since SQLite
    /// cannot open a live WAL database read-only.
    #[test]
    #[ignore = "reads the real library"]
    fn cluster_the_real_library() {
        let path = std::env::var("MYTUBE_DB").map(std::path::PathBuf::from).unwrap_or_else(|_| {
            dirs::config_dir().unwrap().join("mytube").join("mytube.db")
        });
        let conn = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("library opens");

        let mut st = conn
            .prepare(
                "SELECT c.title, v.title FROM videos v
                 JOIN channels c ON c.id = v.channel_id
                 WHERE v.status='ready' ORDER BY c.title, v.id",
            )
            .unwrap();
        let mut by_channel: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap();
        for row in rows {
            let (channel, title) = row.unwrap();
            by_channel.entry(channel).or_default().push(title);
        }

        let (mut videos, mut grouped, mut groups, mut fuzzy_groups) = (0usize, 0usize, 0usize, 0usize);
        let mut missed: Vec<String> = Vec::new();
        let mut seen: std::collections::HashSet<Vec<usize>> = Default::default();
        for (channel, titles) in &by_channel {
            videos += titles.len();
            let stems: Vec<Normalized> = titles.iter().map(|t| normalize(t)).collect();
            for i in 0..stems.len() {
                // Exactly what the feature does: one anchor against the channel.
                let set: Vec<usize> = (0..stems.len())
                    .filter(|&j| is_sibling(&stems[i], &stems[j]))
                    .collect();
                if set.len() < 2 {
                    // A marked title with no siblings is a miss worth eyeballing.
                    if stems[i].had_marker {
                        missed.push(format!("[{channel}] {}", titles[i]));
                    }
                    continue;
                }
                if !seen.insert(set.clone()) {
                    continue;
                }
                groups += 1;
                grouped += set.len();
                // Groups whose cores differ leaned on the fuzzy prefix rule --
                // the only rule that can invent a series that is not there.
                let fuzzy = set.iter().any(|&j| stems[j].core != stems[i].core);
                if fuzzy { fuzzy_groups += 1; }
                println!("\n[{channel}] {} parts{}", set.len(), if fuzzy { "  (fuzzy)" } else { "" });
                for j in set {
                    println!("    {}", titles[j]);
                }
            }
        }
        println!("\n=== marked but unmatched ({}) ===", missed.len());
        for m in &missed {
            println!("    {m}");
        }
        println!(
            "\n=== {groups} series ({fuzzy_groups} needing the fuzzy rule) across {} channels; \
             {grouped} of {videos} videos grouped ===",
            by_channel.len()
        );
    }

    #[test]
    fn a_series_name_is_what_the_parts_share() {
        assert_eq!(
            display_stem(&["The Blackwood Tapes", "The Blackwood Tapes - Part 7"]).as_deref(),
            Some("The Blackwood Tapes"),
        );
        assert_eq!(
            display_stem(&["(2) The Blackwood Tapes", "(7) The Blackwood Tapes"]).as_deref(),
            Some("The Blackwood Tapes"),
        );
    }

    #[test]
    fn a_series_name_stops_where_the_marker_stood() {
        // Per-part subtitles differ, so the name is the opening they share --
        // not `The Blackwood Tapes : The`, which is where a plain longest
        // common prefix would land, both parts happening to open with "The".
        assert_eq!(
            display_stem(&[
                "The Blackwood Tapes Part 1: The Arrival",
                "The Blackwood Tapes Part 2: The Cellar",
            ])
            .as_deref(),
            Some("The Blackwood Tapes"),
        );
    }

    #[test]
    fn punctuation_inside_a_shared_name_is_part_of_it() {
        // Every part strips to the same title, so nothing here came from a
        // marker and the separator is the channel's own.
        assert_eq!(
            display_stem(&["Hardcore | The Blackwood Tapes 1", "Hardcore | The Blackwood Tapes 2"])
                .as_deref(),
            Some("Hardcore | The Blackwood Tapes"),
        );
    }

    #[test]
    fn a_series_name_keeps_the_first_titles_casing() {
        assert_eq!(
            display_stem(&["THE BLACKWOOD TAPES Part 2", "The Blackwood Tapes"]).as_deref(),
            Some("THE BLACKWOOD TAPES"),
        );
    }

    #[test]
    fn parts_that_are_nothing_but_a_number_have_no_name() {
        assert_eq!(display_stem(&["(1)", "(2)"]), None);
        assert_eq!(display_stem(&[]), None);
    }

    #[test]
    fn a_range_of_parts_is_one_marker() {
        // Real titles: `... Mountain 1—3`, `Chapter 122-123 | ...`, `Recap part 1+2`.
        assert_eq!(normalize("The Blackwood Tapes 1\u{2014}3").core, "the blackwood tapes");
        assert_eq!(normalize("The Blackwood Tapes 1-2").core, "the blackwood tapes");
        assert_eq!(normalize("Chapter 122-123 | The Secret").core, "the secret");
        assert_eq!(normalize("The Blackwood Tapes part 1+2").core, "the blackwood tapes");
    }

    #[test]
    fn an_idiom_that_looks_like_a_fraction_is_not_a_marker() {
        // `24/7` and `100/100` are prose. A part marker counts up: 2 of 7.
        assert!(!normalize("My Skeletons Farm 24/7 to Build an Empire").had_marker);
        assert!(!normalize("His System Gave Him 100/100 Laning").had_marker);
        assert!(normalize("The Blackwood Tapes 2/7").had_marker);
    }

    #[test]
    fn a_hash_number_counts_only_at_either_end() {
        assert!(normalize("#4 The Blackwood Tapes").had_marker);
        assert!(normalize("The Blackwood Tapes #4").had_marker);
        // Mid-title it is a ranking, not a part: `Became The #1 Genius`.
        assert!(!normalize("The Worst Student Became The #1 Genius Overnight").had_marker);
    }

    #[test]
    fn a_marker_records_that_it_was_found() {
        assert!(normalize("The Blackwood Tapes Part 2").had_marker);
        assert!(!normalize("The Blackwood Tapes").had_marker);
    }

    #[test]
    fn the_core_is_the_stem_without_the_marker() {
        assert_eq!(normalize("(2) The Blackwood Tapes!").core, "the blackwood tapes");
    }

    /* ---------------- atoms: what a manual mark changes ---------------- */

    /// `(id, title, manual group key)`.
    type Row<'a> = (&'a str, &'a str, Option<&'a str>);

    fn led_by(rows: &[Row], anchor: &str) -> Vec<String> {
        let named: Vec<Named> =
            rows.iter().map(|(id, title, group)| (*id, vec![*title], *group)).collect();
        renamed_led_by(&named, anchor)
    }

    /// `(id, every name it carried with the current title first, manual group key)`.
    type Named<'a> = (&'a str, Vec<&'a str>, Option<&'a str>);

    /// [`led_by`] for rows that may have been renamed.
    fn renamed_led_by(rows: &[Named], anchor: &str) -> Vec<String> {
        let entries = rows
            .iter()
            .map(|(id, names, group)| Entry {
                id: (*id).into(),
                title: names[0].into(),
                former_titles: names[1..].iter().map(|t| t.to_string()).collect(),
                group: group.map(str::to_string),
                ..Entry::default()
            })
            .collect();
        let mut got: Vec<String> =
            Atoms::new(entries).group_led_by(anchor).into_iter().map(String::from).collect();
        // The anchor leads; the rest are a set as far as the callers care.
        if !got.is_empty() {
            got[1..].sort();
        }
        got
    }

    #[test]
    fn without_any_marks_a_group_is_what_the_titles_share() {
        let rows: &[Row] = &[
            ("a", "The Blackwood Tapes", None),
            ("b", "The Blackwood Tapes Part 2", None),
            ("c", "Something Else Entirely", None),
        ];
        assert_eq!(led_by(rows, "a"), ["a", "b"]);
        assert_eq!(led_by(rows, "c"), ["c"]);
    }

    #[test]
    fn a_hand_marked_pair_groups_though_the_titles_share_nothing() {
        // The case the whole feature exists for: a follow-up renamed to chase
        // the algorithm, which no amount of pattern tuning could ever join.
        let rows: &[Row] = &[
            ("p3", "The Blackwood Tapes Pt 3", Some("g1")),
            ("ec", "EVERYTHING CHANGED", Some("g1")),
        ];
        assert_eq!(led_by(rows, "p3"), ["p3", "ec"]);
        assert_eq!(led_by(rows, "ec"), ["ec", "p3"]);
    }

    #[test]
    fn every_marked_title_seeds_the_automatic_matcher() {
        // `w2` matches neither the anchor nor the anchor's own title -- only the
        // other title in its atom -- and still joins. That is the point of
        // marking: the name you recorded keeps working on its own afterwards.
        let rows: &[Row] = &[
            ("p3", "The Blackwood Tapes Pt 3", Some("g1")),
            ("w1", "Whispers In The Dark", Some("g1")),
            ("w2", "Whispers In The Dark Part 2", None),
        ];
        assert_eq!(led_by(rows, "p3"), ["p3", "w1", "w2"]);
    }

    #[test]
    fn an_auto_joined_title_does_not_seed_further_matches() {
        // `b` joins through the marked title `a`. `c` matches `b` but not `a`,
        // and stays out: only what was marked by hand widens the net, so one
        // loose match cannot cascade through a channel.
        let rows: &[Row] = &[
            ("a", "Nightfall Ashen Court Chronicle Reborn Again", Some("g1")),
            ("z", "An Unrelated Title", Some("g1")),
            ("b", "Nightfall Ashen Court Part 2", None),
            ("c", "Nightfall Ashen Court Of Dawn And Dusk Part 4", None),
        ];
        assert!(is_sibling(
            &normalize("Nightfall Ashen Court Part 2"),
            &normalize("Nightfall Ashen Court Of Dawn And Dusk Part 4"),
        ));
        assert_eq!(led_by(rows, "a"), ["a", "b", "z"]);
    }

    #[test]
    fn a_marked_atom_drawn_in_keeps_seeding() {
        // The realistic shape: parts 1 and 2 match each other, part 2 was
        // marked with the renamed part 3, and part 4 arrived under the new name.
        // Whichever end leads, one card has to hold all four -- a mark that
        // still left the series in pieces would not have done its job.
        let rows: &[Row] = &[
            ("p1", "The Blackwood Tapes", None),
            ("p2", "The Blackwood Tapes Part 2", Some("g1")),
            ("ec", "EVERYTHING CHANGED", Some("g1")),
            ("ec2", "EVERYTHING CHANGED Part 2", None),
        ];
        assert_eq!(led_by(rows, "ec2"), ["ec2", "ec", "p1", "p2"]);
        assert_eq!(led_by(rows, "p1"), ["p1", "ec", "ec2", "p2"]);
    }

    #[test]
    fn a_matched_atom_joins_whole() {
        // `b` matches the anchor and `x` does not, but they were marked
        // together -- so `x` comes too. A manual link promises those two share
        // a card, and half a promise is worse than none.
        let rows: &[Row] = &[
            ("a", "The Blackwood Tapes", None),
            ("b", "The Blackwood Tapes Part 2", Some("g1")),
            ("x", "Nothing Like The Others", Some("g1")),
        ];
        assert_eq!(led_by(rows, "a"), ["a", "b", "x"]);
    }

    #[test]
    fn a_key_left_with_one_member_is_not_a_group() {
        // Its siblings deleted since. The row must fall back to plain title
        // matching rather than sitting pinned to a group of one.
        let rows: &[Row] = &[
            ("a", "The Blackwood Tapes", Some("g1")),
            ("b", "The Blackwood Tapes Part 2", None),
        ];
        assert_eq!(led_by(rows, "a"), ["a", "b"]);
    }

    #[test]
    fn an_anchor_that_is_not_here_has_no_group() {
        assert!(led_by(&[("a", "The Blackwood Tapes", None)], "nope").is_empty());
    }

    /* ---------------- former titles: a rename keeps its bonds ---------------- */

    #[test]
    fn a_part_renamed_to_clickbait_stays_on_its_card() {
        // The rename that used to drop a part off its series: nothing in
        // `EVERYTHING CHANGED` reaches the other parts, and nothing has to,
        // because the name it was uploaded under still does. Whichever part
        // leads, the card is the same three.
        assert!(!sib("EVERYTHING CHANGED", "The Blackwood Tapes"));
        let rows: &[Named] = &[
            ("p1", vec!["The Blackwood Tapes"], None),
            ("p2", vec!["EVERYTHING CHANGED", "The Blackwood Tapes Part 2"], None),
            ("p3", vec!["The Blackwood Tapes Part 3"], None),
            ("x", vec!["Something Else Entirely"], None),
        ];
        assert_eq!(renamed_led_by(rows, "p1"), ["p1", "p2", "p3"]);
        assert_eq!(renamed_led_by(rows, "p2"), ["p2", "p1", "p3"]);
        assert_eq!(renamed_led_by(rows, "p3"), ["p3", "p1", "p2"]);
    }

    #[test]
    fn a_part_uploaded_under_the_new_name_brings_the_whole_series() {
        // `a_marked_atom_drawn_in_keeps_seeding` without the mark: YouTube
        // vouches that both names are one video, so the renamed part seeds
        // with both and the follow-up under the new name finds its way to part
        // one -- from either end of the chain.
        let rows: &[Named] = &[
            ("p1", vec!["The Blackwood Tapes"], None),
            ("p2", vec!["EVERYTHING CHANGED", "The Blackwood Tapes Part 2"], None),
            ("ec2", vec!["EVERYTHING CHANGED Part 2"], None),
        ];
        assert!(!sib("EVERYTHING CHANGED Part 2", "The Blackwood Tapes"));
        assert_eq!(renamed_led_by(rows, "ec2"), ["ec2", "p1", "p2"]);
        assert_eq!(renamed_led_by(rows, "p1"), ["p1", "ec2", "p2"]);
    }

    #[test]
    fn every_name_the_leader_carried_seeds() {
        // Renamed twice. Its current title reaches nothing, its first name
        // reaches the parts it was uploaded beside, and the name it wore in
        // between reaches a follow-up uploaded while it wore it.
        let rows: &[Named] = &[
            ("p3", vec!["SHOCKING", "EVERYTHING CHANGED", "The Blackwood Tapes Pt 3"], None),
            ("p1", vec!["The Blackwood Tapes"], None),
            ("p2", vec!["The Blackwood Tapes Part 2"], None),
            ("ec2", vec!["EVERYTHING CHANGED Part 2"], None),
            ("x", vec!["Something Else Entirely"], None),
        ];
        assert_eq!(renamed_led_by(rows, "p3"), ["p3", "ec2", "p1", "p2"]);
    }

    #[test]
    fn a_cosmetic_rename_does_not_seed_further_matches() {
        // `an_auto_joined_title_does_not_seed_further_matches` with `b`
        // re-cased and re-punctuated since upload. Both names normalise alike,
        // so `b` still has one name, and one name that joins seeds nothing.
        let rows: &[Named] = &[
            ("a", vec!["Nightfall Ashen Court Chronicle Reborn Again"], Some("g1")),
            ("z", vec!["An Unrelated Title"], Some("g1")),
            ("b", vec!["NIGHTFALL ASHEN COURT, PART 2!", "Nightfall Ashen Court Part 2"], None),
            ("c", vec!["Nightfall Ashen Court Of Dawn And Dusk Part 4"], None),
        ];
        assert_eq!(renamed_led_by(rows, "a"), ["a", "b", "z"]);
    }

    #[test]
    fn numbering_a_part_after_the_fact_is_not_a_second_name() {
        // Part one gets its `Part 1` once part two exists. Same stem, one with
        // a marker and one without -- and a marked stem already matches
        // everything its unmarked twin does, so the old name adds nothing to
        // match on. Counted as a second name it would make `b` a seed all the
        // same, and `c`, which matches only `b`, would cascade in past the
        // ceiling.
        let rows: &[Named] = &[
            ("a", vec!["Nightfall Ashen Court Chronicle Reborn Again"], Some("g1")),
            ("z", vec!["An Unrelated Title"], Some("g1")),
            ("b", vec!["Nightfall Ashen Court Part 1", "Nightfall Ashen Court"], None),
            ("c", vec!["Nightfall Ashen Court Of Dawn And Dusk Part 4"], None),
        ];
        assert!(sib(
            "Nightfall Ashen Court Part 1",
            "Nightfall Ashen Court Of Dawn And Dusk Part 4",
        ));
        assert!(!sib(
            "Nightfall Ashen Court Chronicle Reborn Again",
            "Nightfall Ashen Court Of Dawn And Dusk Part 4",
        ));
        assert_eq!(renamed_led_by(rows, "a"), ["a", "b", "z"]);
        // ...and the other way round, the marker dropped by the rename.
        let rows: &[Named] = &[
            ("a", vec!["Nightfall Ashen Court Chronicle Reborn Again"], Some("g1")),
            ("z", vec!["An Unrelated Title"], Some("g1")),
            ("b", vec!["Nightfall Ashen Court", "Nightfall Ashen Court Part 1"], None),
            ("c", vec!["Nightfall Ashen Court Of Dawn And Dusk Part 4"], None),
        ];
        assert_eq!(renamed_led_by(rows, "a"), ["a", "b", "z"]);
    }

    #[test]
    fn a_name_with_nothing_to_match_on_is_not_a_second_name() {
        // Renamed to nothing but emoji, which normalise to an empty, unmarked
        // stem that matches no title at all. `b` keeps its old name to match
        // on -- it still joins -- but it has one name that can match anything,
        // so like any one-name joiner it seeds nothing.
        let rows: &[Named] = &[
            ("a", vec!["Nightfall Ashen Court Chronicle Reborn Again"], Some("g1")),
            ("z", vec!["An Unrelated Title"], Some("g1")),
            ("b", vec!["\u{1f631}\u{1f631}\u{1f631}", "Nightfall Ashen Court Part 2"], None),
            ("c", vec!["Nightfall Ashen Court Of Dawn And Dusk Part 4"], None),
        ];
        assert_eq!(renamed_led_by(rows, "a"), ["a", "b", "z"]);
        assert_eq!(renamed_led_by(rows, "b"), ["b", "a", "c", "z"]);
    }

    #[test]
    fn a_one_name_joiner_still_seeds_nothing_past_a_renamed_part() {
        // `r` is renamed, so it seeds, and `b` joins through its new name. `c`
        // matches `b` -- `b` carries a marker, `r`'s new name does not -- and
        // nothing else; `b` has one name, so `c` stays out. A renamed part
        // widens the net by its own names and not one step further.
        let rows: &[Named] = &[
            ("a", vec!["The Blackwood Tapes"], None),
            ("r", vec!["EVERYTHING CHANGED", "The Blackwood Tapes Part 2"], None),
            ("b", vec!["Everything Changed Part 2"], None),
            ("c", vec!["Everything Changed Forever"], None),
        ];
        assert!(sib("Everything Changed Part 2", "Everything Changed Forever"));
        assert!(!sib("EVERYTHING CHANGED", "Everything Changed Forever"));
        assert_eq!(renamed_led_by(rows, "a"), ["a", "b", "r"]);
    }

    #[test]
    fn a_renamed_part_does_not_seed_with_the_name_it_joined_through() {
        // `a` reaches `b` only through `b`'s old name, which also reaches `c`
        // while `a`'s own title does not. Before the rename `b` was a one-name
        // joiner and `c` stayed out; renaming `b` to something matching nothing
        // must not change that -- the old name it joined through is spent, and
        // the new one reaches nothing. Seeding with every name would let any
        // rename at all turn an old title into a seed.
        let rows: &[Named] = &[
            ("a", vec!["Nightfall Ashen Court Chronicle Reborn Again"], None),
            ("b", vec!["SHOCKING REVEAL", "Nightfall Ashen Court Part 2"], None),
            ("c", vec!["Nightfall Ashen Court Of Dawn And Dusk Part 4"], None),
        ];
        assert!(sib("Nightfall Ashen Court Part 2", "Nightfall Ashen Court Of Dawn And Dusk Part 4"));
        assert!(!sib(
            "Nightfall Ashen Court Chronicle Reborn Again",
            "Nightfall Ashen Court Of Dawn And Dusk Part 4",
        ));
        assert_eq!(renamed_led_by(rows, "a"), ["a", "b"]);

        // Unrenamed, the same rows group exactly the same way.
        let before: &[Named] = &[
            ("a", vec!["Nightfall Ashen Court Chronicle Reborn Again"], None),
            ("b", vec!["Nightfall Ashen Court Part 2"], None),
            ("c", vec!["Nightfall Ashen Court Of Dawn And Dusk Part 4"], None),
        ];
        assert_eq!(renamed_led_by(before, "a"), ["a", "b"]);
    }

    #[test]
    fn a_renamed_part_in_a_marked_atom_seeds_with_every_name() {
        // `p1` reaches the atom only through `p2`'s old name; the atom still
        // arrives whole, and then seeds with every name of every member: `p2`'s
        // new one brings `ec2`, `x`'s brings `w2`.
        let rows: &[Named] = &[
            ("p1", vec!["The Blackwood Tapes"], None),
            ("p2", vec!["EVERYTHING CHANGED", "The Blackwood Tapes Part 2"], Some("g1")),
            ("x", vec!["Nothing Like The Others"], Some("g1")),
            ("ec2", vec!["EVERYTHING CHANGED Part 2"], None),
            ("w2", vec!["Nothing Like The Others Part 2"], None),
            ("y", vec!["Something Else Entirely"], None),
        ];
        assert_eq!(renamed_led_by(rows, "p1"), ["p1", "ec2", "p2", "w2", "x"]);
        assert_eq!(renamed_led_by(rows, "ec2"), ["ec2", "p1", "p2", "w2", "x"]);
    }

    /* ---------------- series_stem: naming a card of renamed parts ---------------- */

    fn stem_of_parts(parts: &[&[&str]]) -> Option<String> {
        let parts: Vec<Vec<&str>> = parts.iter().map(|p| p.to_vec()).collect();
        series_stem(&parts)
    }

    #[test]
    fn with_one_name_a_part_a_series_name_is_display_stem() {
        // Byte for byte: the card of a series nobody renamed must not change.
        let cases: &[&[&str]] = &[
            &["The Blackwood Tapes", "The Blackwood Tapes - Part 7"],
            &["(2) The Blackwood Tapes", "(7) The Blackwood Tapes"],
            &["The Blackwood Tapes Part 1: The Arrival", "The Blackwood Tapes Part 2: The Cellar"],
            &["Hardcore | The Blackwood Tapes 1", "Hardcore | The Blackwood Tapes 2"],
            &["Hardcore | The Blackwood Tapes 1", "Hardcore | The Blackwood Tapes: Finale"],
            &["THE BLACKWOOD TAPES Part 2", "The Blackwood Tapes"],
            &["The Blackwood Tapes", "EVERYTHING CHANGED", "The Blackwood Tapes Part 3"],
            &["(1)", "(2)"],
            &["The Blackwood Tapes Part 2"],
            &[],
        ];
        for titles in cases {
            let one_each: Vec<&[&str]> = titles.iter().map(std::slice::from_ref).collect();
            assert_eq!(stem_of_parts(&one_each), display_stem(titles), "{titles:?}");
        }
    }

    #[test]
    fn a_renamed_part_is_named_by_the_name_it_was_uploaded_under() {
        assert_eq!(
            display_stem(&[
                "The Blackwood Tapes",
                "EVERYTHING CHANGED",
                "The Blackwood Tapes Part 3",
            ]),
            None,
        );
        assert_eq!(
            stem_of_parts(&[
                &["The Blackwood Tapes"],
                &["EVERYTHING CHANGED", "The Blackwood Tapes Part 2"],
                &["The Blackwood Tapes Part 3"],
            ])
            .as_deref(),
            Some("The Blackwood Tapes"),
        );
        // A renamed leader too, whose words -- and casing -- name the card.
        assert_eq!(
            stem_of_parts(&[
                &["EVERYTHING CHANGED", "THE BLACKWOOD TAPES Pt 3"],
                &["The Blackwood Tapes"],
                &["The Blackwood Tapes Part 2"],
            ])
            .as_deref(),
            Some("THE BLACKWOOD TAPES"),
        );
    }

    #[test]
    fn a_rename_that_changes_nothing_about_the_stem_keeps_the_current_name() {
        // Both of the leader's names give three words. The current one wins,
        // so a re-cased title moves nothing on its card.
        assert_eq!(
            stem_of_parts(&[
                &["The Blackwood Tapes Part 2", "THE BLACKWOOD TAPES PART 2"],
                &["the blackwood tapes"],
            ])
            .as_deref(),
            Some("The Blackwood Tapes"),
        );
        assert_eq!(
            stem_of_parts(&[
                &["THE BLACKWOOD TAPES Part 2", "The Blackwood Tapes Part 2"],
                &["the blackwood tapes"],
            ])
            .as_deref(),
            Some("THE BLACKWOOD TAPES"),
        );
        // A former name that shares less than the current one is never picked.
        assert_eq!(
            stem_of_parts(&[
                &["The Blackwood Tapes: The Arrival"],
                &["The Blackwood Tapes Part 2: The Cellar", "Blackwood 2"],
            ])
            .as_deref(),
            Some("The Blackwood Tapes"),
        );
    }

    #[test]
    fn a_former_name_that_matches_the_leader_exactly_keeps_its_separator() {
        // Both of part two's names share all five of the leader's words, but
        // only the old one *is* the leader's title, and only a card whose
        // parts strip to one title keeps the `|` inside its name. A pick on the
        // shared run alone would settle for the current name and `Hardcore`.
        assert_eq!(
            display_stem(&[
                "Hardcore | The Blackwood Tapes 1",
                "Hardcore | The Blackwood Tapes: Finale",
            ])
            .as_deref(),
            Some("Hardcore"),
        );
        assert_eq!(
            stem_of_parts(&[
                &["Hardcore | The Blackwood Tapes 1"],
                &["Hardcore | The Blackwood Tapes: Finale", "Hardcore | The Blackwood Tapes 2"],
            ])
            .as_deref(),
            Some("Hardcore | The Blackwood Tapes"),
        );
    }

    #[test]
    fn a_part_with_no_names_is_skipped() {
        assert_eq!(
            stem_of_parts(&[&[], &["The Blackwood Tapes"], &["The Blackwood Tapes Part 2"]])
                .as_deref(),
            Some("The Blackwood Tapes"),
        );
        assert_eq!(stem_of_parts(&[&[], &[]]), None);
        assert_eq!(stem_of_parts(&[]), None);
    }

    #[test]
    fn naming_a_long_renamed_series_is_not_a_search_over_every_combination() {
        // Forty parts of four names each is 4^40 combinations; this would never
        // finish if they were tried. The clickbait opens with the part's own
        // number, so no two parts share a word of it, and the one name that
        // fits is last every time.
        let names: Vec<[String; 4]> = (1..=40)
            .map(|n| {
                [
                    format!("{n} SHOCKING"),
                    format!("{n} Reasons Why"),
                    format!("{n}x Gone Wrong"),
                    format!("The Blackwood Tapes Part {n}"),
                ]
            })
            .collect();
        let parts: Vec<Vec<&str>> =
            names.iter().map(|n| n.iter().map(String::as_str).collect()).collect();
        assert_eq!(series_stem(&parts).as_deref(), Some("The Blackwood Tapes"));
    }

    /* ---------------- atoms: description links ---------------- */

    fn ent(id: &str, title: &str) -> Entry {
        Entry { id: id.into(), title: title.into(), ..Entry::default() }
    }

    /// A video whose description links `to`.
    fn linking(id: &str, title: &str, to: &[&str]) -> Entry {
        Entry { links: to.iter().map(|s| s.to_string()).collect(), ..ent(id, title) }
    }

    /// [`renamed_led_by`] for entries built whole.
    fn card(entries: &[Entry], anchor: &str) -> Vec<String> {
        let mut got: Vec<String> = Atoms::new(entries.to_vec())
            .group_led_by(anchor)
            .into_iter()
            .map(String::from)
            .collect();
        if !got.is_empty() {
            got[1..].sort();
        }
        got
    }

    fn sorted(mut v: Vec<String>) -> Vec<String> {
        v.sort();
        v
    }

    /// Titles that share nothing, so only links can join them.
    const WORDS: [&str; 10] = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf",
                               "Hotel", "India", "Juliet"];

    #[test]
    fn full_list_joins_unrelated_titles() {
        // `6MmIixGviow`'s shape: the newest part lists every one before it.
        let mut rows: Vec<Entry> = (1..10).map(|i| ent(&format!("p{i}"), WORDS[i - 1])).collect();
        let earlier: Vec<String> = (1..10).map(|i| format!("p{i}")).collect();
        let earlier: Vec<&str> = earlier.iter().map(String::as_str).collect();
        rows.push(linking("p10", WORDS[9], &earlier));
        assert_eq!(card(&rows, "p10").len(), 10);
        assert_eq!(sorted(card(&rows, "p3")), sorted(card(&rows, "p10")));
    }

    #[test]
    fn chain_joins() {
        let rows = [ent("p1", "Alpha"), linking("p2", "Bravo", &["p1"]),
                    linking("p3", "Charlie", &["p2"]), linking("p4", "Delta", &["p3"])];
        assert_eq!(card(&rows, "p1"), ["p1", "p2", "p3", "p4"]);
    }

    #[test]
    fn mutual_prev_next_is_not_contested() {
        // Every middle part is claimed from both sides here; the claims are
        // mutual, so none of them says "two shows".
        let rows = [linking("p1", "Alpha", &["p2"]), linking("p2", "Bravo", &["p1", "p3"]),
                    linking("p3", "Charlie", &["p2", "p4"]), linking("p4", "Delta", &["p3"])];
        assert_eq!(card(&rows, "p2"), ["p2", "p1", "p3", "p4"]);
    }

    #[test]
    fn star_layout_is_not_contested() {
        // "Watch Part 1 here": every later part names the first and nothing
        // else. Its claimants share nothing but part one, and that is no
        // sign of two shows -- each of them is a lone video pointing at it.
        for titles in [["Saga Part 1", "Saga Part 2", "Saga Part 3", "Saga Part 4"],
                       ["Alpha", "Bravo", "Charlie", "Delta"]] {
            let rows = [ent("p1", titles[0]), linking("p2", titles[1], &["p1"]),
                        linking("p3", titles[2], &["p1"]), linking("p4", titles[3], &["p1"])];
            assert_eq!(card(&rows, "p1"), ["p1", "p2", "p3", "p4"], "{titles:?}");
        }
    }

    #[test]
    fn a_star_plugged_from_another_show_is_contested() {
        // The star's lone claimants are one show between them; a claimant
        // with links of its own elsewhere is a second.
        let rows = [ent("p1", "Alpha"), linking("p2", "Bravo", &["p1"]),
                    linking("p3", "Charlie", &["p1"]),
                    ent("b1", "Kilo"), linking("b2", "Lima", &["b1", "p1"])];
        assert_eq!(card(&rows, "p1"), ["p1"]);
        assert_eq!(card(&rows, "b1"), ["b1", "b2"]);
    }

    /// Show A lists its parts the full-list way; show B's second part also
    /// plugs A's second part.
    fn promo_rows(a2_title: &str) -> Vec<Entry> {
        vec![
            ent("a1", "Saga Part 1"),
            linking("a2", a2_title, &["a1"]),
            linking("a3", "Charlie", &["a1", "a2"]),
            linking("a4", "Delta", &["a1", "a2", "a3"]),
            ent("b1", "Kilo"),
            linking("b2", "Lima", &["b1", "a2"]),
        ]
    }

    #[test]
    fn promo_link_contests_the_target() {
        let rows = promo_rows("Bravo");
        assert_eq!(card(&rows, "a2"), ["a2"]);
        assert_eq!(card(&rows, "a1"), ["a1", "a3", "a4"]);
        assert_eq!(card(&rows, "b1"), ["b1", "b2"]);
    }

    #[test]
    fn contested_is_an_island() {
        // Its title would put it with a1, but the descriptions disagree about
        // where it belongs, so nothing places it but a hand mark.
        let rows = promo_rows("Saga Part 2");
        assert_eq!(card(&rows, "a2"), ["a2"]);
        assert_eq!(card(&rows, "a1"), ["a1", "a3", "a4"]);
    }

    #[test]
    fn refused_is_an_island() {
        let rows = [
            ent("p1", "Saga Part 1"),
            Entry { refused: true, ..linking("p2", "Saga Part 2", &["p1"]) },
            linking("p3", "Charlie", &["p1", "p2"]),
        ];
        assert_eq!(card(&rows, "p1"), ["p1", "p3"]);
        assert_eq!(card(&rows, "p2"), ["p2"]);
    }

    #[test]
    fn a_hand_mark_still_places_an_island() {
        let rows = [
            ent("p1", "Saga Part 1"),
            Entry { refused: true, group: Some("g".into()), ..ent("p2", "Bravo") },
            Entry { group: Some("g".into()), ..ent("p9", "Juliet") },
        ];
        assert_eq!(card(&rows, "p2"), ["p2", "p9"]);
    }

    #[test]
    fn hand_and_description_union() {
        let rows = [
            Entry { group: Some("g".into()), ..ent("x", "Alpha") },
            Entry { group: Some("g".into()), ..linking("y", "Bravo", &["z"]) },
            ent("z", "Charlie"),
        ];
        assert_eq!(card(&rows, "x"), ["x", "y", "z"]);
        assert_eq!(card(&rows, "z"), ["z", "x", "y"]);
    }

    /// Two runs of one show split by a gap in the links, and a second show
    /// whose title only shares an opening with the first.
    fn two_shows() -> Vec<Entry> {
        vec![
            ent("a1", "Blackwood Tapes Part 1"),
            linking("a2", "Blackwood Tapes Part 2", &["a1"]),
            ent("b1", "Blackwood Tapes Part 3"),
            linking("b2", "Blackwood Tapes Part 4", &["b1"]),
            ent("c1", "Blackwood Tapes Of Doom Part 1"),
            linking("c2", "Blackwood Tapes Of Doom Part 2", &["c1"]),
        ]
    }

    #[test]
    fn backed_atoms_join_only_on_identical_titles() {
        let rows = two_shows();
        assert_eq!(card(&rows, "a1"), ["a1", "a2", "b1", "b2"]);
        assert_eq!(card(&rows, "c1"), ["c1", "c2"]);
        // The control: without the links the shared opening welds all six,
        // which is exactly what the descriptions are there to overrule.
        let bare: Vec<Entry> = rows.iter().map(|e| Entry { links: Vec::new(), ..e.clone() }).collect();
        assert_eq!(card(&bare, "a1").len(), 6);
    }

    #[test]
    fn loose_video_still_fuzzy_matches_a_backed_atom() {
        let rows = [
            ent("c1", "Blackwood Tapes Of Doom Part 1"),
            linking("c2", "Blackwood Tapes Of Doom Part 2", &["c1"]),
            ent("d", "Blackwood Tapes Of Doom And Gloom Part 3"),
        ];
        assert_eq!(card(&rows, "c1"), ["c1", "c2", "d"]);
        assert_eq!(card(&rows, "d"), ["d", "c1", "c2"]);
    }

    #[test]
    fn a_loose_video_goes_to_the_show_it_matches_best() {
        // `d` shares an opening with A and B but carries C's exact stem, so
        // it belongs to C -- led from anywhere, and never bridging A to C.
        let mut rows = two_shows();
        rows.push(ent("d", "Blackwood Tapes Of Doom Part 3"));
        assert_eq!(card(&rows, "d"), ["d", "c1", "c2"]);
        assert_eq!(card(&rows, "c1"), ["c1", "c2", "d"]);
        assert_eq!(card(&rows, "a1"), ["a1", "a2", "b1", "b2"]);
    }

    #[test]
    fn a_loose_video_matching_two_shows_alike_joins_neither() {
        let rows = [
            ent("a1", "Blackwood Tapes Of Doom Part 1"),
            linking("a2", "Blackwood Tapes Of Doom Part 2", &["a1"]),
            ent("c1", "Blackwood Tapes Of Gloom Part 1"),
            linking("c2", "Blackwood Tapes Of Gloom Part 2", &["c1"]),
            ent("d", "Blackwood Tapes Part 9"),
        ];
        assert_eq!(card(&rows, "d"), ["d"]);
        assert_eq!(card(&rows, "a1"), ["a1", "a2"]);
        assert_eq!(card(&rows, "c1"), ["c1", "c2"]);
    }

    #[test]
    fn the_answer_does_not_depend_on_entry_order() {
        let mut rows = two_shows();
        rows.push(ent("d", "Blackwood Tapes Of Doom Part 3"));
        rows.extend(promo_rows("Saga Part 2").into_iter().map(|e| Entry {
            id: format!("x{}", e.id),
            links: e.links.iter().map(|l| format!("x{l}")).collect(),
            ..e
        }));
        let mut reversed = rows.clone();
        reversed.reverse();
        for e in &rows {
            assert_eq!(sorted(card(&rows, &e.id)), sorted(card(&reversed, &e.id)), "{}", e.id);
        }
    }

    #[test]
    fn links_to_unknown_ids_and_to_itself_are_ignored() {
        let rows = [linking("p1", "Alpha", &["p1", "elsewhere"]), ent("p2", "Bravo")];
        assert_eq!(card(&rows, "p1"), ["p1"]);
        assert!(Atoms::new(rows.to_vec()).linked_ids().is_empty());
    }

    #[test]
    fn linked_ids_reports_description_groups_only() {
        let mut rows = promo_rows("Saga Part 2");
        rows.push(Entry { group: Some("g".into()), ..ent("h1", "Mike") });
        rows.push(Entry { group: Some("g".into()), ..ent("h2", "November") });
        rows.push(ent("t1", "Oscar Part 1"));
        rows.push(ent("t2", "Oscar Part 2"));
        let atoms = Atoms::new(rows);
        let mut got: Vec<&str> = atoms.linked_ids().into_iter().collect();
        got.sort();
        // a2 is contested: linked from two shows, so linked to neither.
        assert_eq!(got, ["a1", "a3", "a4", "b1", "b2"]);
    }

    #[test]
    fn description_linked_needs_no_titles_and_agrees_with_the_atoms() {
        let mut star = vec![ent("s1", "Alpha"), linking("s2", "Bravo", &["s1"])];
        star.push(Entry { refused: true, ..linking("s3", "Charlie", &["s1"]) });
        for rows in [promo_rows("Saga Part 2"), two_shows(), star] {
            let mut want: Vec<String> =
                Atoms::new(rows.clone()).linked_ids().into_iter().map(String::from).collect();
            want.sort();
            let untitled: Vec<Entry> =
                rows.into_iter().map(|e| Entry { title: String::new(), ..e }).collect();
            let mut got: Vec<String> = description_linked(&untitled).into_iter().collect();
            got.sort();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn ten_thousand_links_build_quickly() {
        let n = 300;
        let rows: Vec<Entry> = (0..n)
            .map(|i| {
                let to: Vec<String> = (1..=30).map(|k| format!("v{}", (i + k * 7) % n)).collect();
                Entry { links: to, ..ent(&format!("v{i}"), &format!("Title number {i}")) }
            })
            .collect();
        let started = std::time::Instant::now();
        let atoms = Atoms::new(rows);
        for i in 0..n {
            atoms.group_led_by(&format!("v{i}"));
        }
        assert!(started.elapsed() < std::time::Duration::from_millis(500),
                "{:?}", started.elapsed());
    }
}
