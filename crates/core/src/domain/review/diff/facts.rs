//! What a diff is made of: changed files with a kind, and structural line signals.

/// The kind of a file no glob names.
pub const UNKNOWN: &str = "unknown";

/// How a file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// New in the range.
    Added,
    /// Present on both sides.
    Modified,
    /// Gone in the range.
    Removed,
    /// Moved, possibly edited.
    Renamed,
}

impl Status {
    /// The word rules and reports use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Modified => "modified",
            Self::Removed => "removed",
            Self::Renamed => "renamed",
        }
    }
}

/// Counts of structural lines, added and removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Signals {
    /// Added `pub` lines of Rust items.
    pub pub_signature_added: u64,
    /// Removed `pub` lines of Rust items.
    pub pub_signature_removed: u64,
    /// Added `fn` signature lines.
    pub fn_signature_added: u64,
    /// Removed `fn` signature lines.
    pub fn_signature_removed: u64,
    /// Added Markdown headings.
    pub md_heading_added: u64,
    /// Removed Markdown headings.
    pub md_heading_removed: u64,
    /// Added top-level keys and `[table]` headers of TOML, YAML and JSON.
    pub config_key_added: u64,
    /// Removed top-level keys and `[table]` headers.
    pub config_key_removed: u64,
    /// Added logging, tracing or metrics calls.
    pub log_call_added: u64,
    /// Removed logging, tracing or metrics calls.
    pub log_call_removed: u64,
    /// Added page metadata lines: title, meta, canonical, social cards, JSON-LD, `noindex`.
    pub meta_tag_added: u64,
    /// Removed page metadata lines.
    pub meta_tag_removed: u64,
    /// Added awaits, spawns, concurrency, cache lines and loops that do I/O.
    pub async_io_added: u64,
    /// Removed awaits, spawns, concurrency, cache lines and loops that do I/O.
    pub async_io_removed: u64,
}

impl Signals {
    /// `pub` item lines added plus removed.
    #[must_use]
    pub const fn pub_signature(&self) -> u64 {
        self.pub_signature_added + self.pub_signature_removed
    }

    /// `fn` signature lines added plus removed.
    #[must_use]
    pub const fn fn_signature(&self) -> u64 {
        self.fn_signature_added + self.fn_signature_removed
    }

    /// Markdown heading lines added plus removed.
    #[must_use]
    pub const fn md_heading(&self) -> u64 {
        self.md_heading_added + self.md_heading_removed
    }

    /// Config key lines added plus removed.
    #[must_use]
    pub const fn config_key(&self) -> u64 {
        self.config_key_added + self.config_key_removed
    }

    /// Logging, tracing and metrics call lines added plus removed.
    #[must_use]
    pub const fn log_call(&self) -> u64 {
        self.log_call_added + self.log_call_removed
    }

    /// Page metadata lines added plus removed.
    #[must_use]
    pub const fn meta_tag(&self) -> u64 {
        self.meta_tag_added + self.meta_tag_removed
    }

    /// Await, spawn, concurrency, cache and I/O loop lines added plus removed.
    #[must_use]
    pub const fn async_io(&self) -> u64 {
        self.async_io_added + self.async_io_removed
    }

    /// Whether any structural signal is set. The content signals (`log_call`, `meta_tag`,
    /// `async_io`) are hints for their lenses and do not count: they never make a diff
    /// non-trivial.
    #[must_use]
    pub const fn any(&self) -> bool {
        self.pub_signature() + self.fn_signature() + self.md_heading() + self.config_key() > 0
    }

