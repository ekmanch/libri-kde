use serde::{Deserialize, Serialize};

use super::MediaType;

/// Tag categories, in display order, which is also their order in
/// `library.json`. The JSON keys of the `tags` map are the display names.
/// The list is the phone's (its DESIGN.md section 7, settled with it on
/// 2026-10-24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TagCategory {
    /// Genres for movies, shows, books and anime.
    #[serde(rename = "Genres")]
    Genres,
    #[serde(rename = "Game genres")]
    GameGenres,
    #[serde(rename = "Music genres")]
    MusicGenres,
    #[serde(rename = "Mood")]
    Mood,
    #[serde(rename = "Season")]
    Season,
    /// The language the work is in (#japanese, #swedish), one per tag.
    #[serde(rename = "Languages")]
    Languages,
    /// A creator tag's group is the person's or studio's main role, not the
    /// entry's type: #stephen-king is an author even on a movie, and
    /// Directors also holds showrunners and anime directors.
    #[serde(rename = "Authors")]
    Authors,
    #[serde(rename = "Directors")]
    Directors,
    /// The cast of movies and shows.
    #[serde(rename = "Actors")]
    Actors,
    /// The composers of classical music (#beethoven, #saint-saëns). Music
    /// only, and optional: a library without composer tags has the group
    /// only once Settings › Music turns it on (`available`; owner's
    /// decision of 2026-12-20). Not a creator group: no tag is made into
    /// it from an entry's creator field, it is not followed, and no lookup
    /// suggests into it.
    #[serde(rename = "Composers")]
    Composers,
    #[serde(rename = "Studios")]
    Studios,
    /// Where a movie or show first came out (#netflix, #hbo), whether the
    /// platform made it or bought it. Movies and shows only.
    #[serde(rename = "Streaming")]
    Streaming,
    #[serde(rename = "Animation style")]
    AnimationStyle,
    #[serde(rename = "Other")]
    Other,
}

