//! Everything there is to choose from, and finding it.

use std::sync::Arc;

use tonebench_dsp::{Descriptor, Kind};

use super::super::{
    effects,
    library::models::{Gear, Model},
};
use crate::gear::Stomp;

/// Something the drawer lists.
#[derive(Clone, Debug)]
pub enum Item {
    /// An effect that needs no file.
    Effect(&'static Descriptor),
    /// An amp, cab or captured pedal.
    Model(Arc<Model>),
    /// Adds files for this effect to the list, from this section.
    Add(&'static Descriptor, Kind),
}

impl Item {
    /// The section it is in.
    pub fn kind(&self) -> Kind {
        match self {
            Self::Effect(effect) => effect.kind,
            Self::Add(_, kind) => *kind,
            Self::Model(model) => model.kind,
        }
    }

    /// What it puts on the board.
    pub fn gear(&self) -> Option<Gear> {
        match self {
            Self::Effect(effect) => Some(Gear::from(*effect)),
            Self::Model(model) => Some(Gear::from(&**model)),
            Self::Add(..) => None,
        }
    }
}

/// Every kind of gear there is, in order. No effect is an amp and cab in one, but
/// captures are.
pub fn sections() -> Vec<Kind> {
    let effects = effects::all().map(|effect| effect.kind);
    let mut kinds: Vec<_> = effects.chain([Kind::AmpCab]).collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

/// Effects that are `wanted`, amps and cabs that every word of `search` says
/// something about, by kind. The plain one of each kind comes first, then those that
/// follow a well-known pedal, by name. When searching, what is called or is a kind of
/// what was typed comes before what only mentions it.
pub fn matching(
    search: &str,
    models: &[Arc<Model>],
    wanted: impl Fn(&Descriptor) -> bool,
) -> Vec<Item> {
    struct Match {
        item: Item,
        is_close: bool,
        /// Within its kind.
        order: (u8, String),
    }
    let search = search.to_lowercase();
    let has_all = |text: &str| search.split_whitespace().all(|word| text.contains(word));
    // Whether it matches, and closely.
    let judge = |title: &str, about: &str| {
        let is_close = has_all(title);
        let matches = is_close || has_all(&format!("{title} {}", about.to_lowercase()));
        matches.then_some(is_close)
    };
    let mut found = Vec::new();
    for effect in effects::all() {
        let (name, kind) = (effect.name, effect.kind.plural());
        if effects::file_need(effect).is_some() {
            // Not of use without a file, so its files are listed instead.
            let mut kinds = vec![effect.kind];
            if effect.kind == Kind::Amp {
                kinds.push(Kind::AmpCab);
                kinds.extend(Stomp::ALL.map(Stomp::kind));
            }
            for kind in kinds {
                let stomp = Stomp::of(kind).map_or("", Stomp::name);
                let title = format!("add {} {stomp} model", kind.plural()).to_lowercase();
                if has_all(&title) {
                    found.push(Match {
                        item: Item::Add(effect, kind),
                        is_close: true,
                        order: (0, String::new()),
                    });
                }
            }
        } else if wanted(effect) {
            let inspired = effect.inspired_by.unwrap_or_default();
            let title = format!("{name} {kind} {inspired}").to_lowercase();
            found.extend(judge(&title, effect.about).map(|is_close| Match {
                item: Item::Effect(effect),
                is_close,
                order: (1 + u8::from(!inspired.is_empty()), name.to_lowercase()),
            }));
        }
    }
    for (index, model) in models.iter().enumerate() {
        found.extend(judge(&model.title, &model.about).map(|is_close| Match {
            item: Item::Model(model.clone()),
            is_close,
            // They are in order already.
            order: (1, format!("{index:08}")),
        }));
    }
    // A whole kind moves up with its best match, so that kinds stay together.
    let close: Vec<Kind> = (found.iter().filter(|found| found.is_close))
        .map(|found| found.item.kind())
        .collect();
    found.sort_by_cached_key(|found| {
        let kind = found.item.kind();
        (
            !close.contains(&kind),
            kind,
            !found.is_close,
            found.order.clone(),
        )
    });
    found.into_iter().map(|found| found.item).collect()
}

#[cfg(test)]
mod tests {
    use tonebench_engine::SPLIT;

    use super::*;

    fn ids(items: &[Item]) -> Vec<&'static str> {
        let effects = items.iter().filter_map(|item| match item {
            Item::Effect(effect) => Some(effect.id),
            _ => None,
        });
        effects.collect()
    }

    #[test]
    fn search_matches_words_in_any_order() {
        let names = |search| ids(&matching(search, &[], |_| true));
        assert!(names("eq para").contains(&"eq"));
        assert!(names("PARAMETRIC").contains(&"eq"));
        assert!(names("no such pedal").is_empty());
        // Kinds come first, and in each the plain effect before the classics.
        let fuzzes = names("fuzz");
        assert_eq!(fuzzes[0], "fuzz");
        let drives = names("overdrive");
        assert_eq!(drives[0], "overdrive");
        assert!(drives.contains(&"emerald") && drives.contains(&"halcyon"));
        // Classics are found by the pedal they follow.
        assert_eq!(names("tube screamer")[0], "emerald");
        // All but the two that are listed by their files.
        assert_eq!(names("").len(), effects::all().count() - 2);
        assert!(names("split").contains(&SPLIT.id));
        assert!(matching("parametric", &[], |effect| effect.id != "eq").is_empty());
    }

    #[test]
    fn every_effect_is_described_and_each_kind_is_listed_once() {
        for search in ["", "drive", "a", "boss"] {
            let found = matching(search, &[], |_| true);
            let groups = found.chunk_by(|a, b| a.kind() == b.kind());
            let mut kinds: Vec<_> = groups.map(|group| group[0].kind()).collect();
            let count = kinds.len();
            kinds.sort_unstable();
            kinds.dedup();
            assert_eq!(kinds.len(), count, "{search:?}");
        }
        for effect in effects::all() {
            let about = effect.about;
            assert!(about.ends_with('.'), "{}: {about}", effect.id);
            assert!((40..=220).contains(&about.len()), "{}: {about}", effect.id);
        }
    }
}
