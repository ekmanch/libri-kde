//! A track list pasted as text, read into tracks: a plain list ("1. Hometown
//! Glory 4:31"), or one copied from Discogs with its discs ("2-5", "CD2-5",
//! "2.05", a line "CD 2"), its work headings ("Symphony No. 1 in C Major,
//! Op. 21" over its movements) and its credits ("Piano – Christoph
//! Eschenbach"), which are left out. Pure; the Tracks dialog shows what it
//! found and adds it (`screens::entry::tracks`).

use crate::album_match::seconds_of;
use crate::discs::opus_at;

/// A pasted track. `length` is "" when the list has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    pub title: String,
    pub length: String,
    /// The heading it sits under.
    pub work: Option<String>,
}

/// The tracks of one disc, in the order of the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Disc {
    /// Its number, when the list says one.
    pub number: Option<u32>,
    pub name: Option<String>,
    pub tracks: Vec<Track>,
}

/// What a pasted list holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pasted {
    pub discs: Vec<Disc>,
}

impl Pasted {
    pub fn track_count(&self) -> usize {
        self.discs.iter().map(|disc| disc.tracks.len()).sum()
    }

    /// How many work headings stand over tracks.
    pub fn work_count(&self) -> usize {
        let works = self.discs.iter().map(|disc| {
            let works: Vec<Option<&str>> = disc.tracks.iter().map(|t| t.work.as_deref()).collect();
            let groups = crate::discs::groups(&works);
            groups.iter().filter(|(_, work)| work.is_some()).count()
        });
        works.sum()
    }

    /// "Found 13 discs, 117 tracks, 19 work headings.", the discs and the
    /// headings only when there are any; none for an empty list.
    pub fn found(&self) -> Option<String> {
        let tracks = self.track_count();
        if tracks == 0 {
            return None;
        }
        let count = crate::album_match::count_of;
        let mut parts = Vec::new();
        if self.discs.len() > 1 {
            parts.push(count(self.discs.len(), "disc"));
        }
        parts.push(count(tracks, "track"));
        if self.work_count() > 0 {
            parts.push(count(self.work_count(), "work heading"));
        }
        Some(format!("Found {}.", parts.join(", ")))
    }
}

/// A line as it is read, before its neighbors say what it is.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    /// "CD 2", "Disc 2: Bonus tracks".
    Disc(u32, Option<String>),
    /// A line with a position in front ("2-5", "7" and a tab, "A1" and a
    /// tab): a track for certain.
    Track {
        disc: Option<u32>,
        title: String,
        length: String,
    },
    /// Only a length: the one of the track or heading above its credits.
    Length(String),
    /// "Choir – Wiener Singverein".
    Credit,
    /// Anything else: a track of a plain list, or a work heading.
    Text { title: String, length: String },
}

/// A track or a heading, once the lines are told apart.
struct Item {
    heading: bool,
    disc: Option<u32>,
    title: String,
    length: String,
    /// It had a position of its own.
    placed: bool,
}

