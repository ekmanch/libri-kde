//! The phone app's text rules for ids, tags, platforms and spellings
//! (`entry_id.dart`, `similar_tags.dart`, `platform_names.dart`,
//! `library_spellings.dart`), so both apps name things the same way.

use std::borrow::Cow;
use std::cmp::Ordering;

use super::{Entry, EntryKind, MediaType};

/// Lowercases, drops apostrophes and folds common Latin diacritics to
/// ASCII; every other character is kept.
pub fn fold_to_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '\'' | '’' | '`' => {}
            _ => match fold(c) {
                Some(folded) => out.push_str(folded),
                None => out.push(c),
            },
        }
    }
    out
}

fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ė' | 'ě' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ı' | 'ī' | 'į' => "i",
        'ð' | 'đ' => "d",
        'ñ' | 'ń' | 'ņ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ő' | 'ō' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'ű' | 'ū' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'þ' => "th",
        'ß' => "ss",
        'ł' | 'ļ' => "l",
        'ś' | 'š' | 'ş' | 'ș' => "s",
        'ż' | 'ź' | 'ž' => "z",
        'ř' => "r",
        'ğ' | 'ģ' => "g",
        'œ' => "oe",
        'ķ' => "k",
        'ț' => "t",
        _ => return None,
    })
}

/// "Salem's Lot" is `salems-lot`: folded, then every run of other
/// characters one hyphen, with no hyphen at either end.
pub fn slugify(text: &str) -> String {
    let folded = fold_to_ascii(text);
    let mut slug = String::with_capacity(folded.len());
    for c in folded.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// A new entry id: `movies/the-mummy-1999`, `music/dirt-alice-in-chains`.
/// Music uses the artist as the suffix, every other type the year. Made
/// unique with "-2", "-3".
pub fn entry_id<'a>(
    media: MediaType,
    title: &str,
    year: Option<u16>,
    artist: Option<&str>,
    existing: impl IntoIterator<Item = &'a str> + Clone,
) -> String {
    let suffix = match media {
        MediaType::Music => artist.map(slugify),
        _ => year.map(|y| y.to_string()),
    };
    let parts: Vec<String> = [Some(slugify(title)), suffix]
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect();
    let slug = if parts.is_empty() {
        "untitled".to_owned()
    } else {
        parts.join("-")
    };
    let base = format!("{}/{slug}", media.key());
    let taken = |id: &str| existing.clone().into_iter().any(|e| e == id);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .expect("an unused id")
}

/// A tag is lowercase letters of any script ("saint-saëns"), the digits
/// 0 to 9 and hyphens, plus a dot between two digits ("2.5d") and an "&"
/// between two letters or digits ("r&b"). Drops a leading "#", lowercases,
/// drops apostrophes, and turns every run of other characters into one
/// hyphen, or into one "&" when the run holds one ("r & b" is "r&b"); a
/// run at either end is dropped. Accents are kept as typed (since
/// 2026-12-20); tags are compared without them (`find_similar_tag`,
/// `tag_contains`, `compare_tags`).
pub fn normalize_tag(raw: &str) -> String {
    let raw = raw.trim();
    let chars: Vec<char> = raw
        .strip_prefix('#')
        .unwrap_or(raw)
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !matches!(c, '\'' | '’' | '`'))
        .collect();
    let mut tag = String::with_capacity(chars.len());
    // The run of other characters since the last kept one: a hyphen, or
    // an "&" once the run has held one.
    let mut gap: Option<char> = None;
    for (i, &c) in chars.iter().enumerate() {
        let digit_dot = c == '.'
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if c.is_alphabetic() || c.is_ascii_digit() || digit_dot {
            if let Some(separator) = gap.take()
                && !tag.is_empty()
            {
                tag.push(separator);
            }
            tag.push(c);
        } else if c == '&' {
            gap = Some('&');
        } else {
            gap.get_or_insert('-');
        }
    }
    tag
}

