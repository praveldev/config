//! Tests of the rules CF-1 to CF-11 that need no macro: the files, the decoding, the problems and the modules.

// Clippy allows `unwrap` in test functions only, not in the helpers they share.
#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use pravel::{Factory, Module, ModuleOptions, Result, Validate, module};
use pravel_testing::Test;
use serde::Deserialize;

use crate::{
    __private::{DetectValidate as _, SkipValidate as _, ValidateProbe},
    ConfigError, ConfigFeature, ConfigModule, ConfigModuleOptions, ConfigService, EnvReader,
    FromEnv, Secret,
};

/// A text that stands for a secret value. No message may contain it.
const MARKER: &str = "s3cr3t-marker-9f2a";

/// A directory of the test, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    /// Creates an empty directory with a name of its own.
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "pravel-config-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// Writes a file in the directory and returns its path.
    fn file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for TempDir {
    /// Removes the directory with its files.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Makes the environment of a process from pairs.
fn process<const N: usize>(pairs: [(&str, &str); N]) -> Vec<(OsString, OsString)> {
    pairs
        .into_iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        .collect()
}

/// Loads the files named by `options` with the given environment.
fn load(options: &ConfigModuleOptions, env: Vec<(OsString, OsString)>) -> ConfigService {
    ConfigService::load_with(options, env).unwrap()
}

/// Reads a variable as text.
fn text(service: &ConfigService, name: &str) -> Option<String> {
    service.get::<String>(name).unwrap()
}

/// CF-1: a variable of the process wins over every file, and among files the first one wins.
#[test]
fn cf1_process_wins_over_files_and_the_first_file_wins() {
    let dir = TempDir::new();
    let first = dir.file(".env.local", "A=first\nB=first\n");
    let second = dir.file(".env", "A=second\nB=second\nC=second\n");
    let options = ConfigModuleOptions::new().env_file_path([first, second]);
    let service = load(&options, process([("B", "process")]));
    assert_eq!(text(&service, "A").as_deref(), Some("first"));
    assert_eq!(text(&service, "B").as_deref(), Some("process"));
    assert_eq!(text(&service, "C").as_deref(), Some("second"));
}

/// CF-1: the environment of the process is not read by the loader of the files, only the map that is given.
#[test]
fn cf1_the_files_do_not_read_the_real_environment() {
    let dir = TempDir::new();
    let options = ConfigModuleOptions::new().env_file_path([dir.file(".env", "A=1\n")]);
    let service = load(&options, Vec::new());
    assert!(text(&service, "PATH").is_none());
    assert!(text(&service, "HOME").is_none());
    assert_eq!(text(&service, "A").as_deref(), Some("1"));
}

/// CF-3, CF-5: the files are read once and do not change the environment of the process.
#[test]
fn cf3_cf5_the_files_are_read_once_and_stay_out_of_the_process() {
    let dir = TempDir::new();
    let path = dir.file(".env", "PRAVEL_CFG_TEST_CF3=before\n");
    let service = load(
        &ConfigModuleOptions::new().env_file_path([path]),
        Vec::new(),
    );
    dir.file(".env", "PRAVEL_CFG_TEST_CF3=after\n");
    assert_eq!(
        text(&service, "PRAVEL_CFG_TEST_CF3").as_deref(),
        Some("before")
    );
    assert!(std::env::var_os("PRAVEL_CFG_TEST_CF3").is_none());
}

/// `ignore_env_file` reads the environment only.
#[test]
fn ignore_env_file_skips_every_file() {
    let dir = TempDir::new();
    let options = ConfigModuleOptions::new()
        .env_file_path([dir.file(".env", "A=1\n")])
        .ignore_env_file(true);
    let service = load(&options, process([("B", "2")]));
    assert!(text(&service, "A").is_none());
    assert_eq!(text(&service, "B").as_deref(), Some("2"));
}

/// CF-2: a file that does not exist is skipped.
#[test]
fn cf2_a_missing_file_is_skipped() {
    let dir = TempDir::new();
    let missing = dir.0.join("nothing-here.env");
    let options = ConfigModuleOptions::new().env_file_path([missing, dir.file(".env", "A=1\n")]);
    assert_eq!(text(&load(&options, Vec::new()), "A").as_deref(), Some("1"));
}

/// CF-2, CF-10: a syntax error stops the start with the path and the position, and no part of the line.
#[test]
fn cf2_a_syntax_error_names_the_file_and_the_position_only() {
    let dir = TempDir::new();
    let bad = dir.file(".env.local", &format!("OK=1\nA=\"{MARKER}\nB=2\n"));
    let options = ConfigModuleOptions::new().env_file_path([bad.clone()]);
    let error = ConfigService::load_with(&options, Vec::new()).unwrap_err();
    let shown = error.to_string();
    assert!(
        shown.contains(&format!("{}: syntax error at line ", bad.display())),
        "{shown}"
    );
    assert!(!shown.contains(MARKER), "{shown}");
    assert!(!format!("{error:?}").contains(MARKER));
}

/// CF-2: a file that cannot be read, such as a directory, stops the start.
#[test]
fn cf2_a_file_that_cannot_be_read_stops_the_start() {
    let dir = TempDir::new();
    let options = ConfigModuleOptions::new().env_file_path([dir.0.clone()]);
    let error = ConfigService::load_with(&options, Vec::new()).unwrap_err();
    assert_eq!(error.problems().len(), 1);
    assert!(error.problems()[0].contains("cannot be read"), "{error}");
}

/// CF-4: `$` is an ordinary character in a file.
#[test]
fn cf4_a_dollar_sign_stays_as_it_is() {
    let dir = TempDir::new();
    let hash = "$2b$12$abcdefghijklmnopqrstuuK8vQ0c9J3e1b";
    let path = dir.file(
        ".env",
        &format!("A=a$b$$c\nHASH={hash}\nQ='x${{Y}}'\nB=${{A}}\n"),
    );
    let service = load(
        &ConfigModuleOptions::new().env_file_path([path]),
        process([("Y", "no")]),
    );
    assert_eq!(text(&service, "A").as_deref(), Some("a$b$$c"));
    assert_eq!(text(&service, "HASH").as_deref(), Some(hash));
    assert_eq!(text(&service, "Q").as_deref(), Some("x${Y}"));
    assert_eq!(text(&service, "B").as_deref(), Some("${A}"));
}

/// A value of the process that is not Unicode is a problem when it is read, and its name is kept.
#[cfg(unix)]
#[test]
fn a_value_that_is_not_unicode_is_a_problem() {
    use std::os::unix::ffi::OsStringExt;

    let env = vec![(OsString::from("RAW"), OsString::from_vec(vec![0xff, 0xfe]))];
    let service = load(&ConfigModuleOptions::new().ignore_env_file(true), env);
    let error = service.get::<String>("RAW").unwrap_err();
    assert_eq!(error.problems(), ["RAW is not valid Unicode"]);
    assert!(format!("{service:?}").contains("RAW"));
}

/// The levels of a unit enum, by their serde names.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Development,
    Production,
}

