"""Lightweight metadata extraction for stored memories.

This is deliberately simple and dependency-free.  It is not a full NLP
pipeline; the goal is to give the retrieval scorer useful signals without
false matches caused by substring checks.
"""

import re

TOKEN_PATTERN = re.compile(r"[^\W_]+(?:'[^\W_]+)?", re.UNICODE)

DEFAULT_IMPORTANCE = 3

STOPWORDS = {
    "a", "about", "after", "again", "against", "all", "also", "am", "an",
    "and", "any", "are", "aren't", "as", "at", "be", "because", "been",
    "before", "being", "below", "between", "both", "but", "by", "can",
    "can't", "cannot", "could", "couldn't", "did", "didn't", "do", "does",
    "doesn't", "doing", "don't", "done", "down", "during", "each", "few",
    "for", "from", "further", "get", "gets", "getting", "got", "had",
    "has", "hasn't", "have", "haven't", "having", "he", "he'd", "he'll",
    "he's", "her", "here", "here's", "hers", "herself", "him", "himself",
    "his", "how", "how's", "i", "i'd", "i'll", "i'm", "i've", "if", "in",
    "into", "is", "isn't", "it", "it's", "its", "itself", "just", "keep",
    "let's", "me", "might", "more", "most", "must", "my", "myself", "no",
    "nor", "not", "note", "now", "of", "off", "on", "once", "only", "or",
    "other", "ought", "our", "ours", "ourselves", "out", "over", "own",
    "really", "remember", "remembered", "remembering", "same", "save",
    "say", "says", "she", "she'd", "she'll", "she's", "should",
    "shouldn't", "so", "some", "such", "than", "that", "that's", "the",
    "their", "theirs", "them", "themselves", "then", "there", "there's",
    "these", "they", "they'd", "they'll", "they're", "they've", "this",
    "those", "through", "to", "too", "under", "until", "up", "us", "very",
    "was", "wasn't", "we", "we'd", "we'll", "we're", "we've", "were",
    "weren't", "what", "what's", "when", "when's", "where", "where's",
    "which", "while", "who", "who's", "whom", "why", "why's", "will",
    "with", "won't", "would", "wouldn't", "you", "you'd", "you'll",
    "you're", "you've", "your", "yours", "yourself", "yourselves",
}

RELATION_WORDS = {
    "friend", "brother", "sister", "mom", "mother", "dad", "father", "wife",
    "husband", "partner", "coworker", "colleague", "teacher", "manager",
    "boss", "neighbor", "roommate",
}

PLACE_WORDS = {
    "airport", "beach", "cafe", "campus", "church", "class", "college",
    "gym", "home", "hospital", "hotel", "mall", "office", "park",
    "restaurant", "school", "station", "store", "temple", "work",
}

MONTHS = {
    "january", "february", "march", "april", "may", "june", "july",
    "august", "september", "october", "november", "december",
}

DAYS = {
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday",
    "sunday",
}

NON_PERSON_WORDS = STOPWORDS | MONTHS | DAYS | PLACE_WORDS | {
    "user", "users", "aftermind", "assistant", "bot", "the", "a", "an",
    "this", "that", "these", "those", "there", "here", "what", "when",
    "where", "who", "why", "how", "my", "our", "your", "his", "her",
    "their", "its", "i", "we", "you", "he", "she", "they",
}

TOPIC_KEYWORDS = {
    "accident": {"accident", "crash", "fell", "spill", "spilled", "broke", "hurt"},
    "birthday": {"birthday", "anniversary", "party", "cake"},
    "emotional": {"sad", "upset", "cry", "cried", "hurt", "anxious", "angry"},
    "family": {"mom", "mother", "dad", "father", "brother", "sister", "family"},
    "food": {"coffee", "tea", "cake", "dinner", "lunch", "breakfast", "snack"},
    "funny": {"funny", "hilarious", "lol", "haha", "laughed"},
    "health": {"doctor", "hospital", "medicine", "sick", "health", "headache"},
    "money": {"rent", "salary", "paid", "payment", "loan", "money"},
    "relationship": {"girlfriend", "boyfriend", "partner", "wife", "husband"},
    "reminder": {"remember", "remind", "reminder", "don't", "forget"},
    "school": {"school", "class", "exam", "college", "teacher", "homework"},
    "task": {"todo", "task", "deadline", "meeting", "appointment", "submit"},
    "travel": {"trip", "travel", "flight", "airport", "hotel", "station"},
    "work": {"office", "work", "manager", "project", "client", "meeting"},
}