/// `text` as tags are compared, searched and sorted: folded with
/// `fold_to_ascii`, so an accent makes no difference. Plain lowercase
/// ASCII, which most tags are, is handed back as it is.
fn folded(text: &str) -> Cow<'_, str> {
    let plain = |b: u8| b.is_ascii() && !b.is_ascii_uppercase() && b != b'\'' && b != b'`';
    if text.bytes().all(plain) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(fold_to_ascii(text))
    }
}

/// Whether `tag` holds `query`, accents and case aside on both sides:
/// "saens" finds #saint-saëns, and "saëns" finds a tag spelled
/// #saint-saens. The one way a tag's name is searched, wherever tags are
/// listed.
pub fn tag_contains(tag: &str, query: &str) -> bool {
    folded(tag).contains(&*folded(query))
}

/// Tags A to Z with accents aside, so #saint-saëns sorts beside
/// #saint-saens and not after "z"; two that fold to the same letters are
/// in the order of their own letters.
pub fn compare_tags(a: &str, b: &str) -> Ordering {
    folded(a).cmp(&folded(b)).then_with(|| a.cmp(b))
}

/// The existing tag most like `candidate`, or none when nothing is close:
/// the same with accents, hyphens and dots ignored and an "&" read as
/// "and" or as nothing ("saint-saens" beside "saint-saëns", "r&b" beside
/// "r-and-b" or "r-b"), a plural of the other, or one edit apart (two for
/// six letters or more), where swapping two neighbors is one edit; the
/// plural and the edits are told with accents aside too. An exact match
/// is the same tag, not a similar one.
pub fn find_similar_tag<'a>(
    candidate: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let name = normalize_tag(candidate);
    if name.is_empty() {
        return None;
    }
    existing
        .into_iter()
        .filter(|&other| other != name)
        .filter_map(|other| similarity_rank(&name, other).map(|rank| (rank, other)))
        .min_by_key(|&(rank, _)| rank)
        .map(|(_, other)| other)
}

/// Lower is closer. Both are compared folded, so two tags an accent
/// apart are the closest kind.
fn similarity_rank(a: &str, b: &str) -> Option<usize> {
    let (a, b) = (folded(a), folded(b));
    let (a, b) = (&*a, &*b);
    // Each tag without hyphens and dots, its "&" left out and spelled out.
    let bare = |s: &str| {
        let plain = s.replace(['-', '.'], "");
        [plain.replace('&', ""), plain.replace('&', "and")]
    };
    let (bare_a, bare_b) = (bare(a), bare(b));
    if bare_a.iter().any(|form| bare_b.contains(form)) {
        return Some(0);
    }
    if is_plural_of(a, b) || is_plural_of(b, a) {
        return Some(1);
    }
    let limit = if a.chars().count() >= 6 { 2 } else { 1 };
    let distance = edit_distance(a, b);
    (distance <= limit).then_some(1 + distance)
}

/// The existing tag that is the same word as `name` in another form, or
/// none: the only near miss a lookup's genre is ticked for (owner's
/// decision, 2026-12-27; the cases shared with the phone are in
/// `assets/fixtures/tag_suggestions.json`). Another form is
///
/// - other joining: hyphens, dots, an "&" beside "and", "n" or nothing
///   ("hip-hop" and "hiphop", "rnb" and "r&b");
/// - British beside American spelling, word by word (`spelled`);
/// - the plural of the other ("superheroes" and "superhero").
///
/// Never a word that only looks alike: "indie-rock" is not "indie-folk"
/// and "rap" is not "trap". Of several the closest kind wins, then the
/// first by name. `find_similar_tag` is looser, since it only asks.
pub fn same_word_tag<'a>(
    name: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let forms = word_forms(name);
    existing
        .into_iter()
        .filter_map(|other| {
            let others = word_forms(other);
            let any =
                |is: fn(&str, &str) -> bool| forms.iter().any(|a| others.iter().any(|b| is(a, b)));
            if any(|a, b| a == b) {
                Some((false, other))
            } else {
                any(|a, b| is_plural_form(a, b) || is_plural_form(b, a)).then_some((true, other))
            }
        })
        .min()
        .map(|(_, other)| other)
}