/// Reads a pasted list. A list without positions of discs is read line by
/// line: a number in front goes ("1.", "01 -", "3)"; a bare "1 " only when
/// every line starts with one, so "99 Problems" alone keeps its name), and a
/// length at the end is picked up ("4:31", "(4:31)").
pub fn parse(pasted: &str) -> Pasted {
    let raw: Vec<&str> = pasted
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    // "2-5" and "2.05" are positions when a tab follows or when more than
    // one line has one: a title may start so by itself.
    let positions = raw.iter().filter(|line| disc_position(line).is_some());
    let several = positions.count() > 1;
    let mut lines: Vec<Line> = raw.iter().map(|line| read_line(line, several)).collect();
    let placed = lines.iter().any(|line| matches!(line, Line::Track { .. }));
    let on_discs = lines
        .iter()
        .any(|line| matches!(line, Line::Track { disc: Some(_), .. }));
    if !placed {
        read_plain(&mut lines);
    } else if !on_discs {
        // "5" and a tab on one line, "4." on another: both are numbers.
        for line in &mut lines {
            if let Line::Text { title, length } = line
                && let Some(rest) = strip_number(title, false)
            {
                *line = Line::Track {
                    disc: None,
                    title: rest.to_owned(),
                    length: std::mem::take(length),
                };
            }
        }
    }
    drop_credits(&mut lines, placed);

    let mut names: Vec<(u32, String)> = Vec::new();
    let mut disc = None;
    let mut items: Vec<Item> = Vec::new();
    for line in lines {
        match line {
            Line::Disc(number, name) => {
                disc = Some(number);
                names.extend(name.map(|name| (number, name)));
            }
            Line::Track {
                disc: own,
                title,
                length,
            } => {
                disc = own.or(disc);
                items.push(Item {
                    heading: false,
                    disc,
                    title,
                    length,
                    placed: true,
                });
            }
            Line::Length(length) => {
                if let Some(last) = items.last_mut().filter(|item| item.length.is_empty()) {
                    last.length = length;
                }
            }
            Line::Credit => {}
            Line::Text { title, length } => items.push(Item {
                heading: false,
                disc,
                title,
                length,
                placed: false,
            }),
        }
    }
    find_headings(&mut items, placed);
    let tracks = under_works(items);
    if !placed {
        return by_disc(strip_numbers(tracks), names);
    }
    by_disc(tracks, names)
}

/// One line on its own.
fn read_line(line: &str, disc_positions: bool) -> Line {
    if is_length(line) {
        return Line::Length(line.to_owned());
    }
    if let Some((number, name)) = disc_line(line) {
        return Line::Disc(number, name);
    }
    let track = |disc, rest: &str| {
        let (title, length) = columns(rest);
        Line::Track {
            disc,
            title,
            length,
        }
    };
    if let Some((disc, rest, certain)) = disc_position(line)
        && (certain || disc_positions)
    {
        return track(Some(disc), rest);
    }
    // "7" or "A1" in a column of its own.
    if let Some((first, rest)) = line.split_once('\t') {
        let first = first.trim().trim_end_matches(['.', ')']);
        let digits = first.trim_start_matches(|c: char| c.is_ascii_uppercase());
        let side = first.len() - digits.len();
        let number = digits.len() <= 3 && digits.chars().all(|c| c.is_ascii_digit());
        if number && side <= 1 && !first.is_empty() && !rest.trim().is_empty() {
            return track(None, rest);
        }
    }
    let (title, length) = columns(line);
    Line::Text { title, length }
}

/// "CD 2", "Disc 2", "DISC 2: Bonus tracks", "CD2 – Live".
fn disc_line(line: &str) -> Option<(u32, Option<String>)> {
    let rest = after_disc_word(line)?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let number = rest[..digits]
        .parse()
        .ok()
        .filter(|n| (1..100).contains(n))?;
    let after = rest[digits..].trim();
    if after.is_empty() {
        return Some((number, None));
    }
    let name = after.strip_prefix([':', '-', '–', '—', '.', '·'])?.trim();
    // "CD2-5" is a track's position.
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some((number, (!name.is_empty()).then(|| name.to_owned())))
}

/// What follows "CD", "Disc" or "Disk" when a digit does.
fn after_disc_word(line: &str) -> Option<&str> {
    let words = ["cd", "disc", "disk"];
    let word = words.iter().find(|word| {
        line.get(..word.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(word))
    })?;
    let rest = line[word.len()..].trim_start();
    rest.starts_with(|c: char| c.is_ascii_digit())
        .then_some(rest)
}

/// The disc of a position in front ("2-5", "2.05", "CD2-5") and the rest of
/// the line. The last says whether it can be nothing else: after "CD", or
/// with a tab behind it.
fn disc_position(line: &str) -> Option<(u32, &str, bool)> {
    let (rest, named) = match after_disc_word(line) {
        Some(rest) => (rest, true),
        None => (line, false),
    };
    let digits = |text: &str| text.chars().take_while(char::is_ascii_digit).count();
    let first = digits(rest);
    let after = rest[first..].strip_prefix(['-', '–', '.'])?;
    let second = digits(after);
    if !(1..=2).contains(&first) || !(1..=3).contains(&second) {
        return None;
    }
    let disc: u32 = rest[..first].parse().ok().filter(|disc| *disc > 0)?;
    let title = &after[second..];
    let tab = title.starts_with('\t');
    if !title.starts_with(|c: char| c.is_whitespace() || ".):".contains(c)) {
        return None;
    }
    let title = title.trim_start_matches(['.', ')', ':']).trim_start();
    (!title.is_empty()).then_some((disc, title, named || tab))
}

