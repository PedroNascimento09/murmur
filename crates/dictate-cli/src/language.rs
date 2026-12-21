// SPDX-License-Identifier: AGPL-3.0-only
/// Guesses the language of a transcript from the words and scripts it holds.
///
/// Multilingual recognisers such as Parakeet v3 transcribe every language they
/// know without naming the one they heard, so the guess is made from function
/// words, letters and scripts. A transcript that switches language keeps all
/// the languages it finds, not only the strongest one.
use serde::Serialize;

const WORDS: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            "the", "a", "and", "is", "are", "was", "were", "of", "you", "it", "that", "this",
            "with", "for", "have", "has", "not", "but", "from", "they", "we", "he", "she", "will",
            "would", "what", "when", "there", "my", "your", "as", "be", "been", "do", "does",
            "did", "so", "if", "then", "than", "or", "an", "i", "him", "her", "them", "its",
            "which", "who", "just", "very", "about", "into", "over", "after", "before", "because",
            "while", "where", "on", "at", "in", "to", "here", "off", "up", "out", "one", "two",
            "me", "write", "please", "make", "open", "read", "what", "how", "why", "can", "could",
        ],
    ),
    (
        "pt",
        &[
            "a", "e", "de", "se", "não", "nao", "que", "com", "para", "por", "mais", "como", "mas",
            "foi", "ser", "está", "estão", "estao", "ter", "tenho", "vou", "vai", "ver", "ir",
            "dar", "faz", "fiz", "diz", "disse", "esta", "tem", "têm", "você", "voce", "ele",
            "ela", "nós", "nos", "isso", "este", "essa", "ao", "aos", "das", "dos", "pelo", "pela",
            "muito", "quando", "onde", "também", "tambem", "já", "ja", "sim", "aqui", "depois",
            "antes", "sempre", "nunca", "fazer", "dizer", "pode", "vamos", "estou", "sou", "são",
            "sao", "um", "uma", "é", "o", "os", "as", "em", "da", "do", "no", "na", "eu", "meu",
            "minha", "seu", "sua", "lhe", "abre", "abrir", "escreve", "escrever", "poema", "bloco",
            "notas", "quero", "favor", "tudo", "bem", "obrigado", "obrigada", "agora", "tambem",
            "trabalho", "preciso", "sobre",
        ],
    ),
    (
        "es",
        &[
            "a", "no", "lo", "aquí", "sí", "estoy", "soy", "vamos", "tiene", "tienen", "hace",
            "el", "los", "las", "por", "con", "para", "del", "su", "sus", "al", "más", "mas",
            "pero", "está", "están", "muy", "cuando", "donde", "porque", "todo", "hay", "ser",
            "este", "esta", "yo", "nosotros", "ellos", "ella", "también", "tambien", "siempre",
            "nunca", "hacer", "decir", "puede", "un", "una", "es", "que", "se", "en", "de", "la",
            "le", "abre", "abrir", "escribe", "escribir", "poema", "bloc", "notas", "quiero",
            "porfa", "favor", "gracias", "ahora", "trabajo", "necesito", "sobre",
        ],
    ),
    (
        "fr",
        &[
            "à",
            "de",
            "et",
            "que",
            "je",
            "tu",
            "on",
            "ne",
            "se",
            "son",
            "sa",
            "ses",
            "mon",
            "ma",
            "mes",
            "ai",
            "suis",
            "es",
            "les",
            "des",
            "une",
            "est",
            "et",
            "dans",
            "pour",
            "avec",
            "sur",
            "pas",
            "plus",
            "qui",
            "aux",
            "cette",
            "ces",
            "il",
            "elle",
            "nous",
            "vous",
            "ils",
            "elles",
            "mais",
            "comme",
            "très",
            "tres",
            "tout",
            "faire",
            "dire",
            "peut",
            "sont",
            "être",
            "etre",
            "avoir",
            "aussi",
            "toujours",
            "jamais",
            "le",
            "la",
            "un",
            "ce",
            "au",
            "ouvre",
            "ouvrir",
            "ecris",
            "écris",
            "écrire",
            "poeme",
            "poème",
            "bloc",
            "notes",
            "veux",
            "merci",
            "maintenant",
        ],
    ),
    (
        "de",
        &[
            "zu",
            "im",
            "am",
            "den",
            "dem",
            "des",
            "es",
            "man",
            "mich",
            "dich",
            "sich",
            "uns",
            "euch",
            "mein",
            "dein",
            "kein",
            "keine",
            "nichts",
            "der",
            "die",
            "das",
            "und",
            "ist",
            "sind",
            "ein",
            "eine",
            "einen",
            "mit",
            "für",
            "fur",
            "auf",
            "nicht",
            "ich",
            "du",
            "er",
            "sie",
            "wir",
            "ihr",
            "aber",
            "auch",
            "wie",
            "wenn",
            "dass",
            "noch",
            "nur",
            "sehr",
            "kann",
            "wird",
            "werden",
            "haben",
            "hat",
            "sein",
            "aus",
            "bei",
            "nach",
            "über",
            "uber",
            "offne",
            "öffne",
            "schreibe",
            "gedicht",
            "notizblock",
            "bitte",
            "danke",
            "jetzt",
            "arbeiten",
            "brauche",
        ],
    ),
    (
        "it",
        &[
            "a", "e", "di", "da", "in", "su", "si", "ci", "mi", "ti", "vi", "ho", "hai", "ha",
            "io", "tu", "lui", "lei", "noi", "voi", "loro", "il", "lo", "gli", "le", "che", "è",
            "un", "una", "per", "con", "non", "sono", "questo", "questa", "molto", "anche", "come",
            "ma", "più", "piu", "quando", "dove", "perché", "perche", "fare", "dire", "può", "puo",
            "sempre", "mai", "della", "degli", "nel", "nella", "apri", "scrivere", "poesia",
            "blocco", "note", "voglio", "grazie",
        ],
    ),
    (
        "nl",
        &[
            "is",
            "was",
            "om",
            "te",
            "er",
            "het",
            "een",
            "en",
            "van",
            "dat",
            "die",
            "niet",
            "met",
            "voor",
            "op",
            "ik",
            "je",
            "hij",
            "zij",
            "wij",
            "jullie",
            "maar",
            "ook",
            "als",
            "dan",
            "nog",
            "alleen",
            "heel",
            "kan",
            "wordt",
            "worden",
            "hebben",
            "heeft",
            "zijn",
            "uit",
            "bij",
            "naar",
            "over",
            "de",
            "open",
            "schrijf",
            "gedicht",
            "notitieblok",
            "graag",
            "bedankt",
            "nu",
        ],
    ),
    (
        "ca",
        &[
            "a", "en", "de", "si", "ho", "has", "ha", "hem", "heu", "han", "soc", "ets", "som",
            "sou", "el", "la", "els", "les", "un", "una", "que", "del", "i", "amb", "per",
            "perquè", "pero", "aquest", "aquesta", "molt", "també", "quan", "on", "no", "és",
            "són", "vull", "pots", "fer", "dir", "sempre", "mai", "obre", "escriu", "poema",
            "bloc", "notes", "gràcies", "ara",
        ],
    ),
    (
        "pl",
        &[
            "i",
            "w",
            "nie",
            "na",
            "się",
            "sie",
            "z",
            "do",
            "że",
            "ze",
            "jest",
            "są",
            "sa",
            "to",
            "jak",
            "ale",
            "po",
            "dla",
            "od",
            "za",
            "przez",
            "przy",
            "tak",
            "już",
            "juz",
            "tylko",
            "może",
            "moze",
            "bardzo",
            "kiedy",
            "gdzie",
            "dlaczego",
            "który",
            "ktory",
            "która",
            "ktora",
            "które",
            "ktore",
            "ten",
            "ta",
            "te",
            "jestem",
            "możesz",
            "mozesz",
            "otwórz",
            "otworz",
            "napisz",
            "wiersz",
            "notatnik",
            "proszę",
            "prosze",
            "dziękuję",
            "teraz",
        ],
    ),
    (
        "ro",
        &[
            "și",
            "si",
            "în",
            "in",
            "nu",
            "cu",
            "pe",
            "la",
            "din",
            "de",
            "este",
            "sunt",
            "că",
            "ca",
            "să",
            "sa",
            "un",
            "o",
            "pentru",
            "dar",
            "mai",
            "se",
            "ce",
            "care",
            "când",
            "cand",
            "unde",
            "foarte",
            "pot",
            "vreau",
            "face",
            "spune",
            "acum",
            "aici",
            "acolo",
            "deschide",
            "scrie",
            "poezie",
            "notite",
            "mulțumesc",
            "multumesc",
        ],
    ),
    (
        "cs",
        &[
            "a",
            "v",
            "na",
            "se",
            "je",
            "že",
            "ze",
            "to",
            "s",
            "z",
            "do",
            "pro",
            "ale",
            "po",
            "od",
            "za",
            "jako",
            "tak",
            "už",
            "uz",
            "jen",
            "může",
            "muze",
            "velmi",
            "když",
            "kdyz",
            "kde",
            "proč",
            "proc",
            "který",
            "ktery",
            "která",
            "ktera",
            "které",
            "ktere",
            "jsou",
            "není",
            "neni",
            "jsem",
            "chci",
            "dělat",
            "delat",
            "říct",
            "rict",
            "otevři",
            "otevri",
            "napiš",
            "napis",
            "báseň",
            "basen",
            "blok",
            "poznámky",
            "poznamky",
            "prosím",
            "prosim",
            "děkuji",
        ],
    ),
    (
        "sk",
        &[
            "a",
            "v",
            "na",
            "sa",
            "je",
            "že",
            "ze",
            "to",
            "s",
            "z",
            "do",
            "pre",
            "ale",
            "po",
            "od",
            "za",
            "ako",
            "tak",
            "už",
            "uz",
            "len",
            "môže",
            "moze",
            "veľmi",
            "velmi",
            "keď",
            "ked",
            "kde",
            "prečo",
            "preco",
            "ktorý",
            "ktory",
            "ktorá",
            "ktora",
            "ktoré",
            "ktore",
            "sú",
            "su",
            "nie",
            "som",
            "chcem",
            "robiť",
            "robit",
            "povedať",
            "povedat",
            "otvor",
            "napíš",
            "napis",
            "báseň",
            "basen",
            "poznámky",
            "poznamky",
            "prosím",
            "prosim",
            "ďakujem",
        ],
    ),
    (
        "sv",
        &[
            "och",
            "i",
            "att",
            "det",
            "som",
            "en",
            "ett",
            "är",
            "ar",
            "på",
            "pa",
            "för",
            "for",
            "med",
            "till",
            "av",
            "den",
            "de",
            "inte",
            "om",
            "men",
            "också",
            "ocksa",
            "när",
            "nar",
            "var",
            "varför",
            "varfor",
            "kan",
            "ska",
            "vill",
            "har",
            "jag",
            "du",
            "vi",
            "han",
            "hon",
            "öppna",
            "oppna",
            "skriv",
            "dikt",
            "anteckningar",
            "tack",
            "nu",
            "behöver",
            "behover",
        ],
    ),
    (
        "da",
        &[
            "og", "i", "at", "det", "som", "en", "et", "er", "på", "pa", "for", "med", "til", "af",
            "den", "de", "ikke", "om", "men", "også", "ogsa", "når", "nar", "hvor", "hvorfor",
            "kan", "skal", "vil", "har", "jeg", "du", "vi", "han", "hun", "åbn", "abn", "skriv",
            "digt", "noter", "tak", "nu", "brug",
        ],
    ),
    (
        "no",
        &[
            "og", "i", "å", "a", "det", "som", "en", "et", "er", "på", "pa", "for", "med", "til",
            "av", "den", "de", "ikke", "om", "men", "også", "ogsa", "når", "nar", "hvor",
            "hvorfor", "kan", "skal", "vil", "har", "jeg", "du", "vi", "han", "hun", "åpne",
            "apne", "skriv", "dikt", "notater", "takk", "nå", "na", "trenger",
        ],
    ),
    (
        "fi",
        &[
            "ja",
            "on",
            "ei",
            "se",
            "että",
            "etta",
            "kuin",
            "mutta",
            "myös",
            "myos",
            "kun",
            "missä",
            "missa",
            "miksi",
            "miten",
            "voi",
            "pitää",
            "pitaa",
            "haluan",
            "tehdä",
            "tehda",
            "sanoa",
            "minä",
            "mina",
            "sinä",
            "sina",
            "hän",
            "han",
            "me",
            "te",
            "he",
            "tämä",
            "tama",
            "tuo",
            "nyt",
            "tässä",
            "tassa",
            "avaa",
            "kirjoita",
            "runo",
            "muistio",
            "kiitos",
            "tarvitsen",
        ],
    ),
    (
        "hu",
        &[
            "a",
            "az",
            "és",
            "es",
            "hogy",
            "nem",
            "is",
            "van",
            "vannak",
            "egy",
            "de",
            "vagy",
            "ha",
            "már",
            "mar",
            "csak",
            "lehet",
            "nagyon",
            "amikor",
            "hol",
            "miért",
            "miert",
            "amely",
            "aki",
            "én",
            "en",
            "te",
            "ő",
            "o",
            "mi",
            "ti",
            "ők",
            "ok",
            "akarok",
            "csinálni",
            "csinalni",
            "mondani",
            "nyisd",
            "meg",
            "írj",
            "irj",
            "vers",
            "jegyzet",
            "köszönöm",
            "koszonom",
            "most",
        ],
    ),
    (
        "el",
        &[
            "και",
            "το",
            "η",
            "ο",
            "τα",
            "οι",
            "του",
            "της",
            "των",
            "σε",
            "με",
            "για",
            "από",
            "απο",
            "που",
            "να",
            "δεν",
            "είναι",
            "ειναι",
            "είμαι",
            "ειμαι",
            "θα",
            "στο",
            "στη",
            "στον",
            "στην",
            "αλλά",
            "αλλα",
            "επίσης",
            "επισης",
            "όταν",
            "οταν",
            "πού",
            "που",
            "γιατί",
            "γιατι",
            "μπορεί",
            "μπορει",
            "θέλω",
            "θελω",
            "κάνω",
            "κανω",
            "πω",
            "άνοιξε",
            "ανοιξε",
            "γράψε",
            "γραψε",
            "ποίημα",
            "ποιημα",
            "ευχαριστώ",
            "ευχαριστω",
            "τώρα",
            "τωρα",
        ],
    ),
    (
        "tr",
        &[
            "ve",
            "bir",
            "bu",
            "şu",
            "su",
            "o",
            "da",
            "de",
            "için",
            "icin",
            "ile",
            "çok",
            "cok",
            "ama",
            "ne",
            "nasıl",
            "nasil",
            "neden",
            "nerede",
            "hangi",
            "var",
            "yok",
            "değil",
            "degil",
            "ben",
            "sen",
            "biz",
            "siz",
            "onlar",
            "istiyorum",
            "yapmak",
            "söylemek",
            "soylemek",
            "şimdi",
            "simdi",
            "burada",
            "aç",
            "ac",
            "yaz",
            "şiir",
            "siir",
            "not",
            "defteri",
            "lütfen",
            "lutfen",
            "teşekkürler",
            "tesekkurler",
        ],
    ),
    (
        "ru",
        &[
            "и",
            "в",
            "не",
            "на",
            "что",
            "я",
            "он",
            "она",
            "это",
            "с",
            "как",
            "а",
            "то",
            "все",
            "так",
            "но",
            "да",
            "ты",
            "мы",
            "вы",
            "они",
            "быть",
            "был",
            "было",
            "есть",
            "для",
            "по",
            "из",
            "к",
            "у",
            "о",
            "за",
            "от",
            "до",
            "или",
            "если",
            "когда",
            "где",
            "почему",
            "который",
            "которая",
            "которые",
            "очень",
            "можно",
            "хочу",
            "сделать",
            "сказать",
            "открой",
            "напиши",
            "стих",
            "блокнот",
            "пожалуйста",
            "спасибо",
            "сейчас",
        ],
    ),
    (
        "uk",
        &[
            "і",
            "в",
            "не",
            "на",
            "що",
            "я",
            "він",
            "вона",
            "це",
            "з",
            "як",
            "а",
            "то",
            "все",
            "так",
            "але",
            "та",
            "ти",
            "ми",
            "ви",
            "вони",
            "бути",
            "був",
            "було",
            "є",
            "для",
            "по",
            "із",
            "до",
            "або",
            "якщо",
            "коли",
            "де",
            "чому",
            "який",
            "яка",
            "які",
            "дуже",
            "можна",
            "хочу",
            "зробити",
            "сказати",
            "відкрий",
            "напиши",
            "вірш",
            "блокнот",
            "будь ласка",
            "дякую",
            "зараз",
        ],
    ),
    ("ar", &[]),
    ("hi", &[]),
    ("ja", &[]),
    ("ko", &[]),
    ("zh", &[]),
];

