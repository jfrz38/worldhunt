use super::{RuntimeCountryCatalog, normalize_name};
use crate::domain::{GuessInput, ports::CountryCatalog};
use crate::infrastructure::language::Language;

#[test]
fn normalizes_diacritics_whitespace_and_punctuation() {
    assert_eq!(normalize_name("  Cote d'Ivoire "), "cote d ivoire");
}

#[test]
fn resolves_canonical_names_and_aliases() {
    let catalog = RuntimeCountryCatalog::load(196).expect("embedded catalog is valid");
    assert_eq!(catalog.playable().len(), 196);
    assert_eq!(
        catalog.resolve(&GuessInput::new("  uSa  ")),
        catalog.resolve(&GuessInput::new("United States"))
    );
    assert_eq!(
        catalog.resolve(&GuessInput::new("Côte d’Ivoire")),
        catalog.resolve(&GuessInput::new("Cote d'Ivoire"))
    );
}

#[test]
fn searches_normalized_prefixes_and_returns_canonical_matches() {
    let catalog = RuntimeCountryCatalog::load(196).expect("embedded catalog is valid");

    let results = catalog.search(&GuessInput::new("sp"), 5);

    assert!(
        results
            .iter()
            .any(|country| catalog.name(*country) == Some("Spain"))
    );
    assert!(catalog.search(&GuessInput::new("s"), 5).is_empty());
}

#[test]
fn suggests_the_shortest_matching_alias_for_moldova() {
    let catalog = RuntimeCountryCatalog::load(196).expect("embedded catalog is valid");

    assert!(
        catalog
            .suggestions(&GuessInput::new("Mo"), 5)
            .iter()
            .any(|suggestion| suggestion.completion == "Moldova")
    );
}

#[test]
fn searches_any_country_name_word_and_prioritizes_the_first_word() {
    let catalog = RuntimeCountryCatalog::load(196).expect("embedded catalog is valid");

    let sahara = catalog.suggestions(&GuessInput::new("Sahara"), 5);
    assert!(
        sahara
            .iter()
            .any(|suggestion| suggestion.completion == "Western Sahara")
    );

    let korea = catalog.suggestions(&GuessInput::new("Korea"), 5);
    assert_eq!(korea[0].completion, "North Korea");
    assert!(
        korea
            .iter()
            .any(|suggestion| suggestion.completion == "South Korea")
    );
    assert_eq!(
        korea
            .iter()
            .filter(|suggestion| suggestion.completion == "North Korea")
            .count(),
        1
    );

    let first_word = catalog.suggestions(&GuessInput::new("Re"), 5);
    let first_word_names = first_word
        .iter()
        .map(|suggestion| suggestion.completion.as_str())
        .collect::<Vec<_>>();
    assert_eq!(first_word_names.first(), Some(&"Republic of Korea"));
}

#[test]
fn spanish_catalog_covers_every_country_and_changes_resolution_and_suggestions() {
    let catalog = RuntimeCountryCatalog::load(196).expect("all 196 Spanish names are valid");
    let germany = catalog.resolve(&GuessInput::new("Germany")).unwrap();
    catalog.set_language(Language::Es);

    assert_eq!(catalog.name(germany), Some("Alemania"));
    assert_eq!(catalog.resolve(&GuessInput::new("Alemania")), Some(germany));
    assert_eq!(catalog.resolve(&GuessInput::new("Germany")), None);
    assert_eq!(
        catalog.resolve(&GuessInput::new("Espana")),
        catalog.resolve(&GuessInput::new("España"))
    );
    assert!(
        catalog
            .suggestions(&GuessInput::new("Al"), 5)
            .iter()
            .any(|suggestion| suggestion.completion == "Alemania")
    );
    assert_eq!(
        catalog
            .suggestions(&GuessInput::new("Al"), 5)
            .iter()
            .filter(|suggestion| suggestion.country == germany)
            .count(),
        1
    );
    assert!(
        catalog
            .playable()
            .iter()
            .all(|id| catalog.name(*id).is_some())
    );

    catalog.set_language(Language::En);
    assert_eq!(catalog.name(germany), Some("Germany"));
    assert_eq!(catalog.resolve(&GuessInput::new("Alemania")), None);
}
