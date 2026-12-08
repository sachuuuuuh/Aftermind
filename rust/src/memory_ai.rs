//! Lightweight metadata extraction for stored memories.
//!
//! This is a faithful Rust port of the Python `memory_ai` module. It is a
//! deliberately small heuristic pipeline: the goal is to give the retrieval
//! scorer useful signals without the false matches that substring checks
//! produce.

use std::collections::{HashMap, HashSet};

use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

pub const DEFAULT_IMPORTANCE: i64 = 3;

static TOKEN_PATTERN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[^\W_]+(?:'[^\W_]+)?").expect("valid token pattern"));

pub static STOPWORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "a",
        "about",
        "after",
        "again",
        "against",
        "all",
        "also",
        "am",
        "an",
        "and",
        "any",
        "are",
        "aren't",
        "as",
        "at",
        "be",
        "because",
        "been",
        "before",
        "being",
        "below",
        "between",
        "both",
        "but",
        "by",
        "can",
        "can't",
        "cannot",
        "could",
        "couldn't",
        "did",
        "didn't",
        "do",
        "does",
        "doesn't",
        "doing",
        "don't",
        "done",
        "down",
        "during",
        "each",
        "few",
        "for",
        "from",
        "further",
        "get",
        "gets",
        "getting",
        "got",
        "had",
        "has",
        "hasn't",
        "have",
        "haven't",
        "having",
        "he",
        "he'd",
        "he'll",
        "he's",
        "her",
        "here",
        "here's",
        "hers",
        "herself",
        "him",
        "himself",
        "his",
        "how",
        "how's",
        "i",
        "i'd",
        "i'll",
        "i'm",
        "i've",
        "if",
        "in",
        "into",
        "is",
        "isn't",
        "it",
        "it's",
        "its",
        "itself",
        "just",
        "keep",
        "let's",
        "me",
        "might",
        "more",
        "most",
        "must",
        "my",
        "myself",
        "no",
        "nor",
        "not",
        "note",
        "now",
        "of",
        "off",
        "on",
        "once",
        "only",
        "or",
        "other",
        "ought",
        "our",
        "ours",
        "ourselves",
        "out",
        "over",
        "own",
        "really",
        "remember",
        "remembered",
        "remembering",
        "same",
        "save",
        "say",
        "says",
        "she",
        "she'd",
        "she'll",
        "she's",
        "should",
        "shouldn't",
        "so",
        "some",
        "such",
        "than",
        "that",
        "that's",
        "the",
        "their",
        "theirs",
        "them",
        "themselves",
        "then",
        "there",
        "there's",
        "these",
        "they",
        "they'd",
        "they'll",
        "they're",
        "they've",
        "this",
        "those",
        "through",
        "to",
        "too",
        "under",
        "until",
        "up",
        "us",
        "very",
        "was",
        "wasn't",
        "we",
        "we'd",
        "we'll",
        "we're",
        "we've",
        "were",
        "weren't",
        "what",
        "what's",
        "when",
        "when's",
        "where",
        "where's",
        "which",
        "while",
        "who",
        "who's",
        "whom",
        "why",
        "why's",
        "will",
        "with",
        "won't",
        "would",
        "wouldn't",
        "you",
        "you'd",
        "you'll",
        "you're",
        "you've",
        "your",
        "yours",
        "yourself",
        "yourselves",
    ]
    .into_iter()
    .collect()
});

/// Relation nouns; people described by a relation are not named entities.
pub static RELATION_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "friend",
        "brother",
        "sister",
        "mom",
        "mother",
        "dad",
        "father",
        "wife",
        "husband",
        "partner",
        "coworker",
        "colleague",
        "teacher",
        "manager",
        "boss",
        "neighbor",
        "roommate",
    ]
    .into_iter()
    .collect()
});

pub static PLACE_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "airport",
        "beach",
        "cafe",
        "campus",
        "church",
        "class",
        "college",
        "gym",
        "home",
        "hospital",
        "hotel",
        "mall",
        "office",
        "park",
        "restaurant",
        "school",
        "station",
        "store",
        "temple",
        "work",
    ]
    .into_iter()
    .collect()
});

static MONTHS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ]
    .into_iter()
    .collect()
});

static DAYS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ]
    .into_iter()
    .collect()
});

