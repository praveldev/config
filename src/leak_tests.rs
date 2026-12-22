//! CF-10 and CF-12: a value of a secret appears in no error, `Debug` or log, whichever way the settings are read.

// Clippy allows `unwrap` in test functions only, not in the helpers they share.
#![allow(clippy::unwrap_used)]

use std::{
    cell::RefCell,
    error::Error,
    fmt::{self, Write as _},
    fs,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Once},
};

use pravel::{Exception, StatusCode, controller};
use pravel_testing::{Test, request};
use serde::Deserialize;
use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span,
};

use crate::{
    ConfigFeature, ConfigModule, ConfigModuleOptions, ConfigService, EnvReader, FromEnv, Secret,
};

/// A text that stands for a secret value. Its capitals, quote and backslash show whether a message that changes
/// the case of a value or writes it with `{:?}` gets through.
const MARKER: &str = "S3cr3t\"Marker\\9f2a";

/// The part of [`MARKER`] that no form of writing changes, searched in any case.
const CORE: &str = "s3cr3t";

thread_local! {
    /// The events of the current thread, while a test captures them.
    static LOG: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The global subscriber: writes every event to the log of its thread, when the thread captures.
struct Capture;

impl Subscriber for Capture {
    /// Accepts every event.
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    /// Gives every span the same id: spans are not looked at.
    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    /// Ignores recorded values of spans.
    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    /// Ignores the relations between spans.
    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    /// Appends the event to the log of the thread.
    fn event(&self, event: &Event<'_>) {
        LOG.with_borrow_mut(|log| {
            if let Some(log) = log {
                let _ = write!(log, "\n{}", event.metadata().level());
                event.record(&mut Fields(log));
            }
        });
    }

    /// Ignores entering a span.
    fn enter(&self, _span: &span::Id) {}

    /// Ignores leaving a span.
    fn exit(&self, _span: &span::Id) {}
}

/// Writes the fields of an event.
struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    /// Appends one field as `name=value`.
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

/// Starts capturing the log of this thread. The subscriber is installed once for the process, because `tracing`
/// caches whether a call site is enabled.
fn capture() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        tracing::subscriber::set_global_default(Capture).unwrap();
    });
    LOG.set(Some(String::new()));
}

/// Returns what this thread logged since [`capture`].
fn logged() -> String {
    LOG.with_borrow(|log| log.clone().unwrap_or_default())
}

/// Fails when `text` shows the marker in any form.
#[track_caller]
fn assert_hidden(text: &str) {
    assert!(
        !text.to_lowercase().contains(CORE),
        "a value is shown: {text}"
    );
}

/// Checks an error as it is, with its sources, and as the exception a request would turn it into.
#[track_caller]
fn assert_error_hides<E: Error + Send + Sync + 'static>(error: E) {
    assert_hidden(&format!("{error} {error:?} {error:#?}"));
    let mut source = error.source();
    while let Some(cause) = source {
        assert_hidden(&format!("{cause} {cause:?}"));
        source = cause.source();
    }
    let exception = Exception::from(error);
    assert_hidden(&format!("{exception} {exception:?}"));
}

/// A type whose errors quote the value in another form, chosen by the constant.
struct Echo<const FORM: u8>;

impl<'de, const FORM: u8> Deserialize<'de> for Echo<FORM> {
    /// Always fails, with the value in the text.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Err(serde::de::Error::custom(match FORM {
            0 => format!("bad value {text}"),
            1 => format!("bad value {text:?}"),
            2 => format!("bad value {}", text.to_uppercase()),
            _ => format!("unknown field {}", text.trim()),
        }))
    }
}

/// A unit enum.
#[derive(Debug, Deserialize)]
enum Level {
    Low,
}

/// Reads the variable `KEY` with the marker as `T`, in every way of `ConfigService`, and checks each error.
fn every_getter_hides<T: serde::de::DeserializeOwned>() {
    for value in [
        MARKER.to_owned(),
        format!("  {MARKER}  "),
        format!("1,{MARKER}"),
    ] {
        let service = ConfigService::from_vars([("KEY", value)]);
        assert_error_hides(service.get::<T>("KEY").err().unwrap());
        assert_error_hides(service.get_or_throw::<T>("KEY").err().unwrap());
        let mut reader = EnvReader::new(&service);
        assert!(reader.required::<T>("KEY").is_none());
        for problem in reader.into_problems() {
            assert_hidden(&problem);
        }
    }
}