/// The ways a tag reads in one piece, each word in one spelling: its "&"
/// (or "and" or "n" between two words) left out, spelled "and" and spelled
/// "n".
fn word_forms(tag: &str) -> [String; 3] {
    let plain = fold_to_ascii(tag).replace('.', "");
    let mut joined = String::with_capacity(plain.len());
    for piece in plain.split_inclusive(['-', '&']) {
        let word = piece.trim_end_matches(['-', '&']);
        joined.push_str(&spelled(word));
        joined.push_str(&piece[word.len()..]);
    }
    let joined = joined
        .replace("-and-", "&")
        .replace("-n-", "&")
        .replace('-', "");
    ["", "and", "n"].map(|and| joined.replace('&', and))
}

/// `word` in the American spelling where the British differs by rule or is
/// listed. Words it does not know come back as they are, and a word folded
/// without need ("noise") is folded on both sides.
fn spelled(word: &str) -> String {
    const WHOLE: [(&str, &str); 6] = [
        ("grey", "gray"),
        ("cosy", "cozy"),
        ("defence", "defense"),
        ("offence", "offense"),
        ("programme", "program"),
        ("programmes", "programs"),
    ];
    // In this order, the first that fits: the longer end before the shorter.
    const ENDS: [(&str, &str); 21] = [
        ("isations", "izations"),
        ("isation", "ization"),
        ("ourites", "orites"),
        ("ourite", "orite"),
        ("ouring", "oring"),
        ("oured", "ored"),
        ("ours", "ors"),
        ("our", "or"),
        ("ising", "izing"),
        ("ised", "ized"),
        ("iser", "izer"),
        ("ises", "izes"),
        ("ise", "ize"),
        ("tres", "ters"),
        ("tre", "ter"),
        ("ogues", "ogs"),
        ("ogue", "og"),
        ("lling", "ling"),
        ("lled", "led"),
        ("llers", "lers"),
        ("ller", "ler"),
    ];
    if let Some((_, american)) = WHOLE.iter().find(|(british, _)| *british == word) {
        return (*american).to_owned();
    }
    let word = if word.chars().count() >= 6 {
        word.replace("ae", "e")
    } else {
        word.to_owned()
    };
    let american = ENDS.iter().find_map(|(british, american)| {
        let stem = word.strip_suffix(british)?;
        (stem.chars().count() >= 3).then(|| format!("{stem}{american}"))
    });
    american.unwrap_or(word)
}

/// Whether `plural` is `singular` in the plural: "s", "es", "ies" for "y",
/// "ves" for "f" or "fe", "men" for "man".
fn is_plural_form(plural: &str, singular: &str) -> bool {
    is_plural_of(plural, singular)
        || [("f", "ves"), ("fe", "ves"), ("man", "men")]
            .iter()
            .any(|(one, many)| {
                singular
                    .strip_suffix(one)
                    .is_some_and(|stem| stem.len() > 1 && plural == format!("{stem}{many}"))
            })
}

fn is_plural_of(plural: &str, singular: &str) -> bool {
    plural == format!("{singular}s")
        || plural == format!("{singular}es")
        || singular
            .strip_suffix('y')
            .is_some_and(|stem| plural == format!("{stem}ies"))
}

/// Optimal string alignment distance: substitutions, insertions,
/// deletions and swaps of two neighbors each cost one.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