    /// Adds `other` to these counts.
    pub const fn add(&mut self, other: &Self) {
        self.pub_signature_added += other.pub_signature_added;
        self.pub_signature_removed += other.pub_signature_removed;
        self.fn_signature_added += other.fn_signature_added;
        self.fn_signature_removed += other.fn_signature_removed;
        self.md_heading_added += other.md_heading_added;
        self.md_heading_removed += other.md_heading_removed;
        self.config_key_added += other.config_key_added;
        self.config_key_removed += other.config_key_removed;
        self.log_call_added += other.log_call_added;
        self.log_call_removed += other.log_call_removed;
        self.meta_tag_added += other.meta_tag_added;
        self.meta_tag_removed += other.meta_tag_removed;
        self.async_io_added += other.async_io_added;
        self.async_io_removed += other.async_io_removed;
    }
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// The path after the change (before it, for a removed file).
    pub path: String,
    /// The path before a rename.
    pub old_path: Option<String>,
    /// How it changed.
    pub status: Status,
    /// What the file is, by glob.
    pub kind: String,
    /// Added lines; 0 for a binary file.
    pub added: u64,
    /// Removed lines; 0 for a binary file.
    pub removed: u64,
    /// Its structural lines.
    pub signals: Signals,
}

/// The files of one range.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    /// The changed files, in path order.
    pub files: Vec<FileChange>,
}

impl Facts {
    /// Added lines of every file.
    #[must_use]
    pub fn added(&self) -> u64 {
        self.files.iter().map(|file| file.added).sum()
    }

    /// Removed lines of every file.
    #[must_use]
    pub fn removed(&self) -> u64 {
        self.files.iter().map(|file| file.removed).sum()
    }

    /// The signals of every file.
    #[must_use]
    pub fn signals(&self) -> Signals {
        let mut total = Signals::default();
        for file in &self.files {
            total.add(&file.signals);
        }
        total
    }

    /// Whether no file changed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

const BUILTIN: &[(&str, &[&str])] = &[
    (
        "workflow",
        &[".github/workflows/**", "action.yml", "action.yaml"],
    ),
    (
        "manifest",
        &[
            "Cargo.toml",
            "Cargo.lock",
            "package.json",
            "package-lock.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "go.mod",
            "go.sum",
            "pyproject.toml",
            "requirements*.txt",
            "Gemfile",
            "Gemfile.lock",
            "flake.nix",
            "flake.lock",
            "rust-toolchain.toml",
        ],
    ),
    (
        "test",
        &[
            "**/tests/**",
            "**/test/**",
            "**/__tests__/**",
            "*_test.*",
            "*.test.*",
            "*.spec.*",
            "test_*",
        ],
    ),
    (
        "script",
        &[
            "**/scripts/**",
            "justfile",
            "Justfile",
            "Makefile",
            "*.sh",
            "*.bash",
            "lefthook*.yml",
            "Dockerfile*",
        ],
    ),
    (
        "docs",
        &[
            "docs/**", "*.md", "*.mdx", "*.rst", "*.txt", "LICENSE*", "NOTICE",
        ],
    ),
    (
        "config",
        &[
            "*.toml",
            "*.yaml",
            "*.yml",
            "*.json",
            "*.ini",
            "*.cfg",
            ".gitignore",
            ".gitattributes",
            ".editorconfig",
            ".envrc",
            "CODEOWNERS",
        ],
    ),
    (
        "ui",
        &[
            "*.tsx", "*.jsx", "*.vue", "*.svelte", "*.css", "*.scss", "*.html",
        ],
    ),
    (
        "code",
        &[
            "*.rs",
            "*.py",
            "*.js",
            "*.mjs",
            "*.cjs",
            "*.ts",
            "*.tsx",
            "*.jsx",
            "*.go",
            "*.java",
            "*.kt",
            "*.c",
            "*.h",
            "*.cc",
            "*.cpp",
            "*.hpp",
            "*.cs",
            "*.rb",
            "*.php",
            "*.swift",
            "*.scala",
            "*.nix",
            "*.lua",
            "*.sql",
            "*.proto",
            "*.graphql",
        ],
    ),
];

/// The built-in kind names, in the order they are tried.
#[must_use]
pub fn builtin_kind_names() -> Vec<&'static str> {
    BUILTIN.iter().map(|(name, _)| *name).collect()
}

/// Which kind a path is: the first kind with a matching glob wins.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Kinds {
    custom: Vec<(String, Vec<String>)>,
}

impl Kinds {
    /// The built-in globs, with `custom` (kind, globs) tried before them.
    #[must_use]
    pub const fn new(custom: Vec<(String, Vec<String>)>) -> Self {
        Self { custom }
    }

