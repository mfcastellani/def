//! `def parse`: turns a curl or wget command into a DefLang script.
//!
//! The script must send the request the command would have sent. An option
//! that changes the request and has no DefLang equivalent is therefore an
//! error, or at least a note to the user; only options about output, progress
//! and the like are dropped silently.

use std::fs;
use std::path::Path;

use crate::interpreter::snapshot_name;

/// The request a command describes.
#[derive(Debug, Default, PartialEq)]
struct Request {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    timeout_ms: Option<u64>,
    retries: Option<u64>,
    /// Fixed wait between retries; curl's default is exponential from 1s.
    retry_delay_ms: Option<u64>,
}

/// A script ready to be written, with the file that holds its request body.
#[derive(Debug)]
pub struct Generated {
    pub script: String,
    /// Extension and content.
    pub body: Option<(&'static str, String)>,
}

#[derive(Debug)]
pub struct Parsed {
    program: String,
    request: Request,
    /// What the script does differently from the command.
    pub notes: Vec<String>,
}

type Result<T> = std::result::Result<T, String>;

/// Parses a command given as shell words, or as a single string with all of it.
pub fn parse(words: &[String]) -> Result<Parsed> {
    let mut notes = Vec::new();
    let split;
    let words = match words {
        [command] if command.contains(char::is_whitespace) => {
            split = split_words(command, &mut notes)?;
            &split[..]
        }
        words => words,
    };
    let Some((program, args)) = words.split_first() else {
        return Err("expected a curl or wget command".to_string());
    };
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).trim_end_matches(".exe");
    let mut request = match name {
        "curl" => parse_curl(args, &mut notes)?,
        "wget" => parse_wget(args, &mut notes)?,
        _ => return Err(format!("expected a curl or wget command, got '{program}'")),
    };
    finish(&mut request, &mut notes)?;
    Ok(Parsed { program: name.to_string(), request, notes })
}

// ── reading options ───────────────────────────────────────────────────────────

/// What an option does with the word after it, and with the request.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Has a value / has none, and the caller acts on it.
    Value,
    Flag,
    /// About output, progress or connection details: dropped.
    IgnoredValue,
    IgnoredFlag,
    /// Dropped with a note, since it can change the outcome.
    NotedValue,
    NotedFlag,
    Unsupported,
}

struct Options {
    program: &'static str,
    /// Names separated by spaces, by kind.
    long: &'static [(Kind, &'static str)],
    /// Short options and the long name each stands for.
    short: &'static [(char, &'static str)],
}

impl Options {
    fn kind(&self, long: &str) -> Option<Kind> {
        self.long
            .iter()
            .find(|(_, names)| names.split_whitespace().any(|name| name == long))
            .map(|(kind, _)| *kind)
    }