/// Letters that belong to one of the languages above, so a single `ã` or `ñ`
/// in a short sentence says as much as a whole word.
const LETTERS: &[(&str, &[char])] = &[
    ("pt", &['ã', 'õ', 'ç']),
    ("es", &['ñ', '¿', '¡']),
    ("de", &['ß']),
    ("fr", &['œ']),
    ("ca", &['à', 'è', 'ó', 'ú']),
    ("pl", &['ą', 'ę', 'ł', 'ń', 'ś', 'ź', 'ż']),
    ("ro", &['ă', 'â', 'î', 'ș', 'ț']),
    ("cs", &['č', 'ď', 'ě', 'ň', 'ř', 'š', 'ů', 'ž']),
    ("sk", &['ľ', 'ĺ', 'ŕ', 'ô', 'ä']),
    ("sv", &['å', 'ä', 'ö']),
    ("da", &['æ', 'ø']),
    ("no", &['æ', 'ø']),
    ("fi", &['ä', 'ö']),
    ("hu", &['ő', 'ű']),
    ("tr", &['ğ', 'ı', 'ş', 'İ']),
];

pub const MOST: usize = 8;
pub const KNOWN: [&str; 26] = [
    "en", "pt", "es", "fr", "de", "it", "nl", "ca", "pl", "ro", "cs", "sk", "sv", "da", "no", "fi",
    "hu", "el", "tr", "ru", "uk", "ar", "hi", "ja", "ko", "zh",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Guess {
    pub language: String,
    pub score: f32,
    pub words: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detection {
    pub primary: Option<Guess>,
    pub languages: Vec<String>,
}

fn plain_char(character: char) -> char {
    match character {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        'ý' | 'ÿ' | 'Ý' => 'y',
        'č' | 'Č' => 'c',
        'ď' | 'Ď' => 'd',
        'ě' | 'Ě' => 'e',
        'ł' | 'Ł' => 'l',
        'ň' | 'Ň' => 'n',
        'ř' | 'Ř' => 'r',
        'š' | 'Š' => 's',
        'ť' | 'Ť' => 't',
        'ů' | 'Ů' => 'u',
        'ž' | 'Ž' => 'z',
        'ą' | 'Ą' => 'a',
        'ć' | 'Ć' => 'c',
        'ę' | 'Ę' => 'e',
        'ś' | 'Ś' => 's',
        'ź' | 'Ź' => 'z',
        'ż' | 'Ż' => 'z',
        'ă' | 'Ă' => 'a',
        'ș' | 'Ș' => 's',
        'ț' | 'Ț' => 't',
        'ő' | 'Ő' => 'o',
        'ű' | 'Ű' => 'u',
        'ğ' | 'Ğ' => 'g',
        'ı' | 'İ' => 'i',
        'ş' | 'Ş' => 's',
        'ľ' | 'Ľ' | 'ĺ' | 'Ĺ' => 'l',
        'ŕ' | 'Ŕ' => 'r',
        other => other,
    }
}

fn fold_word(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(plain_char)
        .collect()
}

fn fold(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric() && character != '\'')
        .filter(|word| !word.is_empty())
        .map(fold_word)
        .collect()
}

fn table_has(language: &str, word: &str) -> bool {
    WORDS
        .iter()
        .find(|(code, _)| *code == language)
        .is_some_and(|(_, table)| table.iter().any(|entry| fold_word(entry) == word))
}

fn is_kana(character: char) -> bool {
    matches!(character as u32,
        0x3040..=0x309f | 0x30a0..=0x30ff | 0x31f0..=0x31ff | 0xff66..=0xff9d)
}

fn is_hangul(character: char) -> bool {
    matches!(character as u32, 0xac00..=0xd7af | 0x1100..=0x11ff | 0x3130..=0x318f)
}

fn is_han(character: char) -> bool {
    matches!(character as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff)
}

fn is_cyrillic(character: char) -> bool {
    matches!(character as u32, 0x0400..=0x052f)
}

fn is_greek(character: char) -> bool {
    matches!(character as u32, 0x0370..=0x03ff | 0x1f00..=0x1fff)
}

fn is_arabic(character: char) -> bool {
    matches!(character as u32, 0x0600..=0x06ff | 0x0750..=0x077f | 0x08a0..=0x08ff)
}

fn is_devanagari(character: char) -> bool {
    matches!(character as u32, 0x0900..=0x097f | 0xa8e0..=0xa8ff)
}

fn script_language(text: &str, preferred: &[String]) -> Option<String> {
    let allowed = |code: &str| preferred.iter().any(|kept| kept == code);
    let mut kana = 0usize;
    let mut han = 0usize;
    let mut hangul = 0usize;
    let mut cyrillic = 0usize;
    let mut ukrainian = false;
    let mut greek = 0usize;
    let mut arabic = 0usize;
    let mut devanagari = 0usize;
    for character in text.chars() {
        if is_kana(character) {
            kana += 1;
        } else if is_hangul(character) {
            hangul += 1;
        } else if is_han(character) {
            han += 1;
        } else if is_cyrillic(character) {
            cyrillic += 1;
            if matches!(character, 'і' | 'ї' | 'є' | 'ґ' | 'І' | 'Ї' | 'Є' | 'Ґ') {
                ukrainian = true;
            }
        } else if is_greek(character) {
            greek += 1;
        } else if is_arabic(character) {
            arabic += 1;
        } else if is_devanagari(character) {
            devanagari += 1;
        }
    }
    let mut candidates: Vec<(&str, usize)> = Vec::new();
    if kana > 0 && allowed("ja") {
        candidates.push(("ja", kana + han));
    } else if han > 0 && allowed("zh") {
        candidates.push(("zh", han));
    }
    if hangul > 0 && allowed("ko") {
        candidates.push(("ko", hangul));
    }
    if cyrillic > 0 {
        if ukrainian && allowed("uk") {
            candidates.push(("uk", cyrillic));
        } else if allowed("ru") {
            candidates.push(("ru", cyrillic));
        }
    }
    if greek > 0 && allowed("el") {
        candidates.push(("el", greek));
    }
    if arabic > 0 && allowed("ar") {
        candidates.push(("ar", arabic));
    }
    if devanagari > 0 && allowed("hi") {
        candidates.push(("hi", devanagari));
    }
    candidates
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(code, _)| code.to_string())
}