/// Reads `name` from a service with one variable and returns the problem, if any.
fn problem_of<T: serde::de::DeserializeOwned + std::fmt::Debug>(
    name: &str,
    value: &str,
) -> Option<String> {
    let service = ConfigService::from_vars([(name, value)]);
    service
        .get::<T>(name)
        .err()
        .map(|error| error.problems().join("; "))
}

/// CF-6: the types that serde asks for are read from text.
#[test]
fn cf6_values_are_decoded_by_their_type() {
    let service = ConfigService::from_vars([
        ("S", "plain text"),
        ("N", "8080"),
        ("NEG", "-5"),
        ("F", "1.5"),
        ("T", "true"),
        ("ONE", "1"),
        ("ZERO", "0"),
        ("MODE", "production"),
        ("LIST", " 1, 2 ,3"),
        ("EMPTY", ""),
        ("ADDR", "127.0.0.1:3000"),
        ("C", "x"),
        ("PAIR", "a,b"),
    ]);
    assert_eq!(service.get_or_throw::<String>("S").unwrap(), "plain text");
    assert_eq!(service.get_or_throw::<u16>("N").unwrap(), 8080);
    assert_eq!(service.get_or_throw::<i8>("NEG").unwrap(), -5);
    assert_eq!(service.get_or_throw::<f64>("F").unwrap(), 1.5);
    assert!(service.get_or_throw::<bool>("T").unwrap());
    assert!(service.get_or_throw::<bool>("ONE").unwrap());
    assert!(!service.get_or_throw::<bool>("ZERO").unwrap());
    assert_eq!(
        service.get_or_throw::<Mode>("MODE").unwrap(),
        Mode::Production
    );
    assert_eq!(service.get_or_throw::<Vec<u16>>("LIST").unwrap(), [1, 2, 3]);
    assert_eq!(
        service.get_or_throw::<Vec<u16>>("EMPTY").unwrap(),
        Vec::<u16>::new()
    );
    assert_eq!(
        service.get_or_throw::<SocketAddr>("ADDR").unwrap(),
        "127.0.0.1:3000".parse::<SocketAddr>().unwrap()
    );
    assert_eq!(service.get_or_throw::<char>("C").unwrap(), 'x');
    assert_eq!(
        service.get_or_throw::<(String, String)>("PAIR").unwrap().1,
        "b"
    );
    assert_eq!(
        service.get_or_throw::<Secret<u16>>("N").unwrap().expose(),
        &8080
    );
}