/// CF-10: no way of reading a value that does not fit shows it, whatever the type.
#[test]
fn cf10_every_type_and_getter_hides_the_value() {
    capture();
    every_getter_hides::<bool>();
    every_getter_hides::<u8>();
    every_getter_hides::<i128>();
    every_getter_hides::<f64>();
    every_getter_hides::<char>();
    every_getter_hides::<()>();
    every_getter_hides::<SocketAddr>();
    every_getter_hides::<Level>();
    every_getter_hides::<Vec<u8>>();
    every_getter_hides::<(u8, u8, u8)>();
    every_getter_hides::<std::collections::HashMap<String, u8>>();
    every_getter_hides::<Echo<0>>();
    every_getter_hides::<Echo<1>>();
    every_getter_hides::<Echo<2>>();
    every_getter_hides::<Echo<3>>();
    every_getter_hides::<Secret<Echo<0>>>();
    every_getter_hides::<Secret<u8>>();
    every_getter_hides::<Option<Secret<Level>>>();
    every_getter_hides::<Vec<Secret<Echo<0>>>>();
    assert_hidden(&logged());
}

/// CF-10: `or` and `or_text` hide a value that does not fit, and a default does not change that.
#[test]
fn cf10_defaults_hide_the_value() {
    let service = ConfigService::from_vars([("KEY", MARKER)]);
    assert_error_hides(service.get_or::<u8>("KEY", 1).unwrap_err());
    let mut reader = EnvReader::new(&service);
    assert!(reader.or::<u8>("KEY", 1).is_none());
    assert!(reader.or_text::<u8>("KEY", "1").is_none());
    assert!(reader.or_text::<Secret<u8>>("KEY", MARKER).is_none());
    let problems = reader.into_problems();
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert_hidden(&problems.join("\n"));
}

/// CF-10: a value of the process that is not Unicode is not shown.
#[cfg(unix)]
#[test]
fn cf10_a_value_that_is_not_unicode_is_not_shown() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let mut bytes = MARKER.as_bytes().to_vec();
    bytes.push(0xff);
    let env = [(OsString::from("KEY"), OsString::from_vec(bytes))];
    let options = ConfigModuleOptions::new().ignore_env_file(true);
    let service = ConfigService::load_with(&options, env).unwrap();
    assert_hidden(&format!("{service:?}"));
    assert_error_hides(service.get::<Secret<String>>("KEY").unwrap_err());
    let mut reader = EnvReader::new(&service);
    assert!(reader.required::<Secret<String>>("KEY").is_none());
    assert_hidden(&reader.into_problems().join("\n"));
}

/// Writes a file of its own, loads it, and removes it.
fn load_file(label: &str, content: &[u8]) -> Result<ConfigService, crate::ConfigError> {
    let path = std::env::temp_dir().join(format!(
        "pravel-config-leak-{}-{label}.env",
        std::process::id()
    ));
    fs::write(&path, content).unwrap();
    let options = ConfigModuleOptions::new().env_file_path([path.clone()]);
    let loaded = ConfigService::load_with(&options, Vec::new());
    fs::remove_file(path).unwrap();
    loaded
}

/// CF-2, CF-10: no kind of broken file shows a part of its content.
#[test]
fn cf10_a_broken_file_shows_no_content() {
    capture();
    let mut not_unicode = format!("KEY={MARKER}").into_bytes();
    not_unicode.push(0xff);
    let cases: [(&str, Vec<u8>); 4] = [
        ("quote", format!("KEY=\"{MARKER}\nB=2\n").into_bytes()),
        ("single", format!("KEY='{MARKER}\n").into_bytes()),
        ("words", format!("A {MARKER}\n").into_bytes()),
        ("bytes", not_unicode),
    ];
    for (label, content) in cases {
        assert_error_hides(load_file(label, &content).unwrap_err());
    }
    assert_hidden(&logged());
}