impl TagCategory {
    pub const ALL: [TagCategory; 14] = [
        TagCategory::Genres,
        TagCategory::GameGenres,
        TagCategory::MusicGenres,
        TagCategory::Mood,
        TagCategory::Season,
        TagCategory::Languages,
        TagCategory::Authors,
        TagCategory::Directors,
        TagCategory::Actors,
        TagCategory::Composers,
        TagCategory::Studios,
        TagCategory::Streaming,
        TagCategory::AnimationStyle,
        TagCategory::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TagCategory::Genres => "Genres",
            TagCategory::GameGenres => "Game genres",
            TagCategory::MusicGenres => "Music genres",
            TagCategory::Mood => "Mood",
            TagCategory::Season => "Season",
            TagCategory::Languages => "Languages",
            TagCategory::Authors => "Authors",
            TagCategory::Directors => "Directors",
            TagCategory::Actors => "Actors",
            TagCategory::Composers => "Composers",
            TagCategory::Studios => "Studios",
            TagCategory::Streaming => "Streaming",
            TagCategory::AnimationStyle => "Animation style",
            TagCategory::Other => "Other",
        }
    }

    /// The category as a role after a tag in more than one category:
    /// "#clint-eastwood · Actor", "#sports · Game genre", "#spanish ·
    /// Language".
    pub fn role_label(self) -> &'static str {
        match self {
            TagCategory::Genres => "Genre",
            TagCategory::GameGenres => "Game genre",
            TagCategory::MusicGenres => "Music genre",
            TagCategory::Mood => "Mood",
            TagCategory::Season => "Season",
            TagCategory::Languages => "Language",
            TagCategory::Authors => "Author",
            TagCategory::Directors => "Director",
            TagCategory::Actors => "Actor",
            TagCategory::Composers => "Composer",
            TagCategory::Studios => "Studio",
            TagCategory::Streaming => "Streaming",
            TagCategory::AnimationStyle => "Animation style",
            TagCategory::Other => "Other",
        }
    }

    /// The role in lower case with its article: "an actor", "a game genre",
    /// "a language", for the usage line of the categories dialog ("as an
    /// actor on 4"). Streaming and Other are no countable role, so they
    /// stand bare: "as streaming on 2", "as other on 3".
    pub fn role_with_article(self) -> String {
        let role = self.role_label().to_lowercase();
        if matches!(self, TagCategory::Streaming | TagCategory::Other) {
            return role;
        }
        let article = if role.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        format!("{article} {role}")
    }

    /// The line under a tag the picker offers to add to this category:
    /// "Not an actor tag yet", "Not a music genre tag yet" (the rows are
    /// among people and among genres only; the wording covers every
    /// category all the same: "Not a language tag yet", "Not in Other
    /// yet").
    pub fn not_yet_label(self) -> String {
        if self == TagCategory::Other {
            return "Not in Other yet".to_owned();
        }
        let role = self.role_label().to_lowercase();
        let article = if role.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        format!("Not {article} {role} tag yet")
    }

    /// The category a new tag starts on: game genres for a game, music
    /// genres for music, genres otherwise.
    pub fn default_for(media: MediaType) -> TagCategory {
        match media {
            MediaType::Games => TagCategory::GameGenres,
            MediaType::Music => TagCategory::MusicGenres,
            _ => TagCategory::Genres,
        }
    }

    /// Whether the tag picker lists this category for an entry of `media`
    /// before anything is typed: game genres only for games, music genres
    /// only for music, actors and streaming only for movies and shows,
    /// composers only for music. A search finds every tag.
    pub fn offered_for(self, media: MediaType) -> bool {
        match self {
            TagCategory::GameGenres => media == MediaType::Games,
            TagCategory::MusicGenres => media == MediaType::Music,
            TagCategory::Actors => matches!(media, MediaType::Movies | MediaType::Shows),
            _ => self.used_for(media),
        }
    }

    /// Whether an entry of `media` can have tags of this category at all:
    /// Streaming is for movies and shows only and Composers for music
    /// only, so the new-tag dialog and the Filter popover leave them out
    /// for the other types. Every other category is for every type.
    pub fn used_for(self, media: MediaType) -> bool {
        match self {
            TagCategory::Streaming => matches!(media, MediaType::Movies | MediaType::Shows),
            TagCategory::Composers => media == MediaType::Music,
            _ => true,
        }
    }

    /// Whether the dialogs that file a tag (New tag, Categories, the
    /// picker's "+ Add to another category") offer this category for an
    /// entry of `media`: one the type uses, and Composers only while the
    /// group is active (`composers`: Settings › Music has it on, or the
    /// library holds a composer tag). Every other category is always
    /// there.
    pub fn available(self, media: MediaType, composers: bool) -> bool {
        self.used_for(media) && (self != TagCategory::Composers || composers)
    }

    /// Whether a tag of this category can also be in `other`: any two
    /// categories but Season, whose tags drive the seasonal lists and are
    /// in Season alone (owner's decision of 2026-12-20; people with people
    /// and genres with genres only before). A category never shares with
    /// itself.
    pub fn shares_with(self, other: TagCategory) -> bool {
        other != self && self != TagCategory::Season && other != TagCategory::Season
    }

    /// The categories the picker's per-category "+ Add to Actors" rows
    /// work among, this one included: the three people groups, the three
    /// genre groups, none for the rest. Only those rows go by it, as they
    /// did before 2026-12-20; what a tag may share is `shares_with`.
    pub fn kin(self) -> &'static [TagCategory] {
        const PEOPLE: [TagCategory; 3] = [
            TagCategory::Authors,
            TagCategory::Directors,
            TagCategory::Actors,
        ];
        const GENRES: [TagCategory; 3] = [
            TagCategory::Genres,
            TagCategory::GameGenres,
            TagCategory::MusicGenres,
        ];
        if PEOPLE.contains(&self) {
            &PEOPLE
        } else if GENRES.contains(&self) {
            &GENRES
        } else {
            &[]
        }
    }

    /// Whether a tag in `categories` can take this one too: it is in
    /// neither this one nor Season, and this one is not Season. Not for a
    /// tag in no category (a new one takes any).
    pub fn can_join(self, categories: &[TagCategory]) -> bool {
        !categories.is_empty() && categories.iter().all(|c| c.shares_with(self))
    }

    /// Whether `categories` is a set a tag can be in: Season alone, or one
    /// or more of the other thirteen.
    pub fn valid_set(categories: &[TagCategory]) -> bool {
        !categories.is_empty()
            && (categories.len() == 1 || !categories.contains(&TagCategory::Season))
    }

    /// `picked` after a click on `category`'s chip in the dialogs that pick
    /// a tag's categories, in category order: the chip goes on or off, and
    /// Season stands alone, so picking it unpicks the rest and picking
    /// another unpicks Season. The last one can go off; the dialog that
    /// needs one says so.
    pub fn toggled(picked: &[TagCategory], category: TagCategory) -> Vec<TagCategory> {
        if picked.contains(&category) {
            return picked.iter().copied().filter(|c| *c != category).collect();
        }
        if category == TagCategory::Season {
            return vec![category];
        }
        TagCategory::ALL
            .into_iter()
            .filter(|c| *c == category || (picked.contains(c) && *c != TagCategory::Season))
            .collect()
    }
}