/// CF-6: a text that does not fit gives the message of its type, without the text.
#[test]
fn cf6_wrong_values_give_fixed_messages() {
    let cases: [(Option<String>, &str); 11] = [
        (
            problem_of::<u16>("PORT", "70000"),
            "PORT must be a whole number from 0 to 65535",
        ),
        (
            problem_of::<u16>("PORT", "-1"),
            "PORT must be a whole number from 0 to 65535",
        ),
        (
            problem_of::<i8>("PORT", "x"),
            "PORT must be a whole number from -128 to 127",
        ),
        (problem_of::<f32>("RATE", "fast"), "RATE must be a number"),
        (
            problem_of::<bool>("DEBUG", "yes"),
            "DEBUG must be `true` or `false`",
        ),
        (
            problem_of::<Mode>("NODE_ENV", "staging"),
            "NODE_ENV must be one of `development`, `production`",
        ),
        (
            problem_of::<SocketAddr>("ADDR", "nope"),
            "ADDR is not valid: invalid socket address syntax",
        ),
        (
            problem_of::<HashMap<String, String>>("MAP", "a=b"),
            "MAP is a group of settings: read it with `#[env(nested)]`",
        ),
        (
            problem_of::<Vec<u8>>("LIST", "1,x"),
            "LIST must be a whole number from 0 to 255",
        ),
        (
            problem_of::<(u8, u8)>("PAIR", "1"),
            "PAIR has the wrong number of items",
        ),
        (problem_of::<char>("C", "xy"), "C must be one character"),
    ];
    for (found, expected) in cases {
        assert_eq!(found.as_deref(), Some(expected));
    }
}

/// CF-7: a variable that is set and empty counts as set. `Option` is `Some` when the variable is set.
#[test]
fn cf7_an_empty_variable_is_set() {
    let service = ConfigService::from_vars([("EMPTY", "")]);
    assert_eq!(service.get_or_throw::<String>("EMPTY").unwrap(), "");
    assert_eq!(
        service.get::<Option<String>>("EMPTY").unwrap(),
        Some(Some(String::new()))
    );
    assert!(service.get::<u16>("EMPTY").is_err());
    let mut reader = EnvReader::new(&service);
    assert_eq!(
        reader.required::<Option<String>>("EMPTY"),
        Some(Some(String::new()))
    );
    assert_eq!(reader.required::<Option<String>>("MISSING"), Some(None));
    assert!(reader.into_problems().is_empty());
}

/// `get`, `get_or` and `get_or_throw` on a variable that is not set.
#[test]
fn get_family_on_a_missing_variable() {
    let service = ConfigService::from_vars([("A", "1")]);
    assert_eq!(service.get::<u16>("B").unwrap(), None);
    assert_eq!(service.get_or::<u16>("B", 7).unwrap(), 7);
    assert_eq!(service.get_or::<u16>("A", 7).unwrap(), 1);
    assert_eq!(
        service.get_or_throw::<u16>("B").unwrap_err().problems(),
        ["B is not set"]
    );
}

/// The group of a database in the tests of CF-8.
#[derive(Debug)]
struct Database {
    host: String,
    port: u8,
}

impl FromEnv for Database {
    /// Reads `DB_HOST` and `DB_PORT`.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let host = env.required("DB_HOST");
        let port = env.required("DB_PORT");
        Some(Self {
            host: host?,
            port: port?,
        })
    }
}

/// The settings of the tests of CF-8.
#[derive(Debug)]
struct Settings {
    token: Secret<String>,
    database: Database,
    debug: bool,
    address: SocketAddr,
}