/// CF-2: a missing file leaves a `debug` line that names it.
#[test]
fn cf2_a_missing_file_is_logged_at_debug() {
    capture();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/not-there.env");
    let options = ConfigModuleOptions::new().env_file_path([path]);
    ConfigService::load_with(&options, Vec::new()).unwrap();
    let log = logged();
    assert!(log.contains("DEBUG"), "{log}");
    assert!(log.contains("not-there.env"), "{log}");
}

/// Settings with secrets that the marker does not fit.
struct Wrong;

impl FromEnv for Wrong {
    /// Reads secrets of types that reject the marker.
    fn from_env(env: &mut EnvReader<'_>) -> Option<Self> {
        let number = env.required::<Secret<u16>>("KEY");
        let echo = env.required::<Secret<Echo<0>>>("KEY");
        let open = env.required::<Echo<1>>("KEY");
        number.zip(echo).zip(open).map(|_| Self)
    }
}

/// The options that read nothing from files and check [`Wrong`].
struct Checked;

impl pravel::ModuleOptions for Checked {
    type Options = ConfigModuleOptions;
    type Imports = ();

    /// Adds the check.
    async fn create((): ()) -> pravel::Result<ConfigModuleOptions> {
        Ok(ConfigModuleOptions::new().check::<Wrong>())
    }
}

/// Imports the typed settings that fail.
#[pravel::module(imports = [ConfigFeature<Wrong>])]
struct FeatureRoot;

/// Compiles the application with the marker as the value of `KEY` and checks what a failed start shows.
#[tokio::test]
async fn cf10_a_failed_start_shows_no_value() {
    capture();
    let error = Test::create_testing_module::<FeatureRoot>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(ConfigService::from_vars([("KEY", MARKER)])))
        .compile()
        .await
        .err()
        .unwrap();
    assert!(
        error.to_string().contains("KEY must be a whole number"),
        "{error}"
    );
    assert_error_hides(error);
    assert_hidden(&logged());
}

/// CF-10: the checks of `ConfigModule` show no value either.
#[test]
fn cf10_checks_show_no_value() {
    capture();
    let service = ConfigService::from_vars([("KEY", MARKER)]);
    let options = ConfigModuleOptions::new().check::<Wrong>().check::<Wrong>();
    let error = options.run_checks(&service).unwrap_err();
    assert_eq!(error.problems().len(), 6, "{error}");
    assert_error_hides(error);
    assert_hidden(&format!("{options:?}"));
    assert_hidden(&logged());
}

/// The options with checks are accepted by the module.
#[pravel::module(imports = [ConfigModule<Checked>])]
struct CheckedRoot;

/// CF-10: a check of `ConfigModule` that fails stops the start and names the variable.
#[tokio::test]
async fn a_failed_check_stops_the_start() {
    let error = Test::create_testing_module::<CheckedRoot>()
        .compile()
        .await
        .err()
        .unwrap();
    assert!(error.to_string().contains("KEY"), "{error}");
}

/// Reads a setting while it answers a request.
#[controller("probe")]
impl Probe {
    fn constructor(config: ConfigService);

    /// Fails, because the value is not a number.
    #[get("/")]
    async fn read() -> pravel::Result<String> {
        let port = self.config.get_or_throw::<Secret<u16>>("KEY")?;
        Ok(port.expose().to_string())
    }
}

/// The application of the request test.
#[pravel::module(imports = [ConfigModule], controllers = [Probe])]
struct ProbeModule;

/// CF-12: a `ConfigError` in a request answers 500 "Internal server error", and only the log gets the text.
#[tokio::test]
async fn cf12_a_request_gets_500_and_the_log_gets_the_text() {
    let mut app = Test::create_testing_module::<ProbeModule>()
        .override_provider::<ConfigService>()
        .use_value(Arc::new(ConfigService::from_vars([("KEY", MARKER)])))
        .compile()
        .await
        .unwrap()
        .create_application();
    app.init().await.unwrap();
    capture();
    let response = request(&app).get("/probe").send().await.unwrap();
    assert_eq!(response.status, StatusCode::INTERNAL_SERVER_ERROR);
    let body = response.text();
    assert!(body.contains("Internal server error"), "{body}");
    assert!(!body.contains("KEY"), "{body}");
    assert_hidden(&body);
    let log = logged();
    assert!(log.contains("KEY must be a whole number"), "{log}");
    assert_hidden(&log);
}