/// "#clint-eastwood · Director, Actor": a tag with the roles it has here.
/// With no `categories` (a tag in one category) just "#tag".
pub fn tag_label(tag: &str, categories: &[TagCategory]) -> String {
    let roles: Vec<&str> = categories.iter().map(|c| c.role_label()).collect();
    if roles.is_empty() {
        format!("#{tag}")
    } else {
        format!("#{tag} · {}", roles.join(", "))
    }
}

/// The key tags sort by within a group: the tag itself, a leading "the"
/// ignored, so people sort by first name.
pub fn tag_sort_key(tag: &str) -> &str {
    tag.strip_prefix("the-").unwrap_or(tag)
}

/// `tags` A to Z by [`tag_sort_key`] with accents aside
/// ([`compare_tags`](super::text::compare_tags): #saint-saëns beside
/// #saint-saens), ties by the whole tag.
pub fn sort_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut list: Vec<&str> = tags.into_iter().collect();
    list.sort_by(|a, b| super::text::compare_tags(tag_sort_key(a), tag_sort_key(b)).then(a.cmp(b)));
    list
}

/// "Stephen King" for #stephen-king: the words capitalized, for the rows of
/// a long group. An "&" stands between its words ("Simon & Garfunkel"),
/// or joins them when one is a single letter ("R&B").
pub fn tag_display_name(tag: &str) -> String {
    let capitalized = |word: &str| {
        let mut chars = word.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
            None => String::new(),
        }
    };
    tag.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let parts: Vec<&str> = w.split('&').filter(|p| !p.is_empty()).collect();
            let joined = parts.iter().any(|p| p.chars().count() == 1);
            parts
                .iter()
                .map(|p| capitalized(p))
                .collect::<Vec<_>>()
                .join(if joined { "&" } else { " & " })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_is_in_declaration_order_and_names_match_the_json_keys() {
        assert!(TagCategory::ALL.is_sorted());
        assert_eq!(TagCategory::ALL.len(), 14);
        for category in TagCategory::ALL {
            let json = serde_json::to_string(&category).unwrap();
            assert_eq!(json, format!("\"{}\"", category.name()));
        }
    }

    #[test]
    fn the_two_new_categories_sit_where_the_phone_puts_them() {
        let names: Vec<&str> = TagCategory::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(names[4..7], ["Season", "Languages", "Authors"]);
        assert_eq!(names[8..11], ["Actors", "Composers", "Studios"]);
        assert_eq!(
            names[10..14],
            ["Studios", "Streaming", "Animation style", "Other"]
        );
    }

    #[test]
    fn every_category_shares_with_every_other_but_season() {
        for a in TagCategory::ALL {
            assert!(!a.shares_with(a), "{a:?} with itself");
            for b in TagCategory::ALL {
                let season = a == TagCategory::Season || b == TagCategory::Season;
                assert_eq!(a.shares_with(b), a != b && !season, "{a:?} with {b:?}");
            }
        }
        assert_eq!(
            TagCategory::Directors.kin(),
            [
                TagCategory::Authors,
                TagCategory::Directors,
                TagCategory::Actors
            ]
        );
        assert!(TagCategory::GameGenres.kin().contains(&TagCategory::Genres));
        assert!(TagCategory::Languages.kin().is_empty());
        assert!(TagCategory::MusicGenres.can_join(&[TagCategory::Languages]));
        assert!(TagCategory::Actors.can_join(&[TagCategory::Genres, TagCategory::Other]));
        assert!(!TagCategory::Languages.can_join(&[TagCategory::Languages]));
        assert!(!TagCategory::Genres.can_join(&[TagCategory::Season]));
        assert!(!TagCategory::Season.can_join(&[TagCategory::Mood]));
        assert!(!TagCategory::Genres.can_join(&[]));

        assert!(TagCategory::valid_set(&[TagCategory::Season]));
        assert!(TagCategory::valid_set(&[
            TagCategory::MusicGenres,
            TagCategory::Languages
        ]));
        assert!(!TagCategory::valid_set(&[
            TagCategory::Season,
            TagCategory::Mood
        ]));
        assert!(!TagCategory::valid_set(&[]));
    }

    #[test]
    fn a_chip_goes_on_or_off_and_season_stands_alone() {
        let picked = TagCategory::toggled(&[TagCategory::Languages], TagCategory::MusicGenres);
        assert_eq!(
            picked,
            [TagCategory::MusicGenres, TagCategory::Languages],
            "in category order"
        );
        let season = TagCategory::toggled(&picked, TagCategory::Season);
        assert_eq!(season, [TagCategory::Season], "Season unpicks the rest");
        assert_eq!(
            TagCategory::toggled(&season, TagCategory::Mood),
            [TagCategory::Mood],
            "another unpicks Season"
        );
        assert_eq!(
            TagCategory::toggled(&picked, TagCategory::Languages),
            [TagCategory::MusicGenres]
        );
        assert!(TagCategory::toggled(&season, TagCategory::Season).is_empty());
    }

    #[test]
    fn every_category_has_a_role() {
        let roles: Vec<&str> = TagCategory::ALL
            .into_iter()
            .filter(|c| *c != TagCategory::Season)
            .map(|c| c.role_label())
            .collect();
        assert_eq!(
            roles,
            [
                "Genre",
                "Game genre",
                "Music genre",
                "Mood",
                "Language",
                "Author",
                "Director",
                "Actor",
                "Composer",
                "Studio",
                "Streaming",
                "Animation style",
                "Other"
            ]
        );
        assert_eq!(
            tag_label(
                "spanish",
                &[TagCategory::MusicGenres, TagCategory::Languages]
            ),
            "#spanish · Music genre, Language"
        );
        assert_eq!(TagCategory::Languages.role_with_article(), "a language");
        assert_eq!(
            TagCategory::AnimationStyle.role_with_article(),
            "an animation style"
        );
        assert_eq!(TagCategory::Streaming.role_with_article(), "streaming");
        assert_eq!(TagCategory::Other.role_with_article(), "other");
        assert_eq!(
            TagCategory::MusicGenres.not_yet_label(),
            "Not a music genre tag yet"
        );
        assert_eq!(
            TagCategory::Languages.not_yet_label(),
            "Not a language tag yet"
        );
        assert_eq!(TagCategory::Actors.not_yet_label(), "Not an actor tag yet");
        assert_eq!(TagCategory::Other.not_yet_label(), "Not in Other yet");
    }

    /// Composers reads as any role, shares as any category but Season, is
    /// no kin of the people groups, and is for music only, and offered
    /// to file a tag under only while the group is active.
    #[test]
    fn composers_is_a_music_only_category_that_can_be_off() {
        let composers = TagCategory::Composers;
        assert_eq!(serde_json::to_string(&composers).unwrap(), "\"Composers\"");
        assert_eq!(
            tag_label("max-richter", &[composers]),
            "#max-richter · Composer"
        );
        assert_eq!(composers.role_with_article(), "a composer");
        assert_eq!(composers.not_yet_label(), "Not a composer tag yet");
        assert!(composers.shares_with(TagCategory::Other));
        assert!(composers.can_join(&[TagCategory::Authors, TagCategory::MusicGenres]));
        assert!(!composers.shares_with(TagCategory::Season));
        assert!(composers.kin().is_empty());
        assert!(!TagCategory::Authors.kin().contains(&composers));
        assert_eq!(
            TagCategory::toggled(&[TagCategory::Other], composers),
            [composers, TagCategory::Other]
        );

        for media in MediaType::ALL {
            let music = media == MediaType::Music;
            assert_eq!(composers.used_for(media), music, "{media:?}");
            assert_eq!(composers.offered_for(media), music, "{media:?}");
            assert_eq!(composers.available(media, true), music, "{media:?}");
            assert!(!composers.available(media, false), "{media:?}");
            // The other categories do not go by the switch.
            for other in TagCategory::ALL {
                if other != composers {
                    assert_eq!(
                        other.available(media, false),
                        other.used_for(media),
                        "{other:?}"
                    );
                }
            }
        }
        assert_ne!(TagCategory::default_for(MediaType::Music), composers);
    }

    #[test]
    fn streaming_is_for_movies_and_shows_only() {
        assert!(TagCategory::Streaming.used_for(MediaType::Movies));
        assert!(TagCategory::Streaming.offered_for(MediaType::Shows));
        assert!(!TagCategory::Streaming.used_for(MediaType::Anime));
        assert!(!TagCategory::Streaming.offered_for(MediaType::Books));
        assert!(TagCategory::Languages.used_for(MediaType::Games));
        assert!(TagCategory::Actors.used_for(MediaType::Books));
        assert!(!TagCategory::Actors.offered_for(MediaType::Books));
    }

    #[test]
    fn labels_and_sorting_follow_the_phone() {
        assert_eq!(
            tag_label(
                "clint-eastwood",
                &[TagCategory::Directors, TagCategory::Actors]
            ),
            "#clint-eastwood · Director, Actor"
        );
        assert_eq!(tag_label("horror", &[]), "#horror");
        assert_eq!(TagCategory::Actors.role_with_article(), "an actor");
        assert_eq!(TagCategory::GameGenres.role_with_article(), "a game genre");
        assert_eq!(
            sort_tags(["the-cramps", "stephen-king", "bram-stoker"]),
            ["bram-stoker", "the-cramps", "stephen-king"]
        );
        // Accents aside: "é" sorts as "e", not after "z".
        assert_eq!(
            sort_tags(["zappa", "saint-saëns", "the-édith", "satie", "saint-saens"]),
            ["the-édith", "saint-saens", "saint-saëns", "satie", "zappa"]
        );
        assert_eq!(tag_display_name("saint-saëns"), "Saint Saëns");
        assert_eq!(tag_display_name("émile-zola"), "Émile Zola");
        assert_eq!(tag_display_name("ursula-k-le-guin"), "Ursula K Le Guin");
        assert_eq!(tag_display_name("r&b"), "R&B");
        assert_eq!(tag_display_name("simon&garfunkel"), "Simon & Garfunkel");
    }
}