impl FromEnv for Settings {
    /// Reads the token, the database, the debug flag and the address, in this order.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let token = env.required("TOKEN");
        let database = env.nested::<Database>();
        let debug = env.or("DEBUG", false);
        let address = env.or_text("ADDRESS", "127.0.0.1:3000");
        Some(Self {
            token: token?,
            database: database?,
            debug: debug?,
            address: address?,
        })
    }
}

/// CF-8: every problem is listed, in the order of the fields, also inside a nested struct.
#[test]
fn cf8_all_problems_come_in_the_order_of_the_fields() {
    let service = ConfigService::from_vars([
        ("DB_PORT", "300"),
        ("DEBUG", "maybe"),
        ("ADDRESS", "nowhere"),
    ]);
    let error = service.read::<Settings>().unwrap_err();
    assert_eq!(
        error.problems(),
        [
            "TOKEN is not set",
            "DB_HOST is not set",
            "DB_PORT must be a whole number from 0 to 255",
            "DEBUG must be `true` or `false`",
            "ADDRESS is not valid: invalid socket address syntax",
        ]
    );
    assert!(
        error
            .to_string()
            .starts_with("invalid configuration:\n  - TOKEN is not set\n")
    );
}

/// CF-8: defaults apply, and a complete set of variables builds the struct.
#[test]
fn cf8_a_complete_set_builds_the_struct() {
    let service = ConfigService::from_vars([("TOKEN", "t"), ("DB_HOST", "h"), ("DB_PORT", "5")]);
    let settings = service.read::<Settings>().unwrap();
    assert_eq!(settings.token.expose(), "t");
    assert_eq!(
        (settings.database.host.as_str(), settings.database.port),
        ("h", 5)
    );
    assert!(!settings.debug);
    assert_eq!(settings.address.port(), 3000);
}

/// A default text that does not fit is a problem, also when the variable is set.
#[test]
fn or_text_checks_its_default_always() {
    let service = ConfigService::from_vars([("ADDRESS", "127.0.0.1:1")]);
    let mut reader = EnvReader::new(&service);
    assert!(
        reader
            .or_text::<SocketAddr>("ADDRESS", "not an address")
            .is_some()
    );
    assert_eq!(
        reader.into_problems(),
        ["the default of ADDRESS is not valid"]
    );
    let empty = ConfigService::from_vars::<&str, &str>([]);
    let mut reader = EnvReader::new(&empty);
    assert!(
        reader
            .or_text::<SocketAddr>("ADDRESS", "not an address")
            .is_none()
    );
    assert_eq!(
        reader.into_problems(),
        ["ADDRESS is not valid: invalid socket address syntax"]
    );
}

/// A struct that returns `None` without a problem gets the text of CF-8.
#[test]
fn cf8_none_without_a_problem_names_the_type() {
    /// Always fails without saying why.
    #[derive(Debug)]
    struct Silent;

    impl FromEnv for Silent {
        /// Returns `None`.
        fn from_env(_env: &mut EnvReader<'_>) -> Option<Self> {
            None
        }
    }

    let error = ConfigService::from_vars::<&str, &str>([])
        .read::<Silent>()
        .unwrap_err();
    assert_eq!(error.problems(), ["`Silent` could not be read"]);
}

/// A struct that builds a value but noted a problem fails too.
#[test]
fn cf8_a_problem_fails_even_when_a_value_was_built() {
    /// Notes a problem and builds itself.
    #[derive(Debug)]
    struct Noisy;

    impl FromEnv for Noisy {
        /// Notes a problem and returns a value.
        fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
            env.problem("something is off");
            Some(Self)
        }
    }

    let error = ConfigService::from_vars::<&str, &str>([])
        .read::<Noisy>()
        .unwrap_err();
    assert_eq!(error.problems(), ["something is off"]);
}

/// A struct with rules, read with the probe that the derive writes (CF-9).
#[derive(Debug)]
struct Limits {
    workers: u8,
}

impl Validate for Limits {
    /// Breaks the rule when there are no workers.
    fn validate(&self) -> Vec<String> {
        if self.workers == 0 {
            vec!["workers must not be less than 1".to_owned()]
        } else {
            Vec::new()
        }
    }
}

impl FromEnv for Limits {
    /// Reads `WORKERS`, then validates as the derive does.
    #[allow(clippy::needless_borrow)] // the probe is called through a reference, as the derive writes it
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let workers = env.required("WORKERS");
        let limits = Self { workers: workers? };
        (&ValidateProbe(&limits)).__pravel_validate(env);
        Some(limits)
    }
}