    /// Calls `on_option(name, value)` for the options the caller acts on and
    /// `on_url` for each other word.
    fn read(
        &self,
        args: &[String],
        notes: &mut Vec<String>,
        mut on_option: impl FnMut(&str, String, &mut Vec<String>) -> Result<()>,
        mut on_url: impl FnMut(String) -> Result<()>,
    ) -> Result<()> {
        let mut args = args.iter();
        let mut only_urls = false;
        while let Some(arg) = args.next() {
            if only_urls || arg == "-" || !arg.starts_with('-') {
                on_url(arg.clone())?;
                continue;
            }
            if arg == "--" {
                only_urls = true;
                continue;
            }
            if let Some(long) = arg.strip_prefix("--") {
                let (name, attached) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value.to_string())),
                    None => (long, None),
                };
                self.apply(&format!("--{name}"), name, attached, &mut args, notes, &mut on_option)?;
                continue;
            }
            // Short options may be joined (-sSL), the last one with its value (-XPOST).
            let mut rest = &arg[1..];
            while let Some(letter) = rest.chars().next() {
                rest = &rest[letter.len_utf8()..];
                // wget's -nv, -nc, -nd... are two-letter options.
                if self.program == "wget" && letter == 'n' {
                    rest = rest.get(1..).unwrap_or("");
                    continue;
                }
                let shown = format!("-{letter}");
                let Some((_, name)) = self.short.iter().find(|(short, _)| *short == letter) else {
                    return Err(self.unknown(&shown));
                };
                let takes_value = matches!(
                    self.kind(name),
                    Some(Kind::Value | Kind::IgnoredValue | Kind::NotedValue)
                );
                let attached = (takes_value && !rest.is_empty()).then(|| std::mem::take(&mut rest).to_string());
                self.apply(&shown, name, attached, &mut args, notes, &mut on_option)?;
            }
        }
        Ok(())
    }

    fn unknown(&self, shown: &str) -> String {
        format!("{} option {shown} is not known to def parse; remove it and try again", self.program)
    }

    fn apply<'a>(
        &self,
        shown: &str,
        name: &str,
        attached: Option<String>,
        args: &mut impl Iterator<Item = &'a String>,
        notes: &mut Vec<String>,
        on_option: &mut impl FnMut(&str, String, &mut Vec<String>) -> Result<()>,
    ) -> Result<()> {
        let kind = self.kind(name).ok_or_else(|| self.unknown(shown))?;
        let value = match kind {
            Kind::Value | Kind::IgnoredValue | Kind::NotedValue => attached
                .or_else(|| args.next().cloned())
                .ok_or_else(|| format!("{} option {shown} needs a value", self.program))?,
            _ => String::new(),
        };
        match kind {
            Kind::Value | Kind::Flag => on_option(name, value, notes),
            Kind::IgnoredValue | Kind::IgnoredFlag => Ok(()),
            Kind::NotedValue | Kind::NotedFlag => {
                notes.push(if matches!(name, "insecure" | "no-check-certificate") {
                    format!("{shown} was left out: DefLang always verifies certificates")
                } else {
                    format!("{shown} was left out: DefLang has no equivalent")
                });
                Ok(())
            }
            Kind::Unsupported => Err(format!("{} option {shown} has no DefLang equivalent", self.program)),
        }
    }
}

fn set_url(slot: &mut Option<String>, url: String) -> Result<()> {
    match slot {
        Some(first) => Err(format!("one URL per script: got '{first}' and '{url}'")),
        None => {
            *slot = Some(url);
            Ok(())
        }
    }
}

fn seconds_to_ms(option: &str, value: &str) -> Result<u64> {
    match value.parse::<f64>() {
        Ok(seconds) if seconds.is_finite() && (0.0..1e9).contains(&seconds) => {
            Ok((seconds * 1000.0).round() as u64)
        }
        _ => Err(format!("{option}: '{value}' is not a number of seconds")),
    }
}

fn count(option: &str, value: &str) -> Result<u64> {
    value.parse().map_err(|_| format!("{option}: '{value}' is not a number"))
}

fn read_file(path: &str) -> Result<String> {
    if path == "-" {
        return Err("a request body from standard input can't be read; put it in a file".to_string());
    }
    let bytes = fs::read(path).map_err(|error| format!("failed to read '{path}': {error}"))?;
    String::from_utf8(bytes).map_err(|_| format!("'{path}' is not text; DefLang request bodies are text"))
}

fn basic_auth(user_and_password: &str) -> (String, String) {
    ("Authorization".to_string(), format!("Basic {}", base64(user_and_password.as_bytes())))
}

// ── curl ──────────────────────────────────────────────────────────────────────

