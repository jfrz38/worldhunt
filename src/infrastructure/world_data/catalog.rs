use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
};

use serde::Deserialize;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::domain::{
    CountryId, GuessInput,
    ports::{CountryCatalog, CountrySuggestion},
};
use crate::infrastructure::language::Language;

const EXPECTED_COUNTRY_COUNT: usize = 196;

#[derive(Deserialize)]
struct CatalogFile {
    countries: Vec<CatalogCountry>,
}

#[derive(Deserialize)]
struct CatalogCountry {
    iso3: String,
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Deserialize)]
struct SpanishCatalogFile {
    names: HashMap<String, String>,
    #[serde(default)]
    aliases: HashMap<String, Vec<String>>,
}

pub(super) struct RuntimeCountryCatalog {
    playable: Vec<CountryId>,
    english: NamesIndex,
    spanish: NamesIndex,
    language: Cell<Language>,
}

struct NamesIndex {
    canonical_names: Vec<String>,
    names: HashMap<String, CountryId>,
    search_names: Vec<(String, String, CountryId, bool)>,
}

impl RuntimeCountryCatalog {
    pub(super) fn load(country_count: u16) -> Result<Self, String> {
        let catalog: CatalogFile = toml::from_str(include_str!("../../../data/countries.toml"))
            .map_err(|error| format!("embedded country catalog is invalid: {error}"))?;
        let spanish: SpanishCatalogFile =
            toml::from_str(include_str!("../../../data/countries.es.toml"))
                .map_err(|error| format!("embedded Spanish country catalog is invalid: {error}"))?;
        if catalog.countries.len() != EXPECTED_COUNTRY_COUNT
            || catalog.countries.len() != usize::from(country_count)
        {
            return Err("embedded country catalog does not match world data".to_owned());
        }

        let mut english = NamesIndex::new();
        let mut spanish_index = NamesIndex::new();
        let mut spanish_names = spanish.names;
        let mut spanish_aliases = spanish.aliases;
        for (index, country) in catalog.countries.into_iter().enumerate() {
            let id = CountryId::new(index as u16);
            let localized = spanish_names
                .remove(&country.iso3)
                .ok_or_else(|| format!("missing Spanish country name for {}", country.iso3))?;
            english.add(id, country.name, country.aliases)?;
            spanish_index.add(
                id,
                localized,
                spanish_aliases.remove(&country.iso3).unwrap_or_default(),
            )?;
        }
        if !spanish_names.is_empty() || !spanish_aliases.is_empty() {
            return Err("Spanish country catalog contains unknown ISO3 codes".to_owned());
        }
        Ok(Self {
            playable: (0..country_count).map(CountryId::new).collect(),
            english,
            spanish: spanish_index,
            language: Cell::new(Language::En),
        })
    }

    pub(super) fn set_language(&self, language: Language) {
        self.language.set(language);
    }

    fn active(&self) -> &NamesIndex {
        match self.language.get() {
            Language::En => &self.english,
            Language::Es => &self.spanish,
        }
    }
}

impl NamesIndex {
    fn new() -> Self {
        Self {
            canonical_names: Vec::new(),
            names: HashMap::new(),
            search_names: Vec::new(),
        }
    }

    fn add(&mut self, id: CountryId, name: String, aliases: Vec<String>) -> Result<(), String> {
        self.canonical_names.push(name.clone());
        for (canonical, value) in
            std::iter::once((true, name)).chain(aliases.into_iter().map(|value| (false, value)))
        {
            let normalized = normalize_name(&value);
            if normalized.is_empty() {
                return Err("embedded country catalog has empty names".to_owned());
            }
            self.search_names
                .push((normalized.clone(), value, id, canonical));
            if let Some(previous) = self.names.insert(normalized, id)
                && previous != id
            {
                return Err("embedded country catalog has ambiguous names".to_owned());
            }
        }
        Ok(())
    }
}

impl CountryCatalog for RuntimeCountryCatalog {
    fn playable(&self) -> &[CountryId] {
        &self.playable
    }

    fn name(&self, country: CountryId) -> Option<&str> {
        self.active()
            .canonical_names
            .get(usize::from(country.value()))
            .map(String::as_str)
    }

    fn search(&self, input: &GuessInput, limit: usize) -> Vec<CountryId> {
        let query = normalize_name(input.as_str());
        if query.chars().count() < 2 {
            return Vec::new();
        }

        let mut matches = self
            .active()
            .search_names
            .iter()
            .filter_map(|(name, _, country, canonical)| {
                word_match_index(name, &query).map(|word_index| (*country, *canonical, word_index))
            })
            .collect::<Vec<_>>();
        matches.sort_unstable_by(
            |(left, left_canonical, left_word), (right, right_canonical, right_word)| {
                left_word
                    .cmp(right_word)
                    .then_with(|| right_canonical.cmp(left_canonical))
                    .then_with(|| self.name(*left).cmp(&self.name(*right)))
            },
        );
        matches
            .into_iter()
            .scan(HashSet::new(), |seen, (country, _, word_index)| {
                seen.insert(country).then_some((country, word_index))
            })
            .take(limit)
            .map(|(country, _)| country)
            .collect()
    }

    fn suggestions(&self, input: &GuessInput, limit: usize) -> Vec<CountrySuggestion> {
        let query = normalize_name(input.as_str());
        self.search(input, self.active().search_names.len())
            .into_iter()
            .filter_map(|country| {
                self.active()
                    .search_names
                    .iter()
                    .filter(|(normalized, _, matched_country, _)| {
                        *matched_country == country
                            && word_match_index(normalized, &query).is_some()
                    })
                    .min_by(
                        |(_, left, _, left_canonical), (_, right, _, right_canonical)| {
                            left.chars()
                                .count()
                                .cmp(&right.chars().count())
                                .then_with(|| right_canonical.cmp(left_canonical))
                                .then_with(|| left.cmp(right))
                        },
                    )
                    .map(|(_, completion, _, _)| CountrySuggestion {
                        country,
                        completion: completion.clone(),
                    })
            })
            .take(limit)
            .collect()
    }

    fn resolve(&self, input: &GuessInput) -> Option<CountryId> {
        self.active()
            .names
            .get(&normalize_name(input.as_str()))
            .copied()
    }
}

fn normalize_name(name: &str) -> String {
    let mut normalized = String::new();
    let mut needs_space = false;
    for character in name.nfkd().flat_map(char::to_lowercase) {
        if is_combining_mark(character) {
            continue;
        }
        if character.is_alphanumeric() {
            if needs_space && !normalized.is_empty() {
                normalized.push(' ');
            }
            normalized.push(character);
            needs_space = false;
        } else {
            needs_space = true;
        }
    }
    normalized
}

fn word_match_index(name: &str, query: &str) -> Option<usize> {
    if name.starts_with(query) {
        return Some(0);
    }
    name.split_whitespace()
        .enumerate()
        .find_map(|(index, word)| word.starts_with(query).then_some(index))
}

#[cfg(test)]
mod tests;