EMOTION_KEYWORDS = {
    "funny": {"funny", "hilarious", "lol", "haha", "laughed"},
    "happy": {"happy", "glad", "excited", "great", "awesome"},
    "sad": {"sad", "upset", "cry", "cried", "heartbroken"},
    "angry": {"angry", "mad", "annoyed", "furious"},
    "anxious": {"anxious", "nervous", "worried", "stressed"},
}

# Common irregular forms so "made" and "make" match during retrieval.
IRREGULAR_FORMS = {
    "made": "make", "went": "go", "gone": "go", "was": "be", "were": "be",
    "been": "be", "had": "have", "has": "have", "did": "do", "does": "do",
    "told": "tell", "said": "say", "got": "get", "gotten": "get",
    "bought": "buy", "brought": "bring", "thought": "think", "felt": "feel",
    "left": "leave", "met": "meet", "ran": "run", "saw": "see", "seen": "see",
    "took": "take", "taken": "take", "wrote": "write", "written": "write",
    "gave": "give", "given": "give", "found": "find", "kept": "keep",
    "slept": "sleep", "ate": "eat", "eaten": "eat", "drank": "drink",
    "drunk": "drink", "sang": "sing", "sung": "sing", "swam": "swim",
    "swum": "swim", "began": "begin", "begun": "begin", "broke": "break",
    "broken": "break", "chose": "choose", "chosen": "choose", "drove": "drive",
    "driven": "drive", "fell": "fall", "fallen": "fall", "flew": "fly",
    "flown": "fly", "forgot": "forget", "forgotten": "forget", "knew": "know",
    "known": "know", "paid": "pay", "sold": "sell", "sent": "send",
    "spent": "spend", "stood": "stand", "taught": "teach", "wore": "wear",
    "worn": "wear", "won": "win", "lost": "lose", "built": "build",
    "caught": "catch", "fought": "fight", "heard": "hear", "held": "hold",
    "hung": "hang", "led": "lead", "lent": "lend", "meant": "mean",
    "rode": "ride", "ridden": "ride", "rose": "rise", "risen": "rise",
    "shook": "shake", "shaken": "shake", "shot": "shoot", "sat": "sit",
    "spoke": "speak", "spoken": "speak", "stole": "steal", "stolen": "steal",
    "struck": "strike", "swore": "swear", "sworn": "swear", "threw": "throw",
    "thrown": "throw", "understood": "understand", "woke": "wake",
    "woken": "wake",
}

_NO_STEM_WORDS = {
    "news", "always", "perhaps", "across", "unless", "yes", "this", "its",
    "his", "hers", "ours", "yours", "theirs", "was", "has", "does", "class",
    "status", "business",
}

_VERB_NOISE = {
    "made", "make", "met", "meet", "went", "go", "gone", "got", "get",
    "have", "has", "had", "was", "were", "is", "are", "am", "been",
    "being", "said", "say", "told", "tell", "think", "thought", "know",
    "knew", "like", "likes", "love", "loves", "want", "wants", "need",
    "needs", "feel", "felt", "happened", "happen", "went", "gone",
    "today", "tomorrow", "yesterday", "also", "just", "really", "very",
    "bought", "buy", "brought", "bring", "cried", "cry", "held", "hold",
    "kept", "keep", "gave", "give", "took", "take", "found", "find",
    "name", "called", "being",
}