/// CF-9: the messages of the rules of a struct are problems of the settings.
#[test]
fn cf9_rules_of_a_struct_are_problems() {
    let error = ConfigService::from_vars([("WORKERS", "0")])
        .read::<Limits>()
        .unwrap_err();
    assert_eq!(error.problems(), ["workers must not be less than 1"]);
    assert_eq!(
        ConfigService::from_vars([("WORKERS", "2")])
            .read::<Limits>()
            .unwrap()
            .workers,
        2
    );
}

/// CF-9: a struct without rules is not checked by the probe.
#[test]
fn cf9_a_struct_without_rules_is_skipped() {
    let service = ConfigService::from_vars::<&str, &str>([]);
    let mut reader = EnvReader::new(&service);
    (&ValidateProbe(&Database {
        host: String::new(),
        port: 0,
    }))
        .__pravel_validate(&mut reader);
    assert!(reader.into_problems().is_empty());
}

/// The settings of the tests of CF-10: a secret in every kind of field. No test builds it.
#[derive(Debug)]
#[allow(dead_code)]
struct Kinds {
    plain: Secret<String>,
    number: Secret<u16>,
    list: Secret<Vec<u16>>,
    optional: Option<Secret<u16>>,
    address: Secret<SocketAddr>,
    strict: Secret<Strict>,
    open: Strict,
}

/// A type whose own error text has the value in it, or does not, depending on the value. The text `abc` is
/// rejected with a message that does not contain it.
#[derive(Debug)]
struct Strict;

impl<'de> Deserialize<'de> for Strict {
    /// Fails with a text that contains the value, and with one that does not for the text `abc`.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text == "abc" {
            Err(serde::de::Error::custom("too short"))
        } else {
            Err(serde::de::Error::custom(format!("{text} is rejected")))
        }
    }
}

impl FromEnv for Kinds {
    /// Reads one variable for each kind.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let plain = env.required("PLAIN");
        let number = env.required("NUMBER");
        let list = env.required("LIST");
        let optional = env.required("OPTIONAL");
        let address = env.required("ADDRESS");
        let strict = env.required("STRICT");
        let open = env.required("OPEN");
        Some(Self {
            plain: plain?,
            number: number?,
            list: list?,
            optional: optional?,
            address: address?,
            strict: strict?,
            open: open?,
        })
    }
}

/// CF-10: a marker as the value of every kind of field appears in no problem and no `Debug`.
#[test]
fn cf10_no_error_contains_a_value() {
    let service = ConfigService::from_vars([
        ("PLAIN", MARKER),
        ("NUMBER", MARKER),
        ("LIST", MARKER),
        ("OPTIONAL", MARKER),
        ("ADDRESS", MARKER),
        ("STRICT", MARKER),
        ("OPEN", MARKER),
    ]);
    let error = service.read::<Kinds>().unwrap_err();
    let shown = format!("{error} {error:?}");
    assert!(!shown.contains(MARKER), "{shown}");
    assert!(!format!("{service:?}").contains(MARKER));
    assert_eq!(error.problems().len(), 6, "{error}");
    // The text of a secret type is never shown, the text of another type only when it has no value in it.
    assert!(error.problems().contains(&"STRICT is not valid".to_owned()));
    assert!(error.problems().contains(&"OPEN is not valid".to_owned()));
    assert!(
        error
            .problems()
            .contains(&"ADDRESS is not valid".to_owned())
    );
}

/// CF-10: the text of a type without the value in it is shown, unless the field is a secret.
#[test]
fn cf10_custom_text_without_the_value_is_shown_unless_secret() {
    assert_eq!(
        problem_of::<Strict>("OPEN", "abc").as_deref(),
        Some("OPEN is not valid: too short")
    );
    assert_eq!(
        problem_of::<Secret<Strict>>("KEY", "abc").as_deref(),
        Some("KEY is not valid")
    );
}

/// A valid secret is read, and `Debug` of its struct hides it.
#[test]
fn a_secret_is_read_and_hidden() {
    let service = ConfigService::from_vars([("TOKEN", MARKER), ("DB_HOST", "h"), ("DB_PORT", "1")]);
    let settings = service.read::<Settings>().unwrap();
    assert_eq!(settings.token.expose(), MARKER);
    assert!(!format!("{settings:?}").contains(MARKER));
}