/// A platform as the app shows and saves it: spelled out, one spelling per
/// platform ("PS5" is "PlayStation 5").
pub fn normalize_platform(name: &str) -> String {
    let trimmed = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let key: String = trimmed
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_' | '.' | '/'))
        .collect();
    let known = match key.as_str() {
        "ps" | "ps1" | "psx" | "psone" | "playstation" | "playstation1" => "PlayStation",
        "ps2" | "playstation2" => "PlayStation 2",
        "ps3" | "playstation3" => "PlayStation 3",
        "ps4" | "playstation4" => "PlayStation 4",
        "ps5" | "playstation5" => "PlayStation 5",
        "psp" | "playstationportable" => "PlayStation Portable",
        "psvita" | "vita" | "playstationvita" => "PlayStation Vita",
        "xbox" => "Xbox",
        "xbox360" | "x360" => "Xbox 360",
        "xb1" | "xbone" | "xboxone" => "Xbox One",
        "xsx" | "xss" | "xboxseries" | "xboxseriesx" | "xboxseriess" | "xboxseriesxs"
        | "xboxseriesx|s" => "Xbox Series X|S",
        "ns" | "switch" | "nintendoswitch" => "Switch",
        "snes" | "supernintendo" | "supernintendoentertainmentsystem" => "Super Nintendo",
        "ns2" | "switch2" | "nintendoswitch2" => "Switch 2",
        "pc" | "windows" | "win" => "PC",
        "mac" | "macos" => "Mac",
        "linux" => "Linux",
        "steamdeck" => "Steam Deck",
        "ios" => "iOS",
        "android" => "Android",
        _ => return trimmed,
    };
    known.to_owned()
}

/// "PlayStation 5, PC" in an entry's `platform` field, as a list.
pub fn split_platforms(text: Option<&str>) -> Vec<String> {
    text.unwrap_or_default()
        .split(',')
        .filter(|part| !part.trim().is_empty())
        .map(normalize_platform)
        .collect()
}

/// `entry` with its creator, a song's album and its series name written as
/// the library already spells them (the phone's DESIGN.md section 2,
/// Spellings), so a lookup's "deafheaven" is saved as the "Deafheaven"
/// already there and the data repo's lists keep one heading per artist.
///
/// A name matches when it is the same with case and spacing aside, in an
/// entry of the same type (for an album, by the same artist); the first such
/// entry in `entries` gives the spelling. `before` is the entry as saved,
/// when it is an edit: a field whose name did not change apart from its case
/// keeps what was typed, since re-casing it is a correction.
pub fn with_library_spellings(
    mut entry: Entry,
    entries: &[Entry],
    before: Option<&Entry>,
) -> Entry {
    let others: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.id != entry.id && e.media == entry.media)
        .collect();
    fn spelled<'a>(
        typed: Option<String>,
        was: Option<&str>,
        known: impl Iterator<Item = Option<&'a str>>,
    ) -> Option<String> {
        let key = spelling_key(typed.as_deref());
        if key.is_empty() || key == spelling_key(was) {
            return typed;
        }
        known
            .flatten()
            .find(|name| spelling_key(Some(name)) == key)
            .map(str::to_owned)
            .or(typed)
    }

    entry.creator = spelled(
        entry.creator.take(),
        before.and_then(|b| b.creator.as_deref()),
        others.iter().map(|e| e.creator.as_deref()),
    );
    let artist = spelling_key(entry.creator.as_deref());
    if entry.album.is_some() {
        let music = entry.media == MediaType::Music;
        entry.album = spelled(
            entry.album.take(),
            before.and_then(|b| b.album.as_deref()),
            others
                .iter()
                .filter(|e| music && spelling_key(e.creator.as_deref()) == artist)
                .map(|e| match e.kind {
                    Some(EntryKind::Album) => Some(e.title.as_str()),
                    _ => e.album.as_deref(),
                }),
        );
    }
    if let Some(series) = entry.series.as_mut() {
        let name = std::mem::take(&mut series.name);
        series.name = spelled(
            Some(name),
            before
                .and_then(|b| b.series.as_ref())
                .map(|s| s.name.as_str()),
            others
                .iter()
                .map(|e| e.series.as_ref().map(|s| s.name.as_str())),
        )
        .unwrap_or_default();
    }
    entry
}