const CURL: Options = Options {
    program: "curl",
    long: &[
        (
            Kind::Value,
            "request header data data-ascii data-raw data-binary data-urlencode json url url-query user \
             user-agent referer cookie max-time retry retry-delay range oauth2-bearer",
        ),
        (Kind::Flag, "head get"),
        (
            Kind::IgnoredValue,
            "output output-dir write-out stderr trace trace-ascii dump-header keepalive-time",
        ),
        (
            Kind::IgnoredFlag,
            "silent show-error verbose include fail fail-with-body fail-early compressed location \
             remote-name remote-name-all remote-header-name progress-bar no-progress-meter no-buffer \
             no-keepalive globoff http1.0 http1.1 http2 http2-prior-knowledge http3 ipv4 ipv6 basic \
             tcp-nodelay path-as-is create-dirs remove-on-error tlsv1 tlsv1.0 tlsv1.1 tlsv1.2 tlsv1.3 \
             styled-output no-styled-output trace-time junk-session-cookies disable no-sessionid",
        ),
        (
            Kind::NotedValue,
            "connect-timeout proxy proxy-user noproxy cacert capath cert cert-type key key-type pass \
             resolve connect-to interface max-redirs retry-max-time limit-rate speed-limit speed-time \
             cookie-jar ciphers tls-max pinnedpubkey dns-servers doh-url socks5 socks5-hostname preproxy \
             unix-socket",
        ),
        (
            Kind::NotedFlag,
            "insecure location-trusted retry-all-errors retry-connrefused post301 post302 post303",
        ),
        (
            Kind::Unsupported,
            "form form-string upload-file config digest ntlm negotiate anyauth aws-sigv4 next netrc",
        ),
    ],
    short: &[
        ('X', "request"), ('H', "header"), ('d', "data"), ('u', "user"), ('A', "user-agent"),
        ('e', "referer"), ('b', "cookie"), ('m', "max-time"), ('r', "range"), ('I', "head"),
        ('G', "get"), ('o', "output"), ('w', "write-out"), ('D', "dump-header"), ('s', "silent"),
        ('S', "show-error"), ('v', "verbose"), ('i', "include"), ('f', "fail"), ('L', "location"),
        ('O', "remote-name"), ('J', "remote-header-name"), ('#', "progress-bar"), ('N', "no-buffer"),
        ('g', "globoff"), ('0', "http1.0"), ('4', "ipv4"), ('6', "ipv6"), ('1', "tlsv1"),
        ('j', "junk-session-cookies"), ('q', "disable"), ('x', "proxy"), ('U', "proxy-user"),
        ('E', "cert"), ('c', "cookie-jar"), ('Y', "speed-limit"), ('y', "speed-time"),
        ('k', "insecure"), ('F', "form"), ('T', "upload-file"), ('K', "config"), (':', "next"),
        ('n', "netrc"),
    ],
};

