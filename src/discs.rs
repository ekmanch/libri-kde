//! Albums of more than one disc, and the work headings of classical music:
//! how a track list is numbered as it is stored, its discs and works as
//! the screens list them, and the short words for a disc's works. Pure.

use std::collections::BTreeMap;

use crate::model::{DiscNames, Track};

/// A track list as `library.json` holds it. The discs run from 1 without
/// a gap (an empty one is gone, and the names follow their discs), each
/// numbers its own tracks from 1, and one disc alone is not written, nor
/// is its name. A blank work heading is none.
pub fn numbered(tracks: Vec<Track>, names: &DiscNames) -> (Vec<Track>, Option<DiscNames>) {
    let mut by_disc: BTreeMap<u32, Vec<Track>> = BTreeMap::new();
    for track in tracks {
        by_disc
            .entry(track.disc.unwrap_or(1))
            .or_default()
            .push(track);
    }
    let several = by_disc.len() > 1;
    let mut list = Vec::new();
    let mut kept = DiscNames::new();
    for ((was, tracks), disc) in by_disc.into_iter().zip(1..) {
        let name = names.get(&was).map(|name| name.trim());
        if let Some(name) = name.filter(|name| several && !name.is_empty()) {
            kept.insert(disc, name.to_owned());
        }
        list.extend(tracks.into_iter().zip(1..).map(|(track, n)| Track {
            disc: several.then_some(disc),
            n: Some(n),
            work: track.work.as_deref().and_then(heading),
            ..track
        }));
    }
    (list, (!kept.is_empty()).then_some(kept))
}

/// A work heading as it is stored, none for a blank one.
pub fn heading(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The places in `discs` (each track's disc, in list order) by disc, in
/// disc order: one part, disc 1, for a list without discs.
pub fn split(discs: impl IntoIterator<Item = Option<u32>>) -> Vec<(u32, Vec<usize>)> {
    let mut parts: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (place, disc) in discs.into_iter().enumerate() {
        parts.entry(disc.unwrap_or(1)).or_default().push(place);
    }
    parts.into_iter().collect()
}

/// The discs a catalog gave the tracks of an album (Deezer's
/// `disk_number`, Apple's `discNumber`) as the app keeps them: from 1
/// without a gap on every track, or on none when they are all on one.
pub fn told(discs: &[Option<u32>]) -> Vec<Option<u32>> {
    let parts = split(discs.iter().copied());
    if parts.len() < 2 {
        return vec![None; discs.len()];
    }
    let rank = |disc: Option<u32>| parts.iter().position(|(of, _)| *of == disc.unwrap_or(1));
    let ranks = discs.iter().map(|disc| Some(rank(*disc)? as u32 + 1));
    ranks.collect()
}

/// `tracks` with the discs a catalog gave them made the app's (`told`),
/// in disc order.
pub fn tidy(mut tracks: Vec<crate::lookup::TrackInfo>) -> Vec<crate::lookup::TrackInfo> {
    let discs: Vec<Option<u32>> = tracks.iter().map(|track| track.disc).collect();
    for (track, disc) in tracks.iter_mut().zip(told(&discs)) {
        track.disc = disc;
    }
    tracks.sort_by_key(|track| track.disc);
    tracks
}

/// How many discs a list is on; an empty one is on one.
pub fn count(discs: impl IntoIterator<Item = Option<u32>>) -> usize {
    split(discs).len().max(1)
}

/// Whether every disc of an album of `discs` starts open in a list: two
/// do, of more only the first.
pub fn starts_open(disc: u32, discs: usize) -> bool {
    discs <= 2 || disc == 1
}

/// The time of `lengths` together ("57:39", "75:00"), or none while one of
/// them is not known: a sum of some of them would read as the whole.
pub fn total<'a>(lengths: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    let mut sum = 0;
    for length in lengths {
        sum += crate::album_match::seconds_of(length?)?;
    }
    (sum > 0).then(|| crate::link_check::snapshot::minutes(sum))
}

/// "8 tracks", "1 track".
pub fn tracks_text(count: usize) -> String {
    crate::album_match::count_of(count, "track")
}

/// The groups of a disc's tracks: where each starts, its work and where it
/// ends. Tracks in a row with the same work are one group, and so are
/// those in a row without one.
pub fn groups<'a>(works: &[Option<&'a str>]) -> Vec<(std::ops::Range<usize>, Option<&'a str>)> {
    let mut groups: Vec<(std::ops::Range<usize>, Option<&'a str>)> = Vec::new();
    for (place, work) in works.iter().enumerate() {
        match groups.last_mut() {
            Some((range, last)) if last == work => range.end = place + 1,
            _ => groups.push((place..place + 1, *work)),
        }
    }
    groups
}

/// The works of a disc in one line, short: "Symphonies No. 3, No. 8",
/// "Symphony No. 9", "Concertos For Piano And Orchestra No. 2, No. 4".
/// The key and the opus number are left out, and works that differ only in
/// their number share their name. None for a disc without work headings.
pub fn works_line<'a>(works: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut named: Vec<(String, Vec<String>)> = Vec::new();
    for work in works {
        let short = short_work(work);
        let (name, number) = match short.rfind(" No. ") {
            Some(at) => (short[..at].to_owned(), Some(short[at + 1..].to_owned())),
            None => (short, None),
        };
        let same = |(other, numbers): &&mut (String, Vec<String>)| {
            !numbers.is_empty() && number.is_some() && other.eq_ignore_ascii_case(&name)
        };
        match (named.iter_mut().find(same), number) {
            (Some((_, numbers)), Some(number)) => numbers.push(number),
            (_, number) => named.push((name, number.into_iter().collect())),
        }
    }
    let line = named
        .into_iter()
        .map(|(name, numbers)| match numbers.len() {
            0 => name,
            1 => format!("{name} {}", numbers[0]),
            _ => format!("{} {}", plural(&name), numbers.join(", ")),
        });
    let line = line.collect::<Vec<_>>().join(", ");
    (!line.is_empty()).then_some(line)
}