/// The title and length of what is left of a line: the columns of a copied
/// table in one, without its tabs.
fn columns(rest: &str) -> (String, String) {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let joined = words.join(" ");
    let (title, length) = split_length(&joined);
    (title.to_owned(), length)
}

/// A plain list: which of its lines start with a number is only known from
/// all of them. The numbers stay for now, since they tell movements.
fn read_plain(lines: &mut [Line]) {
    let numbered = |line: &Line| match line {
        Line::Text { title, .. } => strip_number(title, true).is_some(),
        _ => true,
    };
    let texts = lines
        .iter()
        .filter(|line| matches!(line, Line::Text { .. }));
    let bare = texts.count() > 1 && lines.iter().all(numbered);
    if !bare {
        return;
    }
    for line in lines {
        if let Line::Text { title, .. } = line
            && strip_number(title, false).is_none()
            && let Some(rest) = strip_number(title, true)
        {
            *title = rest.to_owned();
        }
    }
}

/// Marks the credits: "Role – Name" with no length. In a plain list, where
/// "Artist – Title" looks the same, only beside lines that have a number or
/// a length.
fn drop_credits(lines: &mut [Line], placed: bool) {
    let credit = |line: &Line| match line {
        Line::Text { title, length } => length.is_empty() && is_credit(title),
        _ => false,
    };
    let known = lines.iter().any(|line| match line {
        Line::Text { title, length } => !length.is_empty() || strip_number(title, false).is_some(),
        _ => false,
    });
    if !placed && !known {
        return;
    }
    for line in lines {
        if credit(line) {
            *line = Line::Credit;
        }
    }
}

/// "Soprano Vocals – Janet Perry": words, a dash with spaces around it, a
/// name. No role has a number, as a work's name does.
fn is_credit(text: &str) -> bool {
    let split = text.split_once(" – ").or_else(|| text.split_once(" — "));
    split.is_some_and(|(role, name)| {
        !role.trim().is_empty()
            && !name.trim().is_empty()
            && !role.chars().any(|c| c.is_ascii_digit())
    })
}

/// A movement's number: 2 for "2. Andante cantabile".
fn movement(title: &str) -> Option<u32> {
    let digits = title.chars().take_while(char::is_ascii_digit).count();
    let dotted = title[digits..].starts_with(['.', ')']);
    strip_number(title, false).filter(|_| dotted)?;
    title[..digits].parse().ok()
}

/// How far a work's length may be from its movements' sum: each is rounded.
fn tolerance(tracks: usize) -> u32 {
    (tracks as u32).max(2)
}

/// How many of the tracks that follow add up to `length`: the nearest sum.
fn covered(length: &str, tracks: &[Item], exact: bool) -> Option<usize> {
    let whole = seconds_of(length)?;
    let mut sum = 0;
    let mut best: Option<(u32, usize)> = None;
    for (at, track) in tracks.iter().enumerate().take_while(|(_, t)| !t.heading) {
        let Some(seconds) = seconds_of(&track.length) else {
            break;
        };
        sum += seconds;
        let off = sum.abs_diff(whole);
        let allowed = if exact { 0 } else { tolerance(at + 1) };
        if at > 0 && off <= allowed && best.is_none_or(|(least, _)| off < least) {
            best = Some((off, at + 1));
        }
    }
    best.map(|(_, count)| count)
}