fn parse_curl(args: &[String], notes: &mut Vec<String>) -> Result<Request> {
    let mut request = Request::default();
    let mut url = None;
    let mut url_from_option = None;
    let mut method = None;
    let (mut head, mut get) = (false, false);
    let mut data: Option<String> = None;
    let mut json = false;
    let mut query = Vec::new();
    // Set by options of their own; a -H for the same header wins.
    let mut implied = Vec::new();

    CURL.read(
        args,
        notes,
        |name, value, notes| {
            let mut add_data = |piece: String, separator: &str| match &mut data {
                Some(data) => {
                    data.push_str(separator);
                    data.push_str(&piece);
                }
                None => data = Some(piece),
            };
            match name {
                "request" => method = Some(value),
                "head" => head = true,
                "get" => get = true,
                "url" => set_url(&mut url_from_option, value)?,
                "header" => add_header(&mut request.headers, &value)?,
                // From a file, -d drops line breaks; --data-binary doesn't.
                "data" | "data-ascii" => add_data(
                    match value.strip_prefix('@') {
                        Some(file) => read_file(file)?.replace(['\r', '\n', '\0'], ""),
                        None => value,
                    },
                    "&",
                ),
                "data-raw" => add_data(value, "&"),
                "data-binary" => add_data(
                    match value.strip_prefix('@') {
                        Some(file) => read_file(file)?,
                        None => value,
                    },
                    "&",
                ),
                "data-urlencode" => add_data(encode_data(&value)?, "&"),
                "json" => {
                    json = true;
                    add_data(
                        match value.strip_prefix('@') {
                            Some(file) => read_file(file)?,
                            None => value,
                        },
                        "",
                    );
                }
                "url-query" => query.push(match value.strip_prefix('+') {
                    Some(raw) => raw.to_string(),
                    None => encode_data(&value)?,
                }),
                "user" if value.contains(':') => implied.push(basic_auth(&value)),
                "user" => return Err(format!("-u {value}: curl would ask for the password; write it as {value}:PASSWORD")),
                "oauth2-bearer" => implied.push(("Authorization".into(), format!("Bearer {value}"))),
                "user-agent" => implied.push(("User-Agent".into(), value)),
                "referer" => implied.push(("Referer".into(), value.trim_end_matches(";auto").to_string())),
                "range" => implied.push(("Range".into(), format!("bytes={value}"))),
                "cookie" if value.contains('=') => implied.push(("Cookie".into(), value)),
                "cookie" if value.is_empty() => {}
                "cookie" => notes.push(format!("-b {value} was left out: DefLang can't read cookie files")),
                "max-time" => request.timeout_ms = Some(seconds_to_ms("--max-time", &value)?),
                "retry" => request.retries = Some(count("--retry", &value)?),
                "retry-delay" => request.retry_delay_ms = Some(seconds_to_ms("--retry-delay", &value)?),
                _ => unreachable!("curl option {name} is declared but not handled"),
            }
            Ok(())
        },
        |word| set_url(&mut url, word),
    )?;

    let url = match (url, url_from_option) {
        (Some(first), Some(second)) => return Err(format!("one URL per script: got '{first}' and '{second}'")),
        (url, from_option) => url.or(from_option).ok_or("the curl command has no URL")?,
    };
    if get {
        query.extend(data.take());
    }
    request.url = with_query(url, &query);
    if data.is_some() {
        let content_type = if json { "application/json" } else { "application/x-www-form-urlencoded" };
        implied.push(("Content-Type".into(), content_type.into()));
        if json {
            implied.push(("Accept".into(), "application/json".into()));
        }
    }
    add_implied(&mut request.headers, implied);
    request.method = method.unwrap_or_else(|| {
        let method = if head { "HEAD" } else if data.is_some() { "POST" } else { "GET" };
        method.to_string()
    });
    request.body = data;
    Ok(request)
}

/// The value of `--data-urlencode`: `text`, `=text`, `name=text`, `@file` or
/// `name@file`, where only the text or file content is encoded.
fn encode_data(value: &str) -> Result<String> {
    let Some(at) = value.find(['=', '@']) else {
        return Ok(percent_encode(value));
    };
    let (name, rest) = (&value[..at], &value[at + 1..]);
    let text = if value[at..].starts_with('@') { read_file(rest)? } else { rest.to_string() };
    let encoded = percent_encode(&text);
    Ok(if name.is_empty() { encoded } else { format!("{name}={encoded}") })
}

fn with_query(url: String, query: &[String]) -> String {
    let query = query.iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join("&");
    if query.is_empty() {
        return url;
    }
    let url = url.split('#').next().unwrap_or_default().to_string();
    let separator = match url.split_once('?') {
        None => "?",
        Some((_, "")) => "",
        Some(_) => "&",
    };
    format!("{url}{separator}{query}")
}

// ── wget ──────────────────────────────────────────────────────────────────────