static NON_PERSON_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let mut words: HashSet<&'static str> = HashSet::new();
    words.extend(STOPWORDS.iter().copied());
    words.extend(MONTHS.iter().copied());
    words.extend(DAYS.iter().copied());
    words.extend(PLACE_WORDS.iter().copied());
    words.extend([
        "user",
        "users",
        "aftermind",
        "assistant",
        "bot",
        "the",
        "a",
        "an",
        "this",
        "that",
        "these",
        "those",
        "there",
        "here",
        "what",
        "when",
        "where",
        "who",
        "why",
        "how",
        "my",
        "our",
        "your",
        "his",
        "her",
        "their",
        "its",
        "i",
        "we",
        "you",
        "he",
        "she",
        "they",
    ]);
    words
});

type KeywordGroup = (&'static str, &'static [&'static str]);

pub static TOPIC_KEYWORDS: Lazy<Vec<KeywordGroup>> = Lazy::new(|| {
    vec![
        (
            "accident",
            &[
                "accident", "crash", "fell", "spill", "spilled", "broke", "hurt",
            ],
        ),
        ("birthday", &["birthday", "anniversary", "party", "cake"]),
        (
            "emotional",
            &["sad", "upset", "cry", "cried", "hurt", "anxious", "angry"],
        ),
        (
            "family",
            &[
                "mom", "mother", "dad", "father", "brother", "sister", "family",
            ],
        ),
        (
            "food",
            &[
                "coffee",
                "tea",
                "cake",
                "dinner",
                "lunch",
                "breakfast",
                "snack",
            ],
        ),
        ("funny", &["funny", "hilarious", "lol", "haha", "laughed"]),
        (
            "health",
            &[
                "doctor", "hospital", "medicine", "sick", "health", "headache",
            ],
        ),
        (
            "money",
            &["rent", "salary", "paid", "payment", "loan", "money"],
        ),
        (
            "relationship",
            &["girlfriend", "boyfriend", "partner", "wife", "husband"],
        ),
        (
            "reminder",
            &["remember", "remind", "reminder", "don't", "forget"],
        ),
        (
            "school",
            &["school", "class", "exam", "college", "teacher", "homework"],
        ),
        (
            "task",
            &[
                "todo",
                "task",
                "deadline",
                "meeting",
                "appointment",
                "submit",
            ],
        ),
        (
            "travel",
            &["trip", "travel", "flight", "airport", "hotel", "station"],
        ),
        (
            "work",
            &["office", "work", "manager", "project", "client", "meeting"],
        ),
    ]
});

pub static EMOTION_KEYWORDS: Lazy<Vec<KeywordGroup>> = Lazy::new(|| {
    vec![
        ("funny", &["funny", "hilarious", "lol", "haha", "laughed"]),
        ("happy", &["happy", "glad", "excited", "great", "awesome"]),
        ("sad", &["sad", "upset", "cry", "cried", "heartbroken"]),
        ("angry", &["angry", "mad", "annoyed", "furious"]),
        ("anxious", &["anxious", "nervous", "worried", "stressed"]),
    ]
});

/// Common irregular forms so "made" and "make" match during retrieval.
static IRREGULAR_FORMS: Lazy<HashMap<&'static str, &'static str>> = Lazy::new(|| {
    [
        ("made", "make"),
        ("went", "go"),
        ("gone", "go"),
        ("was", "be"),
        ("were", "be"),
        ("been", "be"),
        ("had", "have"),
        ("has", "have"),
        ("did", "do"),
        ("does", "do"),
        ("told", "tell"),
        ("said", "say"),
        ("got", "get"),
        ("gotten", "get"),
        ("bought", "buy"),
        ("brought", "bring"),
        ("thought", "think"),
        ("felt", "feel"),
        ("left", "leave"),
        ("met", "meet"),
        ("ran", "run"),
        ("saw", "see"),
        ("seen", "see"),
        ("took", "take"),
        ("taken", "take"),
        ("wrote", "write"),
        ("written", "write"),
        ("gave", "give"),
        ("given", "give"),
        ("found", "find"),
        ("kept", "keep"),
        ("slept", "sleep"),
        ("ate", "eat"),
        ("eaten", "eat"),
        ("drank", "drink"),
        ("drunk", "drink"),
        ("sang", "sing"),
        ("sung", "sing"),
        ("swam", "swim"),
        ("swum", "swim"),
        ("began", "begin"),
        ("begun", "begin"),
        ("broke", "break"),
        ("broken", "break"),
        ("chose", "choose"),
        ("chosen", "choose"),
        ("drove", "drive"),
        ("driven", "drive"),
        ("fell", "fall"),
        ("fallen", "fall"),
        ("flew", "fly"),
        ("flown", "fly"),
        ("forgot", "forget"),
        ("forgotten", "forget"),
        ("knew", "know"),
        ("known", "know"),
        ("paid", "pay"),
        ("sold", "sell"),
        ("sent", "send"),
        ("spent", "spend"),
        ("stood", "stand"),
        ("taught", "teach"),
        ("wore", "wear"),
        ("worn", "wear"),
        ("won", "win"),
        ("lost", "lose"),
        ("built", "build"),
        ("caught", "catch"),
        ("fought", "fight"),
        ("heard", "hear"),
        ("held", "hold"),
        ("hung", "hang"),
        ("led", "lead"),
        ("lent", "lend"),
        ("meant", "mean"),
        ("rode", "ride"),
        ("ridden", "ride"),
        ("rose", "rise"),
        ("risen", "rise"),
        ("shook", "shake"),
        ("shaken", "shake"),
        ("shot", "shoot"),
        ("sat", "sit"),
        ("spoke", "speak"),
        ("spoken", "speak"),
        ("stole", "steal"),
        ("stolen", "steal"),
        ("struck", "strike"),
        ("swore", "swear"),
        ("sworn", "swear"),
        ("threw", "throw"),
        ("thrown", "throw"),
        ("understood", "understand"),
        ("woke", "wake"),
        ("woken", "wake"),
    ]
    .into_iter()
    .collect()
});

static NO_STEM_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "news", "always", "perhaps", "across", "unless", "yes", "this", "its", "his", "hers",
        "ours", "yours", "theirs", "was", "has", "does", "class", "status", "business",
    ]
    .into_iter()
    .collect()
});