/// Tells the headings from the tracks among the lines without a position:
/// one whose length is the sum of the tracks after it, one over numbered
/// movements, and in a list with positions one without a length. A line with
/// nothing under it is a track.
fn find_headings(items: &mut [Item], placed: bool) {
    let any_numbered = items.iter().any(|item| movement(&item.title).is_some());
    // From the end, since a heading's tracks end at the next heading.
    for at in (0..items.len()).rev() {
        let (item, after) = (&items[at], &items[at + 1..]);
        let numbered = movement(&item.title).is_some();
        let Some(next) = after.first() else {
            continue;
        };
        if item.placed || (!placed && numbered) {
            continue;
        }
        // Over another heading: it has no tracks of its own and goes.
        let bare = placed && item.length.is_empty();
        if next.heading {
            items[at].heading = bare;
            continue;
        }
        let starts = movement(&next.title) == Some(1);
        let covers = if placed || any_numbered {
            covered(&item.length, after, false).is_some_and(|count| {
                placed || after[..count].iter().all(|t| movement(&t.title).is_some())
            })
        } else {
            // Songs may add up by chance: only exactly, and either three of
            // them or under a title with an opus number.
            covered(&item.length, after, true)
                .is_some_and(|count| count > 2 || opus_at(&item.title).is_some())
        };
        items[at].heading = starts || covers || bare;
    }
}

/// The tracks, each with the heading it sits under and its disc.
fn under_works(items: Vec<Item>) -> Vec<(Option<u32>, Track)> {
    let mut tracks = Vec::new();
    let mut work: Option<(String, usize)> = None;
    for (at, item) in items.iter().enumerate() {
        if item.heading {
            work = Some((item.title.clone(), reach(item, &items[at + 1..])));
            continue;
        }
        let title = match &mut work {
            Some((title, left)) if *left > 0 => {
                *left -= 1;
                Some(title.clone())
            }
            _ => None,
        };
        let track = Track {
            title: item.title.clone(),
            length: item.length.clone(),
            work: title,
        };
        tracks.push((item.disc, track));
    }
    tracks
}

/// How many of the tracks after a heading are its own: those that add up to
/// its length, else all to the next heading or the end of the disc, but not
/// those at the end that are works themselves ("Wellington's Victory, Op.
/// 91").
fn reach(heading: &Item, after: &[Item]) -> usize {
    if let Some(count) = covered(&heading.length, after, false) {
        return count;
    }
    let mut count = 0;
    for item in after {
        let turned = count > 0 && item.disc != after[count - 1].disc;
        let goes_on = movement(&item.title).is_some_and(|n| n > 1);
        if item.heading || (turned && !goes_on) {
            break;
        }
        count += 1;
    }
    let own_work = |item: &Item| movement(&item.title).is_none() && opus_at(&item.title).is_some();
    while count > 1 && own_work(&after[count - 1]) {
        count -= 1;
    }
    count
}

/// Takes the numbers off a plain list's titles. They stay when they start
/// again under each work: there they are the movements'.
fn strip_numbers(mut tracks: Vec<(Option<u32>, Track)>) -> Vec<(Option<u32>, Track)> {
    let mut again = false;
    for pair in tracks.windows(2) {
        let [(disc, a), (next_disc, b)] = pair else {
            continue;
        };
        again |= disc == next_disc && a.work != b.work && movement(&b.title) == Some(1);
    }
    if again {
        return tracks;
    }
    for (_, track) in &mut tracks {
        if let Some(rest) = strip_number(&track.title, false) {
            track.title = rest.to_owned();
        }
    }
    tracks
}

/// The tracks by disc, in the order the list names the discs.
fn by_disc(tracks: Vec<(Option<u32>, Track)>, names: Vec<(u32, String)>) -> Pasted {
    let mut discs: Vec<Disc> = Vec::new();
    for (number, track) in tracks {
        if track.title.is_empty() && track.length.is_empty() {
            continue;
        }
        let at = discs.iter().position(|disc| disc.number == number);
        let at = at.unwrap_or_else(|| {
            let name = names.iter().find(|(of, _)| Some(*of) == number);
            discs.push(Disc {
                number,
                name: name.map(|(_, name)| name.clone()),
                tracks: Vec::new(),
            });
            discs.len() - 1
        });
        discs[at].tracks.push(track);
    }
    Pasted { discs }
}