const WGET: Options = Options {
    program: "wget",
    long: &[
        (
            Kind::Value,
            "header post-data post-file method body-data body-file user password http-user http-password \
             user-agent referer timeout tries",
        ),
        (Kind::Flag, "spider"),
        (
            Kind::IgnoredValue,
            "output-document output-file append-output directory-prefix wait waitretry progress \
             compression save-cookies default-page secure-protocol cut-dirs local-encoding restrict-file-names",
        ),
        (
            Kind::IgnoredFlag,
            "quiet verbose no-verbose debug server-response continue timestamping no-clobber \
             no-directories no-host-directories show-progress background auth-no-challenge \
             content-disposition content-on-error trust-server-names no-cache no-cookies no-config \
             inet4-only inet6-only keep-session-cookies no-http-keep-alive no-hsts no-netrc no-dns-cache",
        ),
        (
            Kind::NotedValue,
            "load-cookies connect-timeout read-timeout dns-timeout max-redirect ca-certificate \
             ca-directory certificate private-key limit-rate quota execute bind-address retry-on-http-error",
        ),
        (Kind::NotedFlag, "no-check-certificate retry-connrefused no-proxy"),
        (Kind::Unsupported, "recursive mirror page-requisites input-file convert-links config"),
    ],
    short: &[
        ('U', "user-agent"), ('T', "timeout"), ('t', "tries"), ('O', "output-document"),
        ('o', "output-file"), ('a', "append-output"), ('P', "directory-prefix"), ('w', "wait"),
        ('q', "quiet"), ('v', "verbose"), ('d', "debug"), ('S', "server-response"), ('c', "continue"),
        ('N', "timestamping"), ('b', "background"), ('4', "inet4-only"), ('6', "inet6-only"),
        ('Q', "quota"), ('e', "execute"), ('r', "recursive"), ('m', "mirror"),
        ('p', "page-requisites"), ('i', "input-file"), ('k', "convert-links"),
    ],
};

fn parse_wget(args: &[String], notes: &mut Vec<String>) -> Result<Request> {
    let mut request = Request::default();
    let mut url = None;
    let mut method = None;
    let (mut spider, mut posts) = (false, false);
    let (mut user, mut password) = (None, None);
    let mut implied = Vec::new();

    WGET.read(
        args,
        notes,
        |name, value, notes| {
            match name {
                "header" => add_header(&mut request.headers, &value)?,
                "post-data" | "body-data" => {
                    posts |= name == "post-data";
                    request.body = Some(value);
                }
                "post-file" | "body-file" => {
                    posts |= name == "post-file";
                    request.body = Some(read_file(&value)?);
                }
                "method" => method = Some(value),
                "spider" => spider = true,
                "user" | "http-user" => user = Some(value),
                "password" | "http-password" => password = Some(value),
                "user-agent" => implied.push(("User-Agent".to_string(), value)),
                "referer" => implied.push(("Referer".to_string(), value)),
                "timeout" => {
                    // 0 turns wget's timeout off.
                    request.timeout_ms = Some(seconds_to_ms("--timeout", &value)?).filter(|ms| *ms > 0);
                }
                "tries" => match count("--tries", &value.replace("inf", "0"))? {
                    0 => notes.push("--tries: DefLang can't retry forever; no retries were set".to_string()),
                    tries => request.retries = Some(tries - 1),
                },
                _ => unreachable!("wget option {name} is declared but not handled"),
            }
            Ok(())
        },
        |word| set_url(&mut url, word),
    )?;

    request.url = url.ok_or("the wget command has no URL")?;
    if let Some(user) = user {
        implied.push(basic_auth(&format!("{user}:{}", password.unwrap_or_default())));
    }
    if request.body.is_some() {
        if !posts && method.is_none() {
            return Err("wget needs --method with --body-data and --body-file".to_string());
        }
        implied.push(("Content-Type".into(), "application/x-www-form-urlencoded".into()));
    }
    add_implied(&mut request.headers, implied);
    request.method = method.unwrap_or_else(|| {
        let method = if posts { "POST" } else if spider { "HEAD" } else { "GET" };
        method.to_string()
    });
    Ok(request)
}

// ── the request ───────────────────────────────────────────────────────────────

/// A `Name: value` argument. `Name:` asks not to send a header the program
/// would add, and `Name;` sends one with no value.
fn add_header(headers: &mut Vec<(String, String)>, text: &str) -> Result<()> {
    if text.starts_with('@') {
        return Err(format!("-H {text}: headers from a file are not supported; pass them one by one"));
    }
    let (name, value) = match text.split_once(':') {
        // HTTP/2 names like ":authority", which browsers copy.
        Some(("", _)) => return Ok(()),
        Some((name, value)) => (name.trim(), value.trim()),
        None => match text.strip_suffix(';') {
            Some(name) => {
                headers.push((name.trim().to_string(), String::new()));
                return Ok(());
            }
            None => return Err(format!("'{text}' is not a header; write it as 'Name: value'")),
        },
    };
    headers.push((name.to_string(), value.to_string()));
    Ok(())
}