static VERB_NOISE: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "made",
        "make",
        "met",
        "meet",
        "went",
        "go",
        "gone",
        "got",
        "get",
        "have",
        "has",
        "had",
        "was",
        "were",
        "is",
        "are",
        "am",
        "been",
        "being",
        "said",
        "say",
        "told",
        "tell",
        "think",
        "thought",
        "know",
        "knew",
        "like",
        "likes",
        "love",
        "loves",
        "want",
        "wants",
        "need",
        "needs",
        "feel",
        "felt",
        "happened",
        "happen",
        "went",
        "gone",
        "today",
        "tomorrow",
        "yesterday",
        "also",
        "just",
        "really",
        "very",
        "bought",
        "buy",
        "brought",
        "bring",
        "cried",
        "cry",
        "held",
        "hold",
        "kept",
        "keep",
        "gave",
        "give",
        "took",
        "take",
        "found",
        "find",
        "name",
        "called",
        "being",
    ]
    .into_iter()
    .collect()
});

/// Adjectives, colours, and feelings are not objects. Without a POS tagger
/// this list is the pragmatic way to stop "nice", "red", "sad" becoming
/// "objects" during extraction.
static ADJECTIVE_NOISE: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "nice",
        "good",
        "bad",
        "great",
        "awesome",
        "amazing",
        "terrible",
        "new",
        "old",
        "young",
        "big",
        "small",
        "little",
        "large",
        "tiny",
        "red",
        "blue",
        "green",
        "yellow",
        "black",
        "white",
        "orange",
        "purple",
        "pink",
        "brown",
        "grey",
        "gray",
        "happy",
        "sad",
        "mad",
        "angry",
        "upset",
        "anxious",
        "nervous",
        "worried",
        "stressed",
        "funny",
        "hilarious",
        "glad",
        "excited",
        "classic",
        "beautiful",
        "ugly",
        "fast",
        "slow",
        "hot",
        "cold",
        "warm",
        "cool",
        "hard",
        "easy",
        "important",
        "favorite",
        "favourite",
        "first",
        "last",
        "next",
        "same",
        "different",
        "whole",
        "real",
        "sure",
        "okay",
        "ok",
    ]
    .into_iter()
    .collect()
});