# Adjectives, colours, and feelings are not objects.  Without a POS tagger
# this list is the pragmatic way to stop "nice", "red", "sad" becoming
# "objects" during extraction.
_ADJECTIVE_NOISE = {
    "nice", "good", "bad", "great", "awesome", "amazing", "terrible",
    "new", "old", "young", "big", "small", "little", "large", "tiny",
    "red", "blue", "green", "yellow", "black", "white", "orange",
    "purple", "pink", "brown", "grey", "gray",
    "happy", "sad", "mad", "angry", "upset", "anxious", "nervous",
    "worried", "stressed", "funny", "hilarious", "glad", "excited",
    "classic", "beautiful", "ugly", "fast", "slow", "hot", "cold",
    "warm", "cool", "hard", "easy", "important", "favorite", "favourite",
    "first", "last", "next", "same", "different", "whole", "real",
    "sure", "okay", "ok",
}


def tokenize_text(text):
    return [token.lower() for token in TOKEN_PATTERN.findall(text or "")]


def normalize_token(token):
    """Lowercase and do light stemming for retrieval comparison."""
    token = (token or "").strip().lower().strip("'’")
    if not token:
        return ""

    if token in IRREGULAR_FORMS:
        return IRREGULAR_FORMS[token]

    if token.endswith("'s") or token.endswith("’s"):
        token = token[:-2]

    if len(token) > 4 and token.endswith("ies"):
        token = token[:-3] + "y"
    elif (
        len(token) > 3
        and token.endswith("s")
        and not token.endswith(("ss", "us", "is"))
        and token not in _NO_STEM_WORDS
    ):
        token = token[:-1]

    return IRREGULAR_FORMS.get(token, token)


def _contains_word(term, token_set, lower_text):
    """Word-aware containment: "class" must not match "classic"."""
    if term in token_set:
        return True
    pattern = r"(?<!\w)" + re.escape(term) + r"(?!\w)"
    return re.search(pattern, lower_text) is not None


def extract_memory_metadata(text):
    if not text or not text.strip():
        return {
            "entities": {
                "people": [],
                "objects": [],
                "places": [],
                "subjects": [],
            },
            "topics": [],
            "emotion": "neutral",
            "importance": DEFAULT_IMPORTANCE,
            "keywords": [],
        }

    tokens = tokenize_text(text)
    keywords = [
        token
        for token in tokens
        if len(token) > 2 and token not in STOPWORDS
    ]

    people = _extract_people(text)
    places = _extract_places(text, keywords)
    objects = _extract_objects(text, keywords, people, places)
    subjects = _extract_subjects(keywords, people, places, objects)
    topics = _extract_topics(text, keywords)
    emotion = _extract_emotion(text, keywords)
    importance = _estimate_importance(text, people, places, topics, emotion)

    return {
        "entities": {
            "people": people,
            "objects": objects,
            "places": places,
            "subjects": subjects,
        },
        "topics": topics,
        "emotion": emotion,
        "importance": importance,
        "keywords": _unique_list(keywords)[:12],
    }


def _is_person_candidate(value):
    cleaned = (value or "").strip(" .,'\"’")
    if len(cleaned) < 2:
        return False

    lower = cleaned.lower()
    if lower in NON_PERSON_WORDS:
        return False
    if lower in RELATION_WORDS:
        return False
    if lower in MONTHS or lower in DAYS:
        return False
    return True


def _extract_people(text):
    people = []

    patterns = [
        (r"\b(?:named|name is)\s+([A-Za-z][A-Za-z'’-]{1,})\b", re.IGNORECASE),
        (r"\b(?:with|met|called)\s+([A-Z][a-zA-Z'’-]{1,})\b", 0),
        (
            r"\b(?:my|our)\s+(?:"
            + "|".join(sorted(RELATION_WORDS))
            + r")\s+([A-Za-z][A-Za-z'’-]{1,})\b",
            re.IGNORECASE,
        ),
    ]

    for pattern, flags in patterns:
        for match in re.finditer(pattern, text, flags):
            candidate = match.group(1).strip(" .'\"’")
            if _is_person_candidate(candidate):
                people.append(candidate)

    for token in re.findall(r"\b[A-Z][a-zA-Z'’\-]{2,}\b", text):
        if _is_person_candidate(token):
            people.append(token)

    return _unique_list(people)