fn add_implied(headers: &mut Vec<(String, String)>, implied: Vec<(String, String)>) {
    for (name, value) in implied {
        if !headers.iter().any(|(given, _)| given.eq_ignore_ascii_case(&name)) {
            headers.push((name, value));
        }
    }
}

/// Headers the HTTP client manages. Browsers copy `Accept-Encoding: br`, which
/// it can't decode.
const MANAGED_HEADERS: &[&str] = &["accept-encoding", "connection", "content-length", "transfer-encoding"];

fn finish(request: &mut Request, notes: &mut Vec<String>) -> Result<()> {
    if !request.url.contains("://") {
        request.url = format!("http://{}", request.url);
    }
    if !request.url.starts_with("http://") && !request.url.starts_with("https://") {
        return Err(format!("'{}' is not an http or https URL", request.url));
    }
    if request.method.is_empty() || !request.method.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
        return Err(format!("'{}' is not an HTTP method", request.method));
    }
    request.method.make_ascii_uppercase();

    let mut kept: Vec<(String, String)> = Vec::new();
    for (name, value) in request.headers.drain(..) {
        if value.is_empty() || MANAGED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
            continue;
        }
        if let Some(earlier) = kept.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            notes.push(format!("header {name} is given twice; DefLang sends it once, with the last value"));
            earlier.1 = value;
            continue;
        }
        kept.push((name, value));
    }
    request.headers = kept;

    // Placeholder syntax: the request would fail with an unresolved variable.
    let with_braces = request
        .headers
        .iter()
        .find(|(_, value)| value.contains("{{"))
        .map(|(name, _)| format!("header {name}"))
        .or_else(|| request.body.as_ref().filter(|body| body.contains("{{")).map(|_| "the body".to_string()));
    if let Some(place) = with_braces {
        return Err(format!("{place} contains '{{{{', which DefLang reads as a {{{{variable}}}} and can't send as text"));
    }
    if request.url.split(['/', '?']).nth(2).is_some_and(|host| host.contains('@')) {
        notes.push("the URL has a user name in it, and maybe a password: check it before sharing the script".into());
    }
    Ok(())
}

// ── the script ────────────────────────────────────────────────────────────────

impl Parsed {
    /// File name, without extension, for a script that isn't given one.
    pub fn default_name(&self) -> String {
        let url = self.request.url.split(['?', '#']).next().unwrap_or_default();
        snapshot_name(&self.request.method, url)
    }

    /// Whether the script holds a header that looks like a credential.
    pub fn has_secrets(&self) -> bool {
        self.request.headers.iter().any(|(name, _)| is_secret(name))
    }