/// `line` without its leading track number, when it has one: up to three
/// digits, then a mark (". ) - – — :" with spaces around it), or with
/// `bare` only a space. A line that is nothing but the number keeps it.
fn strip_number(line: &str, bare: bool) -> Option<&str> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return None;
    }
    let after = &line[digits..];
    let spaced = after.trim_start();
    let marked = spaced
        .strip_prefix([')', '-', '–', '—'])
        // "4:31" in front is a length and "7.30" a time, not a number.
        .or_else(|| {
            spaced
                .strip_prefix([':', '.'])
                .filter(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(|rest| {
            rest.trim_start()
                .trim_start_matches(['-', '–', '—'])
                .trim_start()
        });
    let rest = match marked {
        Some(rest) => rest,
        None if bare && spaced.len() < after.len() => spaced,
        None => return None,
    };
    (!rest.is_empty()).then_some(rest)
}

/// The title and the length at the end of `line`: "4:31", "1:02:03", in
/// brackets or not, after a dash or not.
fn split_length(line: &str) -> (&str, String) {
    let trimmed = line.trim_end();
    let inner = trimmed
        .strip_suffix([')', ']'])
        .map_or(trimmed, str::trim_end);
    let bracketed = inner.len() < trimmed.len();
    let start = inner
        .rfind(|c: char| !(c.is_ascii_digit() || c == ':'))
        .map_or(0, |at| {
            at + inner[at..].chars().next().map_or(1, char::len_utf8)
        });
    let length = &inner[start..];
    let before = &inner[..start];
    let opened = before.ends_with(['(', '[']);
    let alone = before.is_empty() || before.ends_with(char::is_whitespace) || opened;
    if !is_length(length) || bracketed != opened || !alone {
        return (trimmed, String::new());
    }
    let title = before
        .trim_end_matches(['(', '['])
        .trim_end()
        .trim_end_matches(['-', '–', '—'])
        .trim_end();
    (title, length.to_owned())
}

/// "4:31", "12:05", "1:02:03".
fn is_length(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    (2..=3).contains(&parts.len())
        && (1..=3).contains(&parts[0].len())
        && parts[1..].iter().all(|part| part.len() == 2)
        && parts
            .iter()
            .all(|part| part.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The titles and lengths of a list without discs or works.
    fn parsed(text: &str) -> Vec<(String, String)> {
        let pasted = parse(text);
        assert!(pasted.discs.len() < 2 && pasted.work_count() == 0);
        let tracks = pasted.discs.into_iter().flat_map(|disc| disc.tracks);
        tracks.map(|track| (track.title, track.length)).collect()
    }

    fn pair(title: &str, length: &str) -> (String, String) {
        (title.to_owned(), length.to_owned())
    }

    /// Discogs' list of release 28162270 (Karajan's Beethoven box), as its
    /// owner copied it: rebuilt from what an older parser had stored of
    /// that paste, with the disc numbers and the one length it dropped put
    /// back. The lengths of the works with credits are not in it.
    const KARAJAN: &str = include_str!("../assets/fixtures/discogs_28162270.txt");

    #[test]
    fn the_discogs_list_of_a_box_is_read_with_its_discs_and_works() {
        let pasted = parse(KARAJAN);
        assert_eq!(
            pasted.found().as_deref(),
            Some("Found 13 discs, 117 tracks, 19 work headings.")
        );
        let numbers: Vec<_> = pasted.discs.iter().map(|disc| disc.number).collect();
        assert_eq!(numbers, (1..=13).map(Some).collect::<Vec<_>>());
        let counts: Vec<_> = pasted.discs.iter().map(|disc| disc.tracks.len()).collect();
        assert_eq!(counts, [8, 8, 8, 9, 5, 7, 5, 25, 6, 6, 6, 3, 21]);

        let track = |disc: usize, n: usize| &pasted.discs[disc - 1].tracks[n - 1];
        let first = track(1, 1);
        assert_eq!(first.title, "1. Adagio Molto - Allegro Con Brio");
        assert_eq!(first.length, "10:11");
        assert_eq!(
            first.work.as_deref(),
            Some("Symphony No. 1 In C Major, Op. 21")
        );
        // Its length comes after its credits.
        let ode = track(5, 5);
        assert!(
            ode.title.starts_with("4.b Presto - »O Freunde"),
            "{}",
            ode.title
        );
        assert_eq!(ode.length, "18:14");

        // No credit is a track or a work, and no tab or position is left.
        for track in pasted.discs.iter().flat_map(|disc| &disc.tracks) {
            for text in [Some(&track.title), track.work.as_ref()]
                .into_iter()
                .flatten()
            {
                assert!(!text.contains(" – ") && !text.contains('\t'), "{text}");
            }
            assert!(!track.length.is_empty(), "{}", track.title);
        }
        // Overtures under no work, and works that end before the disc does:
        // by their length, or before a piece with an opus number.
        assert!(
            pasted.discs[5]
                .tracks
                .iter()
                .all(|track| track.work.is_none())
        );
        assert!(track(8, 10).work.as_deref().unwrap().contains("Egmont"));
        assert!(track(8, 11).title.starts_with("Wellington's Victory"));
        assert_eq!(track(8, 11).work, None);
        assert!(
            track(8, 23)
                .work
                .as_deref()
                .unwrap()
                .contains("Ritterballett")
        );
        assert_eq!((&track(8, 24).work, &track(8, 25).work), (&None, &None));
    }

    /// Each disc as its number, name and titles.
    fn discs(text: &str) -> Vec<(Option<u32>, Option<String>, Vec<String>)> {
        let discs = parse(text).discs.into_iter();
        discs
            .map(|disc| {
                let titles = disc.tracks.into_iter().map(|track| track.title);
                (disc.number, disc.name, titles.collect())
            })
            .collect()
    }

    #[test]
    fn a_disc_comes_from_the_position_or_from_a_line_of_its_own() {
        let two = |first: Option<&str>, second: Option<&str>| {
            [
                (
                    Some(1),
                    first.map(str::to_owned),
                    vec!["One".to_owned(), "Two".to_owned()],
                ),
                (Some(2), second.map(str::to_owned), vec!["Three".to_owned()]),
            ]
        };
        for list in [
            "1-1\tOne\t3:00\n1-2\tTwo\n2-1\tThree",
            "1-1 One\n1-2 Two\n2-1 Three 4:00",
            "CD1-1 One\nCD1-2 Two\nCD2-1 Three",
            "1.01 One\n1.02 Two\n2.01 Three",
            "CD 1\n1. One\n2. Two\n\nCD 2\n1. Three",
            "Disc 1\nOne\nTwo\nDisc 2\nThree",
        ] {
            assert_eq!(discs(list), two(None, None), "{list}");
        }
        assert_eq!(
            discs("Disc 1: The hits\n1. One\n2. Two\nDisc 2 - Bonus tracks\n1. Three"),
            two(Some("The hits"), Some("Bonus tracks"))
        );
        // One line that only looks so, and words that only start so.
        assert_eq!(parsed("7.30 Blues"), [pair("7.30 Blues", "")]);
        assert_eq!(parsed("Disco 2000 4:33"), [pair("Disco 2000", "4:33")]);
        // The sides of a record are no discs.
        assert_eq!(
            parsed("A1\tOne\t3:00\nB1\tTwo\t4:00"),
            [pair("One", "3:00"), pair("Two", "4:00")]
        );
    }

    /// The works with their tracks' titles, those without one under "".
    fn works(text: &str) -> Vec<(String, Vec<String>)> {
        let mut works: Vec<(String, Vec<String>)> = Vec::new();
        for track in parse(text).discs.into_iter().flat_map(|disc| disc.tracks) {
            let work = track.work.unwrap_or_default();
            match works.last_mut().filter(|(last, _)| *last == work) {
                Some((_, titles)) => titles.push(track.title),
                None => works.push((work, vec![track.title])),
            }
        }
        works
    }

    fn work(title: &str, tracks: &[&str]) -> (String, Vec<String>) {
        let tracks = tracks.iter().map(|title| (*title).to_owned());
        (title.to_owned(), tracks.collect())
    }

    #[test]
    fn a_plain_list_has_work_headings_over_numbered_movements() {
        // By the movements, whose numbers stay since they start again.
        assert_eq!(
            works(
                "Symphony No. 1\n1. Adagio 9:00\n2. Andante 6:00\nPiano – Someone Else\n\
                 Symphony No. 2 12:00\n1. Largo 5:00\n2. Presto 7:01"
            ),
            [
                work("Symphony No. 1", &["1. Adagio", "2. Andante"]),
                work("Symphony No. 2", &["1. Largo", "2. Presto"]),
            ]
        );
        // By the sum, without any numbers.
        assert_eq!(
            works("Suite 9:00\nPrelude 2:00\nSarabande 3:00\nGigue 4:00\nEncore 5:00"),
            [
                work("Suite", &["Prelude", "Sarabande", "Gigue"]),
                work("", &["Encore"]),
            ]
        );
        // Two songs that add up to a third are chance.
        assert_eq!(
            works("Long Song 8:00\nOne 4:00\nTwo 4:00"),
            [work("", &["Long Song", "One", "Two"])]
        );
    }

    #[test]
    fn a_length_after_a_works_credits_is_the_works() {
        let list = "Concerto No. 1\nPiano – A B\n5:00\n1-1\tAllegro\t2:00\n1-2\tRondo\t3:00\n\
                    1-3\tEncore\t4:00";
        assert_eq!(
            works(list),
            [
                work("Concerto No. 1", &["Allegro", "Rondo"]),
                work("", &["Encore"])
            ]
        );
        // A heading over a heading has no tracks, and is not kept.
        let list = "The concertos\nConcerto No. 1\n1-1\t1. Allegro\t2:00\n1-2\t2. Rondo\t3:00";
        assert_eq!(
            works(list),
            [work("Concerto No. 1", &["1. Allegro", "2. Rondo"])]
        );
    }

    #[test]
    fn a_list_of_artists_and_titles_is_not_credits() {
        assert_eq!(
            parsed("Massive Attack – Angel\nPortishead – Roads"),
            [
                pair("Massive Attack – Angel", ""),
                pair("Portishead – Roads", "")
            ]
        );
        assert_eq!(
            parsed("1. Roads 5:02\nVocals – Beth Gibbons\n2. Glory Box 5:06"),
            [pair("Roads", "5:02"), pair("Glory Box", "5:06")]
        );
        assert_eq!(parse("").found(), None);
        assert_eq!(parse("Roads").found().as_deref(), Some("Found 1 track."));
    }

    #[test]
    fn a_pasted_list_loses_its_numbers_and_keeps_its_lengths() {
        assert_eq!(
            parsed(
                "1. Hometown Glory 4:31\n01 - I'll Be Waiting (4:07)\n3) Don't You Remember\n\n"
            ),
            [
                pair("Hometown Glory", "4:31"),
                pair("I'll Be Waiting", "4:07"),
                pair("Don't You Remember", ""),
            ]
        );
        assert_eq!(
            parsed("4 – Turning Tables – 4:51\n5\tSet Fire to the Rain [1:04:20]"),
            [
                pair("Turning Tables", "4:51"),
                pair("Set Fire to the Rain", "1:04:20"),
            ]
        );
    }

    #[test]
    fn a_title_that_starts_with_a_number_keeps_it() {
        // One line, or a list where not every line has a number.
        assert_eq!(parsed("99 Problems"), [pair("99 Problems", "")]);
        assert_eq!(
            parsed("99 Problems\nEncore 4:11"),
            [pair("99 Problems", ""), pair("Encore", "4:11")]
        );
        // Every line numbered with a bare number: the numbers go.
        assert_eq!(
            parsed("1 Angel 6:18\n2 Risingson\n3 1979"),
            [
                pair("Angel", "6:18"),
                pair("Risingson", ""),
                pair("1979", "")
            ]
        );
        // A year, a number alone and a time in a title are not lengths
        // or numbers.
        assert_eq!(parsed("1979"), [pair("1979", "")]);
        assert_eq!(parsed("2. 7"), [pair("7", "")]);
        assert_eq!(parsed("Live at 9:30 Club"), [pair("Live at 9:30 Club", "")]);
        assert_eq!(parsed("Track(4:31"), [pair("Track(4:31", "")]);
    }
}