/// The first of the structs of the checks of CF-11.
struct First;

impl FromEnv for First {
    /// Reads a variable that no test sets.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        env.required::<String>("PRAVEL_CFG_TEST_FIRST")?;
        Some(Self)
    }
}

/// The second of the structs of the checks of CF-11.
struct Second;

impl FromEnv for Second {
    /// Reads a variable that no test sets.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        env.required::<String>("PRAVEL_CFG_TEST_SECOND")?;
        Some(Self)
    }
}

/// CF-11: `check::<A>().check::<B>()` lists the problems of both.
#[test]
fn cf11_checks_list_every_problem() {
    let options = ConfigModuleOptions::new()
        .check::<First>()
        .check::<Second>();
    let service = ConfigService::from_vars::<&str, &str>([]);
    let error: ConfigError = options.run_checks(&service).unwrap_err();
    assert_eq!(
        error.problems(),
        [
            "PRAVEL_CFG_TEST_FIRST is not set",
            "PRAVEL_CFG_TEST_SECOND is not set"
        ]
    );
}

/// The options of a module that reads a file with a syntax error, and checks `First` and `Second`.
struct BrokenFile;

impl ModuleOptions for BrokenFile {
    type Options = ConfigModuleOptions;
    type Imports = ();

    /// Points at a file that cannot be parsed, and adds both checks. The file holds [`MARKER`] as its value.
    async fn create((): ()) -> Result<ConfigModuleOptions> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/broken.env");
        Ok(ConfigModuleOptions::new()
            .env_file_path([path])
            .check::<First>()
            .check::<Second>())
    }
}

/// A root module that imports the settings with the options of `BrokenFile`.
struct BrokenRoot {
    #[allow(dead_code)]
    config: Arc<ConfigModule<BrokenFile>>,
}

impl Module for BrokenRoot {
    type Imports = (Arc<ConfigModule<BrokenFile>>,);

    /// Keeps the settings module.
    async fn create((config,): Self::Imports) -> Result<Self> {
        Ok(Self { config })
    }
}

/// CF-2: a file with a syntax error stops `Factory::create`, and the error names the module.
#[tokio::test]
async fn cf2_a_broken_file_stops_the_application() {
    let error = Factory::create::<BrokenRoot>().await.err().unwrap();
    let shown = error.to_string();
    assert!(
        shown.contains(
            "module `ConfigModule<BrokenFile>` could not be created: invalid configuration:\n  - "
        ),
        "{shown}"
    );
    assert!(shown.contains("syntax error at line 1"), "{shown}");
    assert!(!shown.contains(MARKER), "{shown}");
    assert!(!format!("{error:?}").contains(MARKER), "{error:?}");
}

/// CF-11: overrides of `ConfigService` read no file, and the checks do not run either.
#[tokio::test]
async fn cf11_an_override_of_the_service_reads_no_file() {
    let module = Test::create_testing_module::<BrokenRoot>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(ConfigService::from_vars([("A", "1")])))
        .compile()
        .await
        .unwrap();
    assert_eq!(
        module
            .get::<ConfigService>()
            .unwrap()
            .get_or_throw::<u8>("A")
            .unwrap(),
        1
    );
}

/// The settings that `ConfigFeature` reads in the tests of the modules.
#[derive(Debug)]
struct AppConfig {
    secret: Secret<String>,
    port: u16,
}

impl FromEnv for AppConfig {
    /// Reads `PRAVEL_CFG_TEST_SECRET` and `PRAVEL_CFG_TEST_PORT`, which defaults to 3000.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let secret = env.required("PRAVEL_CFG_TEST_SECRET");
        let port = env.or("PRAVEL_CFG_TEST_PORT", 3000);
        Some(Self {
            secret: secret?,
            port: port?,
        })
    }
}

/// Imports the settings without type arguments: `ConfigModule` has a default.
#[module(imports = [ConfigModule])]
struct LeftModule;

/// Imports the same settings module as `LeftModule`.
#[module(imports = [ConfigModule])]
struct RightModule;

/// Imports both, and the typed settings.
#[module(imports = [LeftModule, RightModule, ConfigFeature<AppConfig>], exports = [AppConfig])]
struct AppModule;