/// Scores every preferred language Dictate can tell apart and returns the
/// highest, with the earlier language winning a tie. A sentence with no
/// function word of any of them returns `None` instead of a coin toss.
pub fn guess(text: &str, preferred: &[String]) -> Option<Guess> {
    let words = fold(text);
    if let Some(language) = script_language(text, preferred) {
        return Some(Guess {
            language,
            score: 1.0,
            words: words.len().max(1),
        });
    }
    if words.len() < 2 {
        return None;
    }
    let lowered = text.to_lowercase();
    let mut best: Option<Guess> = None;
    for language in preferred {
        if !WORDS.iter().any(|(code, _)| code == language) {
            continue;
        }
        let hits = words
            .iter()
            .filter(|word| table_has(language, word))
            .count();
        let letters = LETTERS
            .iter()
            .find(|(code, _)| code == language)
            .map(|(_, letters)| {
                letters
                    .iter()
                    .filter(|letter| lowered.contains(**letter))
                    .count()
            })
            .unwrap_or(0);
        let score = (hits as f32 + letters as f32 * 0.5) / words.len() as f32;
        if score <= 0.0 {
            continue;
        }
        if best.as_ref().is_none_or(|kept| score > kept.score) {
            best = Some(Guess {
                language: language.clone(),
                score: (score * 1000.0).round() / 1000.0,
                words: words.len(),
            });
        }
    }
    best
}