    /// `name` is the script's file name without extension, also given to its
    /// body file and snapshot.
    pub fn generate(&self, name: &str) -> Generated {
        let request = &self.request;
        let is_form = |(name, value): &&(String, String)| {
            name.eq_ignore_ascii_case("content-type")
                && value.eq_ignore_ascii_case("application/x-www-form-urlencoded")
        };
        let form = request.headers.iter().find(is_form).and(request.body.as_deref()).and_then(form_file);

        let mut variables = String::new();
        let mut calls = vec![format!("path({})", quote(&request.url))];
        for header in &request.headers {
            if form.is_some() && is_form(&header) {
                continue; // .form_from() sets it
            }
            let (name, value) = header;
            let mut value = quote(value);
            if is_secret(name) {
                let variable = variable_name(name);
                let definition = format!("def {variable} as string({value})\n");
                if !variables.contains(&format!("def {variable} ")) {
                    variables.push_str(&definition);
                    value = variable;
                }
            }
            calls.push(format!("header({}, {value})", quote(name)));
        }
        let body = match (form, &request.body) {
            (Some(form), _) => Some(("fdef", form)),
            (None, Some(body)) => Some((body_extension(request, body), body.clone())),
            (None, None) => None,
        };
        if let Some((extension, _)) = &body {
            let method = if *extension == "fdef" { "form_from" } else { "body_from" };
            calls.push(format!("{method}({})", quote(&format!("{name}.{extension}"))));
        }
        if let Some(ms) = request.timeout_ms {
            calls.push(format!("timeout({ms})"));
        }
        if let Some(retries) = request.retries.filter(|retries| *retries > 0) {
            calls.push(format!("retries({retries})"));
            calls.push(match request.retry_delay_ms {
                Some(ms) => format!("fixed_backoff({ms})"),
                None => "exponential_backoff(1000)".to_string(),
            });
        }
        calls.push(format!("mock_with_snapshot({})", quote(&snapshot_file_name(name))));
        calls.push("do()".to_string());

        if !variables.is_empty() {
            variables.push('\n');
        }
        // HEAD responses have no body to show.
        let shown = if request.method == "HEAD" { "describe_status" } else { "body" };
        let is_name = request.method.chars().all(|c| c.is_ascii_uppercase());
        let method = if is_name { request.method.clone() } else { quote(&request.method) };
        let script = format!(
            "// Created by def parse from a {program} command.\n\
             //\n\
             // The first run calls the API and records the response under snapshots/;\n\
             // later runs replay it. To call the API again:\n\
             //   def run {name}.def --update-snapshots\n\n\
             {variables}def res as response(\n  request({method})\n    .{calls}\n)\n\n\
             print(res.{shown}())\nres.expect(ok)\n",
            program = self.program,
            calls = calls.join("\n    ."),
        );
        Generated { script, body }
    }
}

/// The snapshot a script called `name` records. Snapshot names allow fewer
/// characters than file names.
pub fn snapshot_file_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' })
        .collect();
    if name.starts_with('.') { format!("snapshot{name}") } else { name }
}

fn body_extension(request: &Request, body: &str) -> &'static str {
    let content_type = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map_or(String::new(), |(_, value)| value.to_ascii_lowercase());
    if content_type.contains("json") || serde_json::from_str::<serde_json::Value>(body).is_ok() {
        "jdef"
    } else if content_type.contains("xml") {
        "xdef"
    } else {
        "tdef"
    }
}

/// `a=1&b=x+y` as the lines of a `.fdef` file, or `None` when that format
/// can't hold it exactly.
fn form_file(body: &str) -> Option<String> {
    let mut lines = String::new();
    for pair in body.split('&') {
        let (key, value) = pair.split_once('=')?;
        let (key, value) = (form_decode(key)?, form_decode(value)?);
        let line = format!("{key}: {value}\n");
        let exact = !key.is_empty()
            && !key.contains(':')
            && key.trim() == key
            && value.trim() == value
            && !line.starts_with(['#'])
            && !line.starts_with("//")
            && !line.trim_end_matches('\n').contains(['\n', '\r'])
            && !line.contains("{{");
        if !exact {
            return None;
        }
        lines.push_str(&line);
    }
    Some(lines)
}