/// Lowercase and split text into word tokens.
pub fn tokenize_text(text: &str) -> Vec<String> {
    TOKEN_PATTERN
        .find_iter(text)
        .map(|m| m.as_str().to_lowercase())
        .collect()
}

fn char_len(value: &str) -> usize {
    value.chars().count()
}

/// Lowercase and do light stemming for retrieval comparison.
pub fn normalize_token(token: &str) -> String {
    let mut value = token.trim().to_lowercase();
    value = value
        .trim_matches(|c: char| c == '\'' || c == '\u{2019}')
        .to_string();

    if value.is_empty() {
        return String::new();
    }

    if let Some(normalized) = IRREGULAR_FORMS.get(value.as_str()) {
        return (*normalized).to_string();
    }

    if value.ends_with("'s") {
        value.truncate(value.len() - 2);
    } else if value.ends_with("\u{2019}s") {
        value.truncate(value.len() - '\u{2019}'.len_utf8() - 1);
    }

    let len = char_len(&value);
    if len > 4 && value.ends_with("ies") {
        value.truncate(value.len() - 3);
        value.push('y');
    } else if len > 3
        && value.ends_with('s')
        && !value.ends_with("ss")
        && !value.ends_with("us")
        && !value.ends_with("is")
        && !NO_STEM_WORDS.contains(value.as_str())
    {
        value.truncate(value.len() - 1);
    }

    IRREGULAR_FORMS
        .get(value.as_str())
        .map(|normalized| (*normalized).to_string())
        .unwrap_or(value)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Word-aware containment: "class" must not match "classic".
fn contains_word(term: &str, token_set: &HashSet<String>, lower_text: &str) -> bool {
    if token_set.contains(term) {
        return true;
    }
    if term.is_empty() {
        return false;
    }

    let mut offset = 0;
    while let Some(relative) = lower_text[offset..].find(term) {
        let start = offset + relative;
        let end = start + term.len();
        let before_ok = lower_text[..start]
            .chars()
            .next_back()
            .map(|c| !is_word_char(c))
            .unwrap_or(true);
        let after_ok = lower_text[end..]
            .chars()
            .next()
            .map(|c| !is_word_char(c))
            .unwrap_or(true);

        if before_ok && after_ok {
            return true;
        }

        offset = start
            + lower_text[start..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
        if offset > lower_text.len() {
            break;
        }
    }

    false
}

fn unique_list(values: Vec<String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut result = Vec::new();

    for value in values {
        let cleaned = value.trim().to_string();
        if cleaned.is_empty() {
            continue;
        }

        let key = cleaned.to_lowercase();
        if !seen.insert(key) {
            continue;
        }

        result.push(cleaned);
    }

    result
}

/// Extract people, objects, places, subjects, topics, emotion, importance,
/// and keywords from a memory body.
pub fn extract_memory_metadata(text: &str) -> Value {
    if text.trim().is_empty() {
        return empty_metadata();
    }

    let tokens = tokenize_text(text);
    let keywords: Vec<String> = tokens
        .into_iter()
        .filter(|token| char_len(token) > 2 && !STOPWORDS.contains(token.as_str()))
        .collect();

    let people = extract_people(text);
    let places = extract_places(text, &keywords);
    let objects = extract_objects(text, &keywords, &people, &places);
    let subjects = extract_subjects(&keywords, &people, &places, &objects);
    let topics = extract_topics(text, &keywords);
    let emotion = extract_emotion(text, &keywords);
    let importance = estimate_importance(text, &people, &places, &topics, &emotion);

    let mut keyword_list = unique_list(keywords);
    keyword_list.truncate(12);

    json!({
        "entities": {
            "people": people,
            "objects": objects,
            "places": places,
            "subjects": subjects,
        },
        "topics": topics,
        "emotion": emotion,
        "importance": importance,
        "keywords": keyword_list,
    })
}

fn empty_metadata() -> Value {
    json!({
        "entities": {
            "people": Vec::<String>::new(),
            "objects": Vec::<String>::new(),
            "places": Vec::<String>::new(),
            "subjects": Vec::<String>::new(),
        },
        "topics": Vec::<String>::new(),
        "emotion": "neutral",
        "importance": DEFAULT_IMPORTANCE,
        "keywords": Vec::<String>::new(),
    })
}

fn is_person_candidate(value: &str) -> bool {
    let cleaned =
        value.trim_matches(|c: char| matches!(c, ' ' | '.' | ',' | '\'' | '"' | '\u{2019}'));

    if char_len(cleaned) < 2 {
        return false;
    }

    let lower = cleaned.to_lowercase();
    if NON_PERSON_WORDS.contains(lower.as_str())
        || RELATION_WORDS.contains(lower.as_str())
        || MONTHS.contains(lower.as_str())
        || DAYS.contains(lower.as_str())
    {
        return false;
    }

    true
}

fn extract_people(text: &str) -> Vec<String> {
    static NAMED_PATTERN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:named|name is)\s+([A-Za-z][A-Za-z'’\-]{1,})\b")
            .expect("valid named pattern")
    });
    static VERB_PATTERN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"\b(?:with|met|called)\s+([A-Z][a-zA-Z'’\-]{1,})\b")
            .expect("valid verb pattern")
    });
    static RELATION_PATTERN: Lazy<Regex> = Lazy::new(|| {
        let mut relations: Vec<&str> = RELATION_WORDS.iter().copied().collect();
        relations.sort_unstable();
        let alternation = relations.join("|");
        Regex::new(&format!(
            r"(?i)\b(?:my|our)\s+(?:{alternation})\s+([A-Za-z][A-Za-z'’\-]{{1,}})\b"
        ))
        .expect("valid relation pattern")
    });
    static CAPITAL_PATTERN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\b[A-Z][a-zA-Z'’\-]{2,}\b").expect("valid capital pattern"));

    let mut people: Vec<String> = Vec::new();

    for pattern in [&*NAMED_PATTERN, &*VERB_PATTERN, &*RELATION_PATTERN] {
        for capture in pattern.captures_iter(text) {
            if let Some(group) = capture.get(1) {
                let candidate = group
                    .as_str()
                    .trim_matches(|c: char| matches!(c, ' ' | '.' | '\'' | '"' | '\u{2019}'))
                    .to_string();
                if is_person_candidate(&candidate) {
                    people.push(candidate);
                }
            }
        }
    }

    for matched in CAPITAL_PATTERN.find_iter(text) {
        let candidate = matched.as_str();
        if is_person_candidate(candidate) {
            people.push(candidate.to_string());
        }
    }

    unique_list(people)
}