    /// The kind of `path`, [`UNKNOWN`] when no glob matches.
    #[must_use]
    pub fn classify(&self, path: &str) -> String {
        for (kind, globs) in &self.custom {
            if globs.iter().any(|glob| glob_matches(glob, path)) {
                return kind.clone();
            }
        }
        for (kind, globs) in BUILTIN {
            if globs.iter().any(|glob| glob_matches(glob, path)) {
                return (*kind).to_owned();
            }
        }
        UNKNOWN.to_owned()
    }
}

/// Whether `glob` matches `path`: `*` and `?` stay inside a segment, a `**` segment spans any
/// number of segments, and a glob without `/` matches the file name at any depth.
fn glob_matches(glob: &str, path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    if glob.contains('/') {
        let pattern: Vec<&str> = glob.split('/').collect();
        match_segments(&pattern, &segments)
    } else {
        segments
            .last()
            .is_some_and(|name| match_segment(glob.as_bytes(), name.as_bytes()))
    }
}

fn match_segments(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| match_segments(rest, &path[skip..])),
        Some((head, rest)) => path.split_first().is_some_and(|(segment, tail)| {
            match_segment(head.as_bytes(), segment.as_bytes()) && match_segments(rest, tail)
        }),
    }
}

fn match_segment(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|skip| match_segment(rest, &text[skip..])),
        Some((b'?', rest)) => text
            .split_first()
            .is_some_and(|(_, tail)| match_segment(rest, tail)),
        Some((byte, rest)) => text
            .split_first()
            .is_some_and(|(first, tail)| first == byte && match_segment(rest, tail)),
    }
}

/// Whether `path` is a lockfile, whose lines carry no signal.
#[must_use]
pub fn is_lockfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.ends_with(".lock")
        || name == "package-lock.json"
        || name == "pnpm-lock.yaml"
        || name == "go.sum"
}

/// Counts what one added (`added`) or removed line of `path` signals, into `signals`.
pub fn scan_line(signals: &mut Signals, path: &str, added: bool, line: &str) {
    if is_lockfile(path) {
        return;
    }
    let extension = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map_or("", |(_, extension)| extension)
        .to_ascii_lowercase();
    let (publics, functions, headings, keys) = match extension.as_str() {
        "rs" => (is_pub_item(line), is_fn_signature(line), false, false),
        "md" | "mdx" => (false, false, is_heading(line), false),
        "toml" => (false, false, false, is_toml_key(line)),
        "yaml" | "yml" => (false, false, false, is_yaml_key(line)),
        "json" => (false, false, false, is_json_key(line)),
        _ => (false, false, false, false),
    };
    let logs = is_log_call_file(&extension) && is_log_call(line);
    let metas = is_meta_file(&extension) && is_meta_tag(line);
    let asyncs = is_async_file(&extension) && is_async_io(line);
    let bump = |flag: bool, on_add: &mut u64, on_remove: &mut u64| {
        if flag {
            if added {
                *on_add += 1;
            } else {
                *on_remove += 1;
            }
        }
    };
    bump(
        publics,
        &mut signals.pub_signature_added,
        &mut signals.pub_signature_removed,
    );
    bump(
        functions,
        &mut signals.fn_signature_added,
        &mut signals.fn_signature_removed,
    );
    bump(
        headings,
        &mut signals.md_heading_added,
        &mut signals.md_heading_removed,
    );
    bump(
        keys,
        &mut signals.config_key_added,
        &mut signals.config_key_removed,
    );
    bump(
        logs,
        &mut signals.log_call_added,
        &mut signals.log_call_removed,
    );
    bump(
        metas,
        &mut signals.meta_tag_added,
        &mut signals.meta_tag_removed,
    );
    bump(
        asyncs,
        &mut signals.async_io_added,
        &mut signals.async_io_removed,
    );
}

const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "go", "java", "kt", "rb", "php", "cs",
    "swift", "scala", "vue", "svelte",
];

fn is_log_call_file(extension: &str) -> bool {
    SOURCE_EXTENSIONS.contains(&extension)
}

fn is_async_file(extension: &str) -> bool {
    SOURCE_EXTENSIONS.contains(&extension)
}