/// `imports = [ConfigModule]` compiles in `#[module]`, and two modules that import it share one instance.
#[tokio::test]
async fn a_module_without_arguments_is_shared_by_its_importers() {
    let module = Test::create_testing_module::<AppModule>()
        .override_provider::<AppConfig>()
        .use_value(Arc::new(AppConfig {
            secret: Secret::new("x".to_owned()),
            port: 1,
        }))
        .compile()
        .await
        .unwrap();
    assert!(module.get::<ConfigService>().is_ok());
}

/// Keeps the service that its import gave it.
struct Holder<const N: u8> {
    service: Arc<ConfigService>,
}

impl<const N: u8> Module for Holder<N> {
    type Imports = (Arc<ConfigModule>,);

    /// Takes the service of the settings module.
    async fn create((config,): Self::Imports) -> Result<Self> {
        Ok(Self {
            service: config.get::<ConfigService>(),
        })
    }
}

/// Imports two modules that both import the settings.
struct Both;

impl Module for Both {
    type Imports = (Arc<Holder<1>>, Arc<Holder<2>>);

    /// Fails when the two got different services.
    async fn create((first, second): Self::Imports) -> Result<Self> {
        if Arc::ptr_eq(&first.service, &second.service) {
            Ok(Self)
        } else {
            Err(std::io::Error::other("two services").into())
        }
    }
}

/// Two modules that import `ConfigModule` share one instance.
#[tokio::test]
async fn two_importers_share_one_service() {
    let compiled = Test::create_testing_module::<Both>().compile().await;
    assert!(compiled.is_ok(), "{:?}", compiled.err());
}

/// `ConfigFeature` provides the struct, read from the settings that `ConfigService` holds.
#[tokio::test]
async fn config_feature_provides_the_struct() {
    let module = Test::create_testing_module::<AppModule>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(ConfigService::from_vars([(
            "PRAVEL_CFG_TEST_SECRET",
            MARKER,
        )])))
        .compile()
        .await
        .unwrap();
    let config = module.get::<AppConfig>().unwrap();
    assert_eq!(config.port, 3000);
    assert_eq!(config.secret.expose(), MARKER);
}

/// A root that imports the typed settings with the default options.
struct FeatureRoot {
    #[allow(dead_code)]
    feature: Arc<ConfigFeature<AppConfig>>,
}

impl Module for FeatureRoot {
    type Imports = (Arc<ConfigFeature<AppConfig>>,);

    /// Keeps the feature.
    async fn create((feature,): Self::Imports) -> Result<Self> {
        Ok(Self { feature })
    }
}

/// A start with a missing variable fails with the text of 1.6, and without a value.
#[tokio::test]
async fn config_feature_fails_with_every_problem() {
    let error = Test::create_testing_module::<FeatureRoot>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(ConfigService::from_vars([(
            "PRAVEL_CFG_TEST_PORT",
            MARKER,
        )])))
        .compile()
        .await
        .err()
        .unwrap();
    let shown = error.to_string();
    // Whether the name of the type shows the default argument `DefaultConfig` is up to the compiler.
    assert!(
        shown.starts_with("module `ConfigFeature<AppConfig"),
        "{shown}"
    );
    assert!(
        shown.ends_with(
            ">` could not be created: invalid configuration:\n  - PRAVEL_CFG_TEST_SECRET is not set\n  - \
             PRAVEL_CFG_TEST_PORT must be a whole number from 0 to 65535"
        ),
        "{shown}"
    );
    assert!(!shown.contains(MARKER), "{shown}");
    assert!(!format!("{error:?}").contains(MARKER), "{error:?}");
}

/// CF-11: overrides of both providers read no file, even when the options point at a broken one.
#[tokio::test]
async fn cf11_overrides_of_both_providers_read_nothing() {
    /// Imports the typed settings with the options of `BrokenFile`.
    struct Root {
        #[allow(dead_code)]
        feature: Arc<ConfigFeature<AppConfig, BrokenFile>>,
    }

    impl Module for Root {
        type Imports = (Arc<ConfigFeature<AppConfig, BrokenFile>>,);

        /// Keeps the feature.
        async fn create((feature,): Self::Imports) -> Result<Self> {
            Ok(Self { feature })
        }
    }

    let module = Test::create_testing_module::<Root>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(ConfigService::from_vars::<&str, &str>([])))
        .override_provider::<AppConfig>()
        .use_value(Arc::new(AppConfig {
            secret: Secret::new("y".to_owned()),
            port: 2,
        }))
        .compile()
        .await
        .unwrap();
    assert_eq!(module.get::<AppConfig>().unwrap().port, 2);
}