fn extract_places(text: &str, keywords: &[String]) -> Vec<String> {
    static PLACE_PATTERN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\b(?:at|in|to|from|near|inside|outside)\s+([A-Za-z][A-Za-z'’\-]{2,})\b")
            .expect("valid place pattern")
    });

    let mut places: Vec<String> = Vec::new();

    for capture in PLACE_PATTERN.captures_iter(text) {
        let Some(group) = capture.get(1) else {
            continue;
        };
        let candidate = group
            .as_str()
            .trim_matches(|c: char| matches!(c, ' ' | '.' | '\'' | '"' | '\u{2019}'))
            .to_string();
        let lower = candidate.to_lowercase();

        if MONTHS.contains(lower.as_str()) || DAYS.contains(lower.as_str()) {
            continue;
        }

        let starts_upper = candidate
            .chars()
            .next()
            .map(|c| c.is_uppercase())
            .unwrap_or(false);
        if PLACE_WORDS.contains(lower.as_str()) || starts_upper {
            places.push(candidate);
        }
    }

    for keyword in keywords {
        if PLACE_WORDS.contains(keyword.as_str()) {
            places.push(keyword.clone());
        }
    }

    unique_list(places)
}

fn extract_objects(
    text: &str,
    keywords: &[String],
    people: &[String],
    places: &[String],
) -> Vec<String> {
    let mut excluded: HashSet<String> = HashSet::new();
    excluded.extend(people.iter().map(|value| value.to_lowercase()));
    excluded.extend(places.iter().map(|value| value.to_lowercase()));
    excluded.extend(RELATION_WORDS.iter().map(|value| (*value).to_string()));
    excluded.extend(PLACE_WORDS.iter().map(|value| (*value).to_string()));
    excluded.extend(STOPWORDS.iter().map(|value| (*value).to_string()));
    excluded.extend(VERB_NOISE.iter().map(|value| (*value).to_string()));
    excluded.extend(ADJECTIVE_NOISE.iter().map(|value| (*value).to_string()));
    for (_, emotion_words) in EMOTION_KEYWORDS.iter() {
        excluded.extend(emotion_words.iter().map(|value| (*value).to_string()));
    }

    static NOUN_PHRASE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"(?i)\b(?:a|an|the|my|our|his|her|their|this|that|these|those)\s+((?:[A-Za-z][A-Za-z'’\-]*\s+){0,2}[A-Za-z][A-Za-z'’\-]*)",
        )
        .expect("valid noun phrase pattern")
    });

    let mut objects: Vec<String> = Vec::new();

    for capture in NOUN_PHRASE.captures_iter(text) {
        let Some(group) = capture.get(1) else {
            continue;
        };
        let phrase_tokens: Vec<String> = TOKEN_PATTERN
            .find_iter(group.as_str())
            .map(|m| m.as_str().to_lowercase())
            .collect();

        for token in phrase_tokens.into_iter().rev() {
            if excluded.contains(token.as_str())
                || MONTHS.contains(token.as_str())
                || DAYS.contains(token.as_str())
            {
                continue;
            }
            if char_len(&token) > 2 {
                objects.push(token);
                break;
            }
        }
    }

    let mut objects = unique_list(objects);
    objects.truncate(8);
    let _ = keywords;
    objects
}