fn is_meta_file(extension: &str) -> bool {
    matches!(
        extension,
        "html" | "htm" | "jsx" | "tsx" | "vue" | "svelte" | "mdx" | "astro"
    )
}

fn is_comment(line: &str) -> bool {
    let text = line.trim_start();
    text.starts_with("//")
        || text.starts_with('#')
        || text.starts_with("/*")
        || text.starts_with('*')
}

fn is_log_call(line: &str) -> bool {
    const MARKERS: &[&str] = &[
        "tracing::",
        "log::",
        "info!(",
        "warn!(",
        "error!(",
        "debug!(",
        "trace!(",
        "console.error",
        "console.warn",
        "console.info",
        "console.log",
        "console.debug",
        "logger.",
        "logging.",
        "metrics.",
        "opentelemetry",
        "statsd",
        "slog.",
        "log.print",
        "log.fatal",
        "span(",
    ];
    !is_comment(line) && MARKERS.iter().any(|marker| line.contains(marker))
}

fn is_meta_tag(line: &str) -> bool {
    const MARKERS: &[&str] = &[
        "<title",
        "<meta ",
        "rel=\"canonical\"",
        "rel='canonical'",
        "og:",
        "twitter:",
        "application/ld+json",
        "noindex",
    ];
    MARKERS.iter().any(|marker| line.contains(marker))
}

fn is_async_io(line: &str) -> bool {
    const MARKERS: &[&str] = &[
        ".await",
        "await ",
        "spawn(",
        "Promise.all",
        "asyncio.",
        "go func",
        "tokio::",
        "cache",
        "Cache",
        "memoize",
        "lru_cache",
    ];
    const IO: &[&str] = &[
        "fetch", "query", "request", "read", "write", "send", "get(", "execute", "http", "open(",
    ];
    if is_comment(line) {
        return false;
    }
    let text = line.trim_start();
    let looping = ["for ", "for(", "while ", "while(", ".forEach", ".map("]
        .iter()
        .any(|keyword| {
            text.starts_with(keyword) || (keyword.starts_with('.') && text.contains(keyword))
        });
    MARKERS.iter().any(|marker| line.contains(marker))
        || (looping && IO.iter().any(|word| line.contains(word)))
}

fn is_pub_item(line: &str) -> bool {
    let text = line.trim_start();
    !text.starts_with("//") && text.starts_with("pub ")
}

fn is_fn_signature(line: &str) -> bool {
    let mut text = line.trim_start();
    if text.starts_with("//") {
        return false;
    }
    if let Some(rest) = text.strip_prefix("pub ") {
        text = rest;
    } else if let Some(rest) = text.strip_prefix("pub(")
        && let Some((_, after)) = rest.split_once(')')
    {
        text = after.trim_start();
    }
    loop {
        let next = ["const ", "async ", "unsafe ", "default "]
            .iter()
            .find_map(|qualifier| text.strip_prefix(qualifier));
        if let Some(rest) = next {
            text = rest;
        } else if let Some(rest) = text.strip_prefix("extern ") {
            let rest = rest.trim_start();
            text = match rest
                .strip_prefix('"')
                .and_then(|quoted| quoted.split_once('"'))
            {
                Some((_, after)) => after.trim_start(),
                None => rest,
            };
        } else {
            break;
        }
    }
    text.starts_with("fn ")
}

fn is_heading(line: &str) -> bool {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    (1..=6).contains(&hashes) && line[hashes..].starts_with(' ')
}

fn is_key_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.' | '"' | '\'')
}

fn is_toml_key(line: &str) -> bool {
    let text = line.trim_end();
    if text.starts_with('[') {
        return text.ends_with(']');
    }
    text.split_once('=').is_some_and(|(key, _)| {
        let key = key.trim_end();
        !key.is_empty()
            && key.chars().all(is_key_character)
            && !line.starts_with(char::is_whitespace)
    })
}

fn is_yaml_key(line: &str) -> bool {
    line.split_once(':').is_some_and(|(key, _)| {
        !key.is_empty() && !key.starts_with('-') && key.chars().all(is_key_character)
    })
}

fn is_json_key(line: &str) -> bool {
    line.strip_prefix("  \"")
        .is_some_and(|rest| rest.contains("\":"))
}