def _extract_places(text, keywords):
    places = []

    for match in re.finditer(
        r"\b(?:at|in|to|from|near|inside|outside)\s+([A-Za-z][A-Za-z'’\-]{2,})\b",
        text,
        re.IGNORECASE,
    ):
        candidate = match.group(1).strip(" .'\"’")
        lower = candidate.lower()
        if lower in MONTHS or lower in DAYS:
            continue
        if lower in PLACE_WORDS or candidate[:1].isupper():
            places.append(candidate)

    for keyword in keywords:
        if keyword in PLACE_WORDS:
            places.append(keyword)

    return _unique_list(places)


def _extract_objects(text, keywords, people, places):
    excluded = {value.lower() for value in people + places}
    excluded.update(RELATION_WORDS)
    excluded.update(PLACE_WORDS)
    excluded.update(STOPWORDS)
    excluded.update(_VERB_NOISE)
    excluded.update(_ADJECTIVE_NOISE)
    for emotion_words in EMOTION_KEYWORDS.values():
        excluded.update(emotion_words)

    objects = []

    # Capture a short noun phrase after a determiner/possessive, then keep the
    # last real word so "a new red car" yields "car", not "new"/"red".
    noun_phrase = re.compile(
        r"\b(?:a|an|the|my|our|his|her|their|this|that|these|those)\s+"
        r"((?:[A-Za-z][A-Za-z'’\-]*\s+){0,2}[A-Za-z][A-Za-z'’\-]*)",
        re.IGNORECASE,
    )

    for match in noun_phrase.finditer(text):
        phrase_tokens = TOKEN_PATTERN.findall(match.group(1).lower())
        candidate = None
        for token in reversed(phrase_tokens):
            if token in excluded or token in MONTHS or token in DAYS:
                continue
            if len(token) > 2:
                candidate = token
                break
        if candidate:
            objects.append(candidate)

    return _unique_list(objects)[:8]


def _extract_subjects(keywords, people, places, objects):
    excluded = {value.lower() for value in people + places + objects}
    subjects = [
        keyword
        for keyword in keywords
        if keyword not in excluded and keyword not in _VERB_NOISE
    ]
    return _unique_list(subjects)[:8]


def _extract_topics(text, keywords):
    lower_text = text.lower()
    token_set = set(keywords)
    topics = []

    for topic, topic_keywords in TOPIC_KEYWORDS.items():
        if any(_contains_word(word, token_set, lower_text) for word in topic_keywords):
            topics.append(topic)

    return _unique_list(topics)


def _extract_emotion(text, keywords):
    lower_text = text.lower()
    token_set = set(keywords)
    best_emotion = "neutral"
    best_score = 0

    for emotion, emotion_keywords in EMOTION_KEYWORDS.items():
        score = sum(
            1
            for keyword in emotion_keywords
            if _contains_word(keyword, token_set, lower_text)
        )
        if emotion == "funny" and re.search(r"\bha{2,}\b|\blmao\b", lower_text):
            score += 1
        if score > best_score:
            best_emotion = emotion
            best_score = score

    return best_emotion


def _estimate_importance(text, people, places, topics, emotion):
    lower_text = text.lower()
    score = DEFAULT_IMPORTANCE

    if any(
        marker in lower_text
        for marker in ("remember", "note this", "save this", "don't forget", "important")
    ):
        score += 3

    if any(
        marker in lower_text
        for marker in ("birthday", "deadline", "appointment", "meeting", "exam", "interview")
    ):
        score += 2

    if re.search(r"\b\d{1,2}:\d{2}\b", text):
        score += 1
    if re.search(r"\b(?:19|20)\d{2}\b", text):
        score += 1

    if people:
        score += 1
    if places:
        score += 1
    if emotion != "neutral":
        score += 1
    if any(topic in topics for topic in ("accident", "health", "money", "relationship", "task")):
        score += 1

    return max(1, min(score, 10))


def _unique_list(values):
    seen = set()
    result = []

    for value in values:
        cleaned = (value or "").strip()
        if not cleaned:
            continue

        key = cleaned.lower()
        if key in seen:
            continue

        seen.add(key)
        result.append(cleaned)

    return result