fn extract_subjects(
    keywords: &[String],
    people: &[String],
    places: &[String],
    objects: &[String],
) -> Vec<String> {
    let mut excluded: HashSet<String> = HashSet::new();
    excluded.extend(people.iter().map(|value| value.to_lowercase()));
    excluded.extend(places.iter().map(|value| value.to_lowercase()));
    excluded.extend(objects.iter().map(|value| value.to_lowercase()));

    let subjects: Vec<String> = keywords
        .iter()
        .filter(|keyword| {
            !excluded.contains(keyword.as_str()) && !VERB_NOISE.contains(keyword.as_str())
        })
        .cloned()
        .collect();

    let mut subjects = unique_list(subjects);
    subjects.truncate(8);
    subjects
}

fn extract_topics(text: &str, keywords: &[String]) -> Vec<String> {
    let lower_text = text.to_lowercase();
    let token_set: HashSet<String> = keywords.iter().cloned().collect();
    let mut topics: Vec<String> = Vec::new();

    for (topic, topic_keywords) in TOPIC_KEYWORDS.iter() {
        let matched = topic_keywords
            .iter()
            .any(|word| contains_word(word, &token_set, &lower_text));
        if matched {
            topics.push((*topic).to_string());
        }
    }

    unique_list(topics)
}

fn extract_emotion(text: &str, keywords: &[String]) -> String {
    static LAUGH_PATTERN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\bha{2,}\b|\blmao\b").expect("valid laugh pattern"));

    let lower_text = text.to_lowercase();
    let token_set: HashSet<String> = keywords.iter().cloned().collect();
    let mut best_emotion = String::from("neutral");
    let mut best_score = 0usize;

    for (emotion, emotion_keywords) in EMOTION_KEYWORDS.iter() {
        let mut score = emotion_keywords
            .iter()
            .filter(|keyword| contains_word(keyword, &token_set, &lower_text))
            .count();

        if *emotion == "funny" && LAUGH_PATTERN.is_match(&lower_text) {
            score += 1;
        }

        if score > best_score {
            best_emotion = (*emotion).to_string();
            best_score = score;
        }
    }

    best_emotion
}

fn estimate_importance(
    text: &str,
    people: &[String],
    places: &[String],
    topics: &[String],
    emotion: &str,
) -> i64 {
    static TIME_PATTERN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\b\d{1,2}:\d{2}\b").expect("valid time pattern"));
    static YEAR_PATTERN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\b(?:19|20)\d{2}\b").expect("valid year pattern"));

    let lower_text = text.to_lowercase();
    let mut score = DEFAULT_IMPORTANCE;

    if [
        "remember",
        "note this",
        "save this",
        "don't forget",
        "important",
    ]
    .iter()
    .any(|marker| lower_text.contains(marker))
    {
        score += 3;
    }

    if [
        "birthday",
        "deadline",
        "appointment",
        "meeting",
        "exam",
        "interview",
    ]
    .iter()
    .any(|marker| lower_text.contains(marker))
    {
        score += 2;
    }

    if TIME_PATTERN.is_match(text) {
        score += 1;
    }
    if YEAR_PATTERN.is_match(text) {
        score += 1;
    }

    if !people.is_empty() {
        score += 1;
    }
    if !places.is_empty() {
        score += 1;
    }
    if emotion != "neutral" {
        score += 1;
    }
    if ["accident", "health", "money", "relationship", "task"]
        .iter()
        .any(|topic| topics.iter().any(|value| value == topic))
    {
        score += 1;
    }

    score.clamp(1, 10)
}