/// A name as the spellings compare it: case and runs of spaces aside.
pub fn spelling_key(name: Option<&str>) -> String {
    name.unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_take_the_library_spellings() {
        let library: crate::model::Library =
            crate::model::codec::decode(crate::fixtures::LIBRARY_JSON).unwrap();
        let entries = &library.entries;
        let dirt = library.entry("music/dirt-alice-in-chains").unwrap();

        // A new album by a known artist takes the artist's spelling.
        let mut added = dirt.clone();
        added.id = "music/facelift-alice-in-chains".into();
        added.creator = Some(" alice  IN chains".into());
        let saved = with_library_spellings(added.clone(), entries, None);
        assert_eq!(saved.creator.as_deref(), Some("Alice in Chains"));

        // A song takes the album title by the same artist, not another's.
        let mut song = added.clone();
        song.kind = Some(EntryKind::Song);
        song.album = Some("DIRT".into());
        let saved = with_library_spellings(song.clone(), entries, None);
        assert_eq!(saved.album.as_deref(), Some("Dirt"));
        song.creator = Some("Nirvana".into());
        let saved = with_library_spellings(song, entries, None);
        assert_eq!(saved.album.as_deref(), Some("DIRT"));

        // A name only re-cased in an edit keeps the new casing.
        let mut fixed = dirt.clone();
        fixed.creator = Some("Alice In Chains".into());
        let saved = with_library_spellings(fixed, entries, Some(dirt));
        assert_eq!(saved.creator.as_deref(), Some("Alice In Chains"));

        // A series takes the spelling within its type.
        let two_towers = library
            .entry("movies/the-lord-of-the-rings-the-two-towers-2002")
            .unwrap();
        let mut king = two_towers.clone();
        king.id = "movies/the-return-of-the-king-2003".into();
        king.series.as_mut().unwrap().name = "the lord of the rings".into();
        let saved = with_library_spellings(king.clone(), entries, None);
        assert_eq!(saved.series.unwrap().name, "The Lord of the Rings");
        king.media = MediaType::Games;
        let saved = with_library_spellings(king, entries, None);
        assert_eq!(saved.series.unwrap().name, "the lord of the rings");

        // A name nothing else has is kept as typed.
        added.creator = Some("deafheaven".into());
        let saved = with_library_spellings(added, entries, None);
        assert_eq!(saved.creator.as_deref(), Some("deafheaven"));
    }

    #[test]
    fn slugs_fold_and_drop_apostrophes() {
        assert_eq!(slugify("Salem's Lot"), "salems-lot");
        assert_eq!(slugify("Amélie"), "amelie");
        assert_eq!(slugify("Jo Nesbø"), "jo-nesbo");
        assert_eq!(slugify("  Dune: Part Two! "), "dune-part-two");
    }

    #[test]
    fn entry_ids_follow_the_phone_and_stay_unique() {
        let existing = ["movies/the-mummy-1999"];
        assert_eq!(
            entry_id(MediaType::Movies, "The Mummy", Some(1999), None, existing),
            "movies/the-mummy-1999-2"
        );
        assert_eq!(
            entry_id(
                MediaType::Music,
                "Dirt",
                Some(1992),
                Some("Alice in Chains"),
                existing
            ),
            "music/dirt-alice-in-chains"
        );
        assert_eq!(
            entry_id(MediaType::Books, "", None, None, existing),
            "books/untitled"
        );
    }

    #[test]
    fn tags_are_cleaned_to_the_tag_rule() {
        assert_eq!(normalize_tag("#Science Fiction"), "science-fiction");
        assert_eq!(normalize_tag("2.5D"), "2.5d");
        assert_eq!(normalize_tag("rock 'n' roll"), "rock-n-roll");
        assert_eq!(normalize_tag("...dark..."), "dark");
    }

    #[test]
    fn a_tag_keeps_its_accents_and_the_letters_of_any_script() {
        assert_eq!(normalize_tag("Saint-Saëns"), "saint-saëns");
        assert_eq!(normalize_tag("Duruflé"), "duruflé");
        assert_eq!(normalize_tag("#Jo Nesbø"), "jo-nesbø");
        assert_eq!(normalize_tag("ÉMILE  Zola"), "émile-zola");
        assert_eq!(normalize_tag("Straße"), "straße");
        assert_eq!(normalize_tag("Чайковский"), "чайковский");
        assert_eq!(normalize_tag("久石 譲"), "久石-譲");
        assert_eq!(normalize_tag("Sinéad O’Connor"), "sinéad-oconnor");
        assert_eq!(normalize_tag("café & crème"), "café&crème");
        // Only the digits 0 to 9 count, and a dot only between them.
        assert_eq!(normalize_tag("é.5"), "é-5");
        assert_eq!(normalize_tag("٣ rock"), "rock");
        assert_eq!(normalize_tag("«noir»"), "noir");
        // Plain ASCII is cleaned as it always was.
        assert_eq!(normalize_tag("Saint-Saens"), "saint-saens");
        assert_eq!(normalize_tag("Rock 'n' Roll 2.5D!"), "rock-n-roll-2.5d");
    }

    #[test]
    fn tags_an_accent_apart_are_similar_not_the_same() {
        assert_eq!(
            find_similar_tag("saint-saens", ["saint-saëns"]),
            Some("saint-saëns")
        );
        assert_eq!(
            find_similar_tag("Saint-Saëns", ["saint-saens"]),
            Some("saint-saens")
        );
        assert_eq!(
            find_similar_tag("saint-saëns", ["saint-saëns"]),
            None,
            "the same tag"
        );
        // The closest kind: it wins over a plural and over an edit.
        assert_eq!(
            find_similar_tag("durufle", ["durufles", "durufla", "duruflé"]),
            Some("duruflé")
        );
        // Plurals and edits are told with accents aside too.
        assert_eq!(find_similar_tag("cafes", ["café"]), Some("café"));
        assert_eq!(find_similar_tag("dvorak", ["dvořák"]), Some("dvořák"));
        assert_eq!(find_similar_tag("dvorac", ["dvořák"]), Some("dvořák"));
        assert_eq!(find_similar_tag("bartók", ["mozart"]), None);
    }

    #[test]
    fn tags_are_searched_and_sorted_with_accents_aside() {
        assert!(tag_contains("saint-saëns", "saens"));
        assert!(tag_contains("saint-saëns", "saëns"));
        assert!(tag_contains("saint-saens", "saëns"));
        assert!(tag_contains("saint-saëns", "SAËNS"));
        assert!(tag_contains("horror", "orr"));
        assert!(tag_contains("r&b", "r&"));
        assert!(!tag_contains("saint-saëns", "sans"));
        assert!(tag_contains("straße", "strasse"));

        let mut tags = ["zappa", "saint-saëns", "satie", "saint-saens", "émile"];
        tags.sort_by(|a, b| compare_tags(a, b));
        assert_eq!(
            tags,
            ["émile", "saint-saens", "saint-saëns", "satie", "zappa"]
        );
    }

    #[test]
    fn a_tag_keeps_an_ampersand_between_two_letters_or_digits() {
        assert_eq!(normalize_tag("#R&B"), "r&b");
        assert_eq!(normalize_tag("r & b"), "r&b");
        assert_eq!(normalize_tag("Rock & Roll"), "rock&roll");
        assert_eq!(normalize_tag("drum&bass"), "drum&bass");
        assert_eq!(normalize_tag("drum-&-bass"), "drum&bass");
        assert_eq!(normalize_tag("drum -&bass"), "drum&bass");
        assert_eq!(normalize_tag("r&&b"), "r&b");
        assert_eq!(normalize_tag("r & & b"), "r&b");
        assert_eq!(normalize_tag("&rb&"), "rb");
        assert_eq!(normalize_tag("- & r&b & -"), "r&b");
        assert_eq!(normalize_tag("&"), "");
        assert_eq!(normalize_tag("2.5&3"), "2.5&3");
        assert_eq!(normalize_tag("2.&5"), "2&5", "a dot only between digits");
    }

    #[test]
    fn an_ampersand_reads_as_and_or_as_nothing_in_the_similar_tag_check() {
        for close in ["rnb", "r-and-b", "r-b", "rb", "randb"] {
            assert_eq!(find_similar_tag("r&b", [close]), Some(close));
            assert_eq!(find_similar_tag(close, ["r&b"]), Some("r&b"));
        }
        assert_eq!(find_similar_tag("R & B", ["r&b"]), None, "the same tag");
        assert_eq!(
            find_similar_tag("drum-and-bass", ["drums", "drum&bass"]),
            Some("drum&bass")
        );
        assert_eq!(find_similar_tag("rock&roll", ["rock", "pop"]), None);
    }

    /// The cases the phone runs too.
    #[test]
    fn the_same_word_in_another_form_is_the_tag_there_is() {
        let cases = crate::fixtures::shared_cases("tag_suggestions.json");
        for case in cases["words"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let existing = case["existing"].as_array().unwrap();
            let existing = existing.iter().map(|tag| tag.as_str().unwrap());
            assert_eq!(
                same_word_tag(name, existing),
                case["tag"].as_str(),
                "{case}"
            );
        }
    }

    #[test]
    fn similar_tags_are_found_before_creating_one() {
        let existing = ["scifi", "horror", "comedy", "metroidvania"];
        assert_eq!(find_similar_tag("sci-fi", existing), Some("scifi"));
        assert_eq!(find_similar_tag("jorror", existing), Some("horror"));
        assert_eq!(find_similar_tag("comedies", existing), Some("comedy"));
        assert_eq!(
            find_similar_tag("metroidvnaia", existing),
            Some("metroidvania")
        );
        assert_eq!(find_similar_tag("western", existing), None);
        assert_eq!(find_similar_tag("horror", existing), None, "the same tag");
    }

    #[test]
    fn the_similar_tag_check_folds_case_and_punctuation_and_prefers_the_closest() {
        let existing = [
            "scifi",
            "sci-fi-horror",
            "rpg",
            "arpg",
            "comedy",
            "comedies-of-manners",
        ];
        // Case, spaces and hyphens fold before comparing.
        assert_eq!(find_similar_tag("Sci Fi", existing), Some("scifi"));
        assert_eq!(find_similar_tag("SCI-FI", existing), Some("scifi"));
        // A short tag allows one edit, a long one two.
        assert_eq!(find_similar_tag("rpgs", existing), Some("rpg"), "a plural");
        assert_eq!(find_similar_tag("rpb", existing), Some("rpg"));
        assert_eq!(
            find_similar_tag("rxx", existing),
            None,
            "two edits on a short tag"
        );
        assert_eq!(find_similar_tag("comedx", existing), Some("comedy"));
        assert_eq!(
            find_similar_tag("comdey", existing),
            Some("comedy"),
            "a swap"
        );
        // The closest wins: the same letters beat a plural beats an edit.
        assert_eq!(find_similar_tag("comedies", existing), Some("comedy"));
        assert_eq!(find_similar_tag("", existing), None);
    }

    #[test]
    fn platforms_are_spelled_out() {
        assert_eq!(normalize_platform("PS5"), "PlayStation 5");
        assert_eq!(normalize_platform(" nintendo  switch "), "Switch");
        assert_eq!(normalize_platform("Amiga"), "Amiga");
        assert_eq!(normalize_platform("SNES"), "Super Nintendo");
        assert_eq!(split_platforms(Some("ps5, PC,")), ["PlayStation 5", "PC"]);
    }
}