/// A work's name without its key, opus number and nickname: "Symphony No. 3
/// In E Flat Major, Op. 55 "Eroica"" is "Symphony No. 3".
fn short_work(work: &str) -> String {
    let work = work.trim();
    let lower = work.to_ascii_lowercase();
    let mut end = work.len();
    // " in E flat major": the key is a letter and at most one word more.
    for (at, _) in lower.match_indices(" in ") {
        // "D-Minor" is two words here too.
        let words = lower[at + 4..].split(|c: char| c.is_whitespace() || c == '-');
        let words: Vec<&str> = words.filter(|word| !word.is_empty()).take(3).collect();
        let is_key = words.first().is_some_and(|key| {
            let mut letters = key.chars();
            letters.next().is_some_and(|c| ('a'..='h').contains(&c))
                && letters.next().is_none_or(|c| !c.is_alphabetic())
        }) && words
            .iter()
            .skip(1)
            .any(|word| word.starts_with("major") || word.starts_with("minor"));
        if is_key {
            end = end.min(at);
        }
    }
    if let Some(at) = opus_at(work) {
        end = end.min(at);
    }
    let short = work[..end].trim_end_matches([',', ' ', '-', '–', '(']);
    if short.is_empty() {
        work.to_owned()
    } else {
        short.to_owned()
    }
}

/// Where a title names its place in a catalog of works ("Op. 21", "WoO 1",
/// "BWV 1007", "K. 550"), which only a work has, not a movement.
pub fn opus_at(title: &str) -> Option<usize> {
    const MARKS: [&str; 9] = ["op", "woo", "bwv", "kv", "k", "hob", "rv", "d", "hwv"];
    let mut start = None;
    let mut words = Vec::new();
    for (at, c) in title.char_indices().chain([(title.len(), ' ')]) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                words.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    let numbered = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    for (place, &(from, to)) in words.iter().enumerate() {
        let word = title[from..to].to_ascii_lowercase();
        // "Op.21" is two words here, "Op21" one.
        let glued = word
            .find(|c: char| c.is_ascii_digit())
            .is_some_and(|digit| digit > 1 && MARKS.contains(&&word[..digit]));
        let next = words
            .get(place + 1)
            .map(|&(a, b)| (&title[to..a], &title[a..b]));
        // A single letter needs its dot ("K. 550"), or it is any letter.
        let marked = MARKS.contains(&word.as_str())
            && next.is_some_and(|(between, number)| {
                (numbered(number) || word == "hob")
                    && between.chars().all(|c| c == '.' || c == ' ')
                    && (word.len() > 1 || between.starts_with('.'))
            });
        if glued || marked {
            return Some(from);
        }
    }
    None
}

/// "Symphony" as "Symphonies", "Concerto For Piano" as "Concertos For
/// Piano": the first word, or the one before " For ", in the plural.
fn plural(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let head = [" for ", " in ", " to "]
        .iter()
        .filter_map(|word| lower.find(word))
        .min()
        .unwrap_or(name.len());
    let (noun, rest) = name.split_at(head);
    let ends = noun.to_ascii_lowercase();
    if ends.ends_with('s') || noun.is_empty() || !noun.is_ascii() {
        return name.to_owned();
    }
    let vowel_y = ["ay", "ey", "oy", "uy"]
        .iter()
        .any(|end| ends.ends_with(end));
    if ends.ends_with('y') && !vowel_y {
        return format!("{}ies{rest}", &noun[..noun.len() - 1]);
    }
    format!("{noun}s{rest}")
}