/// Normalize a metadata value into the canonical shape while preserving
/// unknown provenance keys (e.g. `source`, `legacy_user_label`).
pub fn normalize_metadata(metadata: &Value) -> Value {
    let Some(object) = metadata.as_object() else {
        return empty_metadata();
    };

    let entities = object.get("entities").and_then(Value::as_object);
    let entity_list = |key: &str| -> Value {
        let value = entities
            .and_then(|map| map.get(key))
            .cloned()
            .unwrap_or(Value::Null);
        json!(as_list(&value))
    };

    let mut normalized: Map<String, Value> = Map::new();
    normalized.insert(
        "entities".to_string(),
        json!({
            "people": entity_list("people"),
            "objects": entity_list("objects"),
            "places": entity_list("places"),
            "subjects": entity_list("subjects"),
        }),
    );
    normalized.insert(
        "topics".to_string(),
        json!(as_list(object.get("topics").unwrap_or(&Value::Null))),
    );
    normalized.insert(
        "emotion".to_string(),
        Value::String(
            object
                .get("emotion")
                .and_then(Value::as_str)
                .unwrap_or("neutral")
                .to_string(),
        ),
    );
    normalized.insert("importance".to_string(), json!(get_importance(metadata)));
    normalized.insert(
        "keywords".to_string(),
        json!(as_list(object.get("keywords").unwrap_or(&Value::Null))),
    );

    for (key, value) in object {
        if !normalized.contains_key(key) {
            normalized.insert(key.clone(), value.clone());
        }
    }

    Value::Object(normalized)
}

/// Convert a JSON value into a cleaned list of strings.
pub fn as_list(value: &Value) -> Vec<String> {
    match value {
        Value::Null => Vec::new(),
        Value::String(text) => {
            if text.trim().is_empty() {
                Vec::new()
            } else {
                vec![text.clone()]
            }
        }
        Value::Array(items) => items
            .iter()
            .filter_map(value_to_string)
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(if *flag { "True" } else { "False" }.to_string()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// Read an importance value the same way the Python code does.
pub fn get_importance(metadata: &Value) -> i64 {
    let Some(object) = metadata.as_object() else {
        return DEFAULT_IMPORTANCE;
    };

    let raw = object.get("importance").unwrap_or(&Value::Null);
    let parsed = match raw {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|value| value.trunc() as i64)),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        Value::Bool(flag) => Some(i64::from(*flag)),
        _ => None,
    };

    parsed.unwrap_or(DEFAULT_IMPORTANCE).clamp(1, 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_tokens() {
        let tokens = tokenize_text("Café señor");
        assert!(tokens.contains(&"café".to_string()));
        assert!(tokens.contains(&"señor".to_string()));
    }

    #[test]
    fn people_do_not_include_stopwords() {
        let metadata = extract_memory_metadata("my friend is nice");
        let people = as_list(&metadata["entities"]["people"]);

        assert!(!people.iter().any(|value| value == "is"));
        assert!(as_list(&metadata["entities"]["objects"]).is_empty());
    }

    #[test]
    fn classic_does_not_match_class() {
        let metadata = extract_memory_metadata("classic music");
        let topics = as_list(&metadata["topics"]);
        assert!(!topics.iter().any(|value| value == "school"));
    }

    #[test]
    fn made_is_not_funny() {
        let metadata = extract_memory_metadata("I made a cake");
        assert_eq!(metadata["emotion"], "neutral");
    }

    #[test]
    fn objects_skip_adjectives_and_verbs() {
        let metadata = extract_memory_metadata("I bought a new red car");
        assert_eq!(
            as_list(&metadata["entities"]["objects"]),
            vec!["car".to_string()]
        );
    }
}