fn add_language(counts: &mut Vec<(String, usize)>, code: &str, weight: usize) {
    if code.is_empty() {
        return;
    }
    if let Some(entry) = counts.iter_mut().find(|(kept, _)| kept == code) {
        entry.1 += weight;
    } else {
        counts.push((code.to_string(), weight));
    }
}

/// Finds the main language of a transcript and every other language that
/// appears in it, so a person can switch language inside one sentence.
pub fn detect(text: &str, preferred: &[String]) -> Detection {
    let primary = guess(text, preferred);
    let mut counts: Vec<(String, usize)> = Vec::new();
    let mut primary_code = String::new();
    if let Some(guess) = &primary {
        primary_code.clone_from(&guess.language);
        add_language(&mut counts, &guess.language, 1000);
    }
    if let Some(code) = script_language(text, preferred) {
        if code != primary_code {
            add_language(&mut counts, &code, 20);
        }
    }
    let words = fold(text);
    for word in &words {
        let matches: Vec<&String> = preferred
            .iter()
            .filter(|language| table_has(language, word))
            .collect();
        if matches.len() == 1 {
            add_language(&mut counts, matches[0], 1);
        }
    }
    for segment in text.split(|character: char| {
        matches!(character, '.' | '!' | '?' | '\n' | ';' | ':' | '—' | '–')
    }) {
        if let Some(guess) = guess(segment, preferred) {
            if guess.language != primary_code {
                add_language(&mut counts, &guess.language, 2);
            }
        }
    }
    counts.sort_by(|(left_code, left_weight), (right_code, right_weight)| {
        let left_primary = *left_code == primary_code;
        let right_primary = *right_code == primary_code;
        right_primary
            .cmp(&left_primary)
            .then_with(|| right_weight.cmp(left_weight))
            .then_with(|| {
                let left_index = preferred
                    .iter()
                    .position(|code| code == left_code)
                    .unwrap_or(usize::MAX);
                let right_index = preferred
                    .iter()
                    .position(|code| code == right_code)
                    .unwrap_or(usize::MAX);
                left_index.cmp(&right_index)
            })
    });
    let languages: Vec<String> = counts
        .into_iter()
        .map(|(code, _)| code)
        .filter(|code| preferred.iter().any(|kept| kept == code))
        .take(4)
        .collect();
    Detection { primary, languages }
}