/// "Disc 2", or "Disc 2 · Bonus tracks" for one with a name.
pub fn disc_title(disc: u32, name: Option<&str>) -> String {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("Disc {disc} · {name}"),
        None => format!("Disc {disc}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(disc: Option<u32>, title: &str) -> Track {
        Track {
            disc,
            title: title.into(),
            ..Track::default()
        }
    }

    fn places(tracks: &[Track]) -> Vec<(Option<u32>, Option<u32>, &str)> {
        tracks
            .iter()
            .map(|t| (t.disc, t.n, t.title.as_str()))
            .collect()
    }

    #[test]
    fn discs_are_numbered_without_gaps_and_each_from_1() {
        let names = DiscNames::from([
            (1, " ".to_owned()),
            (2, "Lost".to_owned()),
            (4, " Bonus tracks ".to_owned()),
            (9, "Nowhere".to_owned()),
        ]);
        let tracks = vec![
            track(Some(1), "a"),
            track(Some(4), "c"),
            track(Some(1), "b"),
            track(Some(4), "d"),
        ];
        let (list, names) = numbered(tracks, &names);
        assert_eq!(
            places(&list),
            [
                (Some(1), Some(1), "a"),
                (Some(1), Some(2), "b"),
                (Some(2), Some(1), "c"),
                (Some(2), Some(2), "d"),
            ]
        );
        assert_eq!(names, Some(DiscNames::from([(2, "Bonus tracks".into())])));
    }

    #[test]
    fn one_disc_is_not_written_nor_its_name() {
        let names = DiscNames::from([(3, "Only".to_owned())]);
        let mut blank = track(Some(3), "b");
        blank.work = Some("  ".into());
        let (list, names) = numbered(vec![track(Some(3), "a"), blank], &names);
        assert_eq!(places(&list), [(None, Some(1), "a"), (None, Some(2), "b")]);
        assert_eq!(list[1].work, None);
        assert_eq!(names, None);
        assert_eq!(numbered(Vec::new(), &DiscNames::new()), (Vec::new(), None));
    }

    #[test]
    fn a_discs_works_are_named_short() {
        let line = |works: &[&str]| works_line(works.iter().copied());
        assert_eq!(
            line(&[
                "Symphony No. 3 In E Flat Major, Op. 55 \"Eroica\"",
                "Symphony No. 8 In F Major, Op. 93",
            ])
            .as_deref(),
            Some("Symphonies No. 3, No. 8")
        );
        assert_eq!(
            line(&["Symphony No. 9 in D-Minor, Op. 125"]).as_deref(),
            Some("Symphony No. 9")
        );
        assert_eq!(
            line(&["Symphony No. 5 In C Minor, Op.67"]).as_deref(),
            Some("Symphony No. 5")
        );
        assert_eq!(
            line(&[
                "Concerto For Piano And Orchestra No. 2 In B Flat Major, Op. 19",
                "Concerto For Piano And Orchestra No. 4 In G Major, Op. 58",
            ])
            .as_deref(),
            Some("Concertos For Piano And Orchestra No. 2, No. 4")
        );
        assert_eq!(
            line(&["Music To A \"Ritterballett\", WoO 1", "Missa Solemnis"]).as_deref(),
            Some("Music To A \"Ritterballett\", Missa Solemnis")
        );
        assert_eq!(line(&[]), None);
    }

    #[test]
    fn an_opus_mark_is_told_from_a_word() {
        assert!(opus_at("March In F Major, WoO 18").is_some());
        assert!(opus_at("Symphony, Op.67").is_some());
        assert!(opus_at("Symphony No. 40, K. 550").is_some());
        for title in ["Opus", "Special K 5", "Drop 3", "1. Allegro", "Op Zoek"] {
            assert_eq!(opus_at(title), None, "{title}");
        }
    }

    #[test]
    fn a_total_needs_every_length() {
        assert_eq!(
            total([Some("26:24"), Some("31:15")]).as_deref(),
            Some("57:39")
        );
        assert_eq!(total([Some("1:06:17")]).as_deref(), Some("66:17"));
        assert_eq!(total([Some("26:24"), None]), None);
        assert_eq!(total([]), None);
    }

    #[test]
    fn tracks_in_a_row_with_one_work_are_a_group() {
        let works = [None, Some("A"), Some("A"), Some("B"), None, Some("A")];
        assert_eq!(
            groups(&works),
            [
                (0..1, None),
                (1..3, Some("A")),
                (3..4, Some("B")),
                (4..5, None),
                (5..6, Some("A")),
            ]
        );
    }
}