fn form_decode(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'+' => b' ',
            b'%' => {
                let mut digit = || (bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            byte => byte,
        });
    }
    String::from_utf8(out).ok()
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().fold(0u32, |group, byte| group << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(group >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn is_secret(header: &str) -> bool {
    let name = header.to_ascii_lowercase();
    ["auth", "cookie", "token", "key", "secret", "password"].iter().any(|word| name.contains(word))
}

/// `X-Api-Key` → `x_api_key`.
fn variable_name(header: &str) -> String {
    let name: String = header
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) { format!("_{name}") } else { name }
}

/// `text` as a DefLang string literal.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '{' if chars.peek() == Some(&'{') => out.push_str("\\{"),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

// ── shell words ───────────────────────────────────────────────────────────────

/// Splits a command the way a POSIX shell does: quotes, backslashes, line
/// continuations and `$'...'`. Stops at a pipe or redirection. Variables are
/// not expanded.
fn split_words(command: &str, notes: &mut Vec<String>) -> Result<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = command.trim().chars().peekable();
    let mut has_variable = false;
    while let Some(ch) = chars.next() {
        let next = chars.peek().copied();
        match ch {
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => word.push(ch),
                        None => return Err("the command has an unclosed '".to_string()),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('\n') => {}
                            Some(ch @ ('"' | '\\' | '$' | '`')) => word.push(ch),
                            Some(ch) => word.extend(['\\', ch]),
                            None => return Err("the command has an unclosed \"".to_string()),
                        },
                        Some(ch) => {
                            has_variable |= ch == '$' && chars.peek().is_some_and(starts_variable);
                            word.push(ch);
                        }
                        None => return Err("the command has an unclosed \"".to_string()),
                    }
                }
            }
            '$' if next == Some('\'') => {
                chars.next();
                ansi_c_string(&mut chars, word.get_or_insert_default())?;
            }
            '\\' => match chars.next() {
                Some('\n') => {}
                Some('\r') if chars.peek() == Some(&'\n') => {
                    chars.next();
                }
                Some(ch) => word.get_or_insert_default().push(ch),
                None => {}
            },
            ch if ch.is_whitespace() => words.extend(word.take()),
            '|' | ';' | '>' | '<' => {
                notes.push(format!("what follows '{ch}' in the command was left out"));
                break;
            }
            '&' if word.is_none() || next == Some('&') => {
                notes.push("what follows '&' in the command was left out".to_string());
                break;
            }
            ch => {
                has_variable |= ch == '$' && next.as_ref().is_some_and(starts_variable);
                word.get_or_insert_default().push(ch);
            }
        }
    }
    words.extend(word);
    if has_variable {
        notes.push("the command has a shell variable ($NAME), which was kept as text; replace it in the script".into());
    }
    Ok(words)
}

fn starts_variable(ch: &char) -> bool {
    ch.is_ascii_alphabetic() || matches!(ch, '_' | '{')
}

/// The inside of `$'...'`, which browsers use when copying a request as curl.
fn ansi_c_string(chars: &mut std::iter::Peekable<std::str::Chars>, out: &mut String) -> Result<()> {
    let unclosed = || "the command has an unclosed $'".to_string();
    loop {
        match chars.next().ok_or_else(unclosed)? {
            '\'' => return Ok(()),
            '\\' => match chars.next().ok_or_else(unclosed)? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                kind @ ('x' | 'u' | 'U') => {
                    let limit = match kind {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let mut code = 0;
                    for _ in 0..limit {
                        let Some(digit) = chars.peek().and_then(|c| c.to_digit(16)) else { break };
                        code = code * 16 + digit;
                        chars.next();
                    }
                    out.push(char::from_u32(code).ok_or_else(|| format!("invalid character code {code:x} in $'...'"))?);
                }
                ch @ ('\\' | '\'' | '"' | '?') => out.push(ch),
                ch => out.extend(['\\', ch]),
            },
            ch => out.push(ch),
        }
    }
}

// ── writing ───────────────────────────────────────────────────────────────────

/// Writes the script to `script` and its body next to it; returns the files
/// written. Existing files are only replaced when `force` is set.
pub fn write(generated: &Generated, script: &Path, force: bool) -> Result<Vec<String>> {
    let mut files = vec![(script.to_path_buf(), &generated.script)];
    if let Some((extension, content)) = &generated.body {
        files.push((script.with_extension(extension), content));
    }
    if !force {
        if let Some((path, _)) = files.iter().find(|(path, _)| path.symlink_metadata().is_ok()) {
            return Err(format!(
                "'{}' already exists; choose another name with -o, or replace it with --force",
                path.display()
            ));
        }
    }
    let mut written = Vec::new();
    for (path, content) in files {
        fs::write(&path, content).map_err(|error| format!("failed to write '{}': {error}", path.display()))?;
        written.push(path.display().to_string());
    }
    Ok(written)
}

#[cfg(test)]
#[path = "parse_command_tests.rs"]
mod tests;