/// Reads the preferred languages a person typed, as `pt, en`. An empty list
/// is allowed and means the pair in use, from then to.
pub fn check_list(codes: &[String]) -> Result<Vec<String>, String> {
    let mut kept: Vec<String> = Vec::new();
    for code in codes {
        let code = code.trim().to_ascii_lowercase();
        if code.is_empty() {
            continue;
        }
        if !crate::config::check_language(&code) {
            return Err(format!(
                "\"{code}\" is not a language; write two letter codes such as pt, en or es"
            ));
        }
        if !KNOWN.contains(&code.as_str()) {
            return Err(format!(
                "Dictate tells {known} apart; a guess can never be {code}",
                known = KNOWN.join(", ")
            ));
        }
        if !kept.contains(&code) {
            kept.push(code);
        }
    }
    if kept.len() > MOST {
        return Err(format!(
            "Dictate detects up to {MOST} languages; {kept_len} were given",
            kept_len = kept.len()
        ));
    }
    Ok(kept)
}

/// Splits a comma or space separated list into codes, for the command line.
pub fn split(text: &str) -> Vec<String> {
    text.split([',', ' ', ';'])
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(|code| code.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{check_list, detect, guess, split};

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|code| code.to_string()).collect()
    }

    #[test]
    fn a_sentence_is_read_in_the_language_of_its_words() {
        let english = guess(
            "The eight o'clock train leaves from platform three.",
            &codes(&["pt", "en"]),
        );
        assert_eq!(english.map(|guess| guess.language), Some("en".to_string()));
        let portuguese = guess(
            "O comboio das oito parte da plataforma três.",
            &codes(&["pt", "en"]),
        );
        assert_eq!(
            portuguese.map(|guess| guess.language),
            Some("pt".to_string())
        );
    }

    #[test]
    fn a_name_alone_is_not_guessed() {
        assert!(guess("Dictatew", &codes(&["pt", "en"])).is_none());
    }

    #[test]
    fn a_mixed_sentence_keeps_every_language_it_uses() {
        let detection = detect(
            "Abre o bloco de notas and write me a short poem",
            &codes(&["pt", "en"]),
        );
        assert!(detection.languages.contains(&"pt".to_string()));
        assert!(detection.languages.contains(&"en".to_string()));
    }

    #[test]
    fn a_script_names_its_language_without_function_words() {
        let japanese = guess("こんにちは", &codes(&["en", "ja", "pt"]));
        assert_eq!(japanese.map(|guess| guess.language), Some("ja".to_string()));
        let russian = guess("Привет мир", &codes(&["en", "ru", "uk"]));
        assert_eq!(russian.map(|guess| guess.language), Some("ru".to_string()));
        let ukrainian = guess("Привіт світе", &codes(&["en", "ru", "uk"]));
        assert_eq!(
            ukrainian.map(|guess| guess.language),
            Some("uk".to_string())
        );
    }

    #[test]
    fn shared_words_do_not_invent_a_second_language() {
        let pool = codes(&["pt", "es", "fr", "it", "en", "de", "ca", "nl"]);
        let spanish = detect("El gato está aquí", &pool);
        assert_eq!(spanish.languages, codes(&["es"]));
        let portuguese = detect("O gato está aqui", &pool);
        assert_eq!(portuguese.languages, codes(&["pt"]));
        let english = detect("This is a test of the system", &pool);
        assert_eq!(english.languages, codes(&["en"]));
    }

    #[test]
    fn a_list_refuses_a_word_that_is_not_a_code() {
        assert_eq!(
            check_list(&codes(&["PT", "en", "pt"])),
            Ok(codes(&["pt", "en"]))
        );
        assert!(check_list(&codes(&["english"])).is_err());
    }

    #[test]
    fn a_list_refuses_unknown_codes_and_more_than_eight_languages() {
        assert_eq!(
            check_list(&split("pt, en; es")),
            Ok(codes(&["pt", "en", "es"]))
        );
        assert!(check_list(&codes(&["xx"])).is_err());
        let many = codes(&["en", "pt", "es", "fr", "de", "it", "nl", "pl", "sv"]);
        assert!(check_list(&many).is_err());
    }

    #[test]
    fn a_second_script_is_kept_beside_the_main_language() {
        let detection = detect("The meeting is at noon こんにちは", &codes(&["en", "ja"]));
        assert!(detection.languages.contains(&"en".to_string()));
        assert!(detection.languages.contains(&"ja".to_string()));
    }
}
