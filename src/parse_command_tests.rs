use super::*;
use crate::{run_script, RunOptions};

fn words(command: &str) -> Vec<String> {
    split_words(command, &mut Vec::new()).unwrap()
}

fn request(command: &str) -> Request {
    parse(&words(command)).unwrap().request
}

fn error(command: &str) -> String {
    parse(&words(command)).unwrap_err()
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

#[test]
fn curl_methods() {
    for (command, method) in [
        ("curl https://a.com", "GET"),
        ("curl -X delete https://a.com", "DELETE"),
        ("curl -XPUT -d x https://a.com", "PUT"),
        ("curl -d x https://a.com", "POST"),
        ("curl -I https://a.com", "HEAD"),
        ("curl -G -d x=1 https://a.com", "GET"),
        ("/usr/bin/curl -sSLd x https://a.com", "POST"),
        ("wget https://a.com", "GET"),
        ("wget -qO- https://a.com", "GET"),
        ("wget -nv --post-data=x https://a.com", "POST"),
        ("wget --method=PATCH --body-data x https://a.com", "PATCH"),
        ("wget --spider https://a.com", "HEAD"),
    ] {
        assert_eq!(request(command).method, method, "{command}");
    }
}

#[test]
fn curl_urls() {
    for (command, url) in [
        ("curl a.com/x", "http://a.com/x"),
        ("curl --url https://a.com -s", "https://a.com"),
        ("curl -G https://a.com/x -d a=1 --data-urlencode 'b=x y&z'", "https://a.com/x?a=1&b=x%20y%26z"),
        ("curl -G 'https://a.com/x?q=0#top' -d a=1", "https://a.com/x?q=0&a=1"),
        ("curl -- https://a.com", "https://a.com"),
    ] {
        assert_eq!(request(command).url, url, "{command}");
    }
    assert!(error("curl https://a.com https://b.com").contains("one URL"));
    assert!(error("curl -s").contains("no URL"));
    assert!(error("curl ftp://a.com/x").contains("not an http"));
}

#[test]
fn curl_headers() {
    let r = request(
        "curl https://a.com -H 'Accept: text/html' -H ':authority: a.com' -H 'accept-encoding: gzip, br' \
         -H 'X-Removed:' -A agent -e https://b.com -b 'a=1; b=2' -u ana:s3cret -r 0-99",
    );
    assert_eq!(header(&r, "Accept"), Some("text/html"));
    assert_eq!(header(&r, "User-Agent"), Some("agent"));
    assert_eq!(header(&r, "Referer"), Some("https://b.com"));
    assert_eq!(header(&r, "Cookie"), Some("a=1; b=2"));
    assert_eq!(header(&r, "Authorization"), Some("Basic YW5hOnMzY3JldA=="));
    assert_eq!(header(&r, "Range"), Some("bytes=0-99"));
    assert_eq!(r.headers.len(), 6, "{:?}", r.headers);
    let explicit = request("curl https://a.com -u a:b -H 'authorization: Bearer x'");
    assert_eq!(explicit.headers, [("authorization".to_string(), "Bearer x".to_string())]);
}

#[test]
fn curl_bodies() {
    let r = request("curl https://a.com -d a=1 -d b=2");
    assert_eq!(r.body.as_deref(), Some("a=1&b=2"));
    assert_eq!(header(&r, "Content-Type"), Some("application/x-www-form-urlencoded"));

    let r = request("curl https://a.com --json '{\"a\":' --json '1}'");
    assert_eq!(r.body.as_deref(), Some("{\"a\":1}"));
    assert_eq!(header(&r, "Content-Type"), Some("application/json"));
    assert_eq!(header(&r, "Accept"), Some("application/json"));

    assert_eq!(request("curl https://a.com --data-raw @x").body.as_deref(), Some("@x"));

    let file = std::env::temp_dir().join(format!("def-parse-body-{}", std::process::id()));
    fs::write(&file, "a\nb\n").unwrap();
    let path = file.display();
    assert_eq!(request(&format!("curl https://a.com -d @{path}")).body.as_deref(), Some("ab"));
    assert_eq!(request(&format!("curl https://a.com --data-binary @{path}")).body.as_deref(), Some("a\nb\n"));
    assert_eq!(request(&format!("curl https://a.com --data-urlencode n@{path}")).body.as_deref(), Some("n=a%0Ab%0A"));
    assert_eq!(request(&format!("wget https://a.com --post-file={path}")).body.as_deref(), Some("a\nb\n"));
    fs::remove_file(&file).unwrap();
    assert!(error(&format!("curl https://a.com -d @{path}")).contains("failed to read"));
}

#[test]
fn timeouts_and_retries() {
    let r = request("curl https://a.com -m 2.5 --retry 3 --retry-delay 2");
    assert_eq!((r.timeout_ms, r.retries, r.retry_delay_ms), (Some(2500), Some(3), Some(2000)));
    let r = request("wget -T 5 -t 4 https://a.com");
    assert_eq!((r.timeout_ms, r.retries), (Some(5000), Some(3)));
}

#[test]
fn nothing_that_changes_the_request_is_dropped_silently() {
    assert!(error("curl https://a.com -F file=@x").contains("-F has no DefLang equivalent"));
    assert!(error("curl https://a.com --digest -u a:b").contains("--digest"));
    assert!(error("curl https://a.com --no-such-option").contains("not known"));
    assert!(error("curl https://a.com -u ana").contains("password"));
    assert!(error("curl https://a.com -d '{{x}}'").contains("the body contains"));
    assert!(error("wget -r https://a.com").contains("-r"));
    assert!(error("httpie https://a.com").contains("expected a curl or wget"));
    assert!(error("curl https://a.com -H").contains("needs a value"));
    for (command, note) in [
        ("curl -k https://a.com", "always verifies certificates"),
        ("curl -x proxy:80 https://a.com", "-x was left out"),
        ("curl -b jar.txt https://a.com", "cookie files"),
        ("curl https://a.com -H 'A: 1' -H 'a: 2'", "given twice"),
        ("curl https://ana:x@a.com/y", "user name"),
    ] {
        let notes = parse(&words(command)).unwrap().notes;
        assert!(notes.len() == 1 && notes[0].contains(note), "{command}: {notes:?}");
    }
    assert!(parse(&words("curl -sSfLv --compressed -o x https://a.com")).unwrap().notes.is_empty());
}

#[test]
fn splits_like_a_shell() {
    assert_eq!(words("curl 'a b' \"c \\\"d\\\" \\n\" e\\ f"), ["curl", "a b", "c \"d\" \\n", "e f"]);
    assert_eq!(words("curl \\\n  -s \\\r\n x"), ["curl", "-s", "x"]);
    assert_eq!(words("curl -d ''"), ["curl", "-d", ""]);
    assert_eq!(words(r"curl $'it\'s\n\u00e9\x41'"), ["curl", "it's\néA"]);
    assert_eq!(words("curl http://a.com?x=1&y=2"), ["curl", "http://a.com?x=1&y=2"]);
    assert_eq!(words("curl a.com | jq ."), ["curl", "a.com"]);
    assert!(split_words("curl 'x", &mut Vec::new()).is_err());

    let whole = |command: &str| parse(&[command.to_string()]).unwrap();
    assert_eq!(whole("curl a.com | jq .").notes, ["what follows '|' in the command was left out"]);
    assert!(whole("curl a.com -H \"A: $TOKEN\"").notes[0].contains("$NAME"));
}

#[test]
fn encodes_base64() {
    for (text, encoded) in [("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj"), ("a:\u{e9}>", "YTrDqT4=")] {
        assert_eq!(base64(text.as_bytes()), encoded);
    }
}

#[test]
fn writes_a_readable_script() {
    let parsed = parse(&words(
        "curl https://api.example.com/users?x=1 -H 'Authorization: Bearer abc' --json '{\"name\":\"Ana\"}'",
    ))
    .unwrap();
    assert_eq!(parsed.default_name(), "post-api-example-com-users");
    let generated = parsed.generate("users");
    let expected = r#"// Created by def parse from a curl command.
//
// The first run calls the API and records the response under snapshots/;
// later runs replay it. To call the API again:
//   def run users.def --update-snapshots

def authorization as string("Bearer abc")

def res as response(
  request(POST)
    .path("https://api.example.com/users?x=1")
    .header("Authorization", authorization)
    .header("Content-Type", "application/json")
    .header("Accept", "application/json")
    .body_from("users.jdef")
    .mock_with_snapshot("users")
    .do()
)

print(res.body())
res.expect(ok)
"#;
    assert_eq!(generated.script, expected);
    assert_eq!(generated.body, Some(("jdef", "{\"name\":\"Ana\"}".to_string())));
}

#[test]
fn picks_the_body_file_by_content() {
    let body = |command: &str| parse(&words(command)).unwrap().generate("x").body.unwrap();
    assert_eq!(body("curl a.com -d 'name=Ana+Maria&city=S%C3%A3o'"), ("fdef", "name: Ana Maria\ncity: São\n".into()));
    assert_eq!(body("curl a.com -d '{\"a\":1}'").0, "jdef");
    assert_eq!(body("curl a.com -H 'Content-Type: text/xml' -d '<a/>'").0, "xdef");
    // What a form file would change goes as it is.
    for odd in ["text", "a=%20x", "a%3Ab=1", "a=%zz", "a=1&&b=2", "%23a=1", "a=x%0Ay"] {
        assert_eq!(body(&format!("curl a.com --data-raw '{odd}'")), ("tdef", odd.to_string()));
    }
}

#[test]
fn does_not_replace_files_unless_forced() {
    let dir = std::env::temp_dir().join(format!("def-parse-force-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let generated = parse(&words("curl a.com -d x")).unwrap().generate("x");
    fs::write(dir.join("x.tdef"), "mine").unwrap();
    assert!(write(&generated, &dir.join("x.def"), false).unwrap_err().contains("already exists"));
    assert!(!dir.join("x.def").exists(), "nothing is written halfway");
    assert_eq!(write(&generated, &dir.join("x.def"), true).unwrap().len(), 2);
    assert_eq!(fs::read_to_string(dir.join("x.tdef")).unwrap(), "x");
    fs::remove_dir_all(&dir).unwrap();
}

/// Runs generated scripts against a local server and checks what arrives.
#[test]
fn the_script_sends_the_request_once_and_then_replays_it() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(mut request) = server.recv() {
            let mut body = String::new();
            request.as_reader().read_to_string(&mut body).unwrap();
            let headers: Vec<_> =
                request.headers().iter().map(|h| (h.field.to_string().to_lowercase(), h.value.to_string())).collect();
            tx.send((request.method().to_string(), request.url().to_string(), headers, body)).unwrap();
            request.respond(tiny_http::Response::from_string("answer")).unwrap();
        }
    });

    let dir = std::env::temp_dir().join(format!("def-parse-run-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let tricky = r#"{"q":"a \"b\" \\ {x} // #\n","n":{"m":{}}}"#;
    let cases = [
        (format!("curl 'http://127.0.0.1:{port}/a?x=\\{{{{y}}}}&z=1' -H 'X-Q: say \"hi\" \\ {{z}}'"), "GET", ""),
        (format!("curl http://127.0.0.1:{port}/b --json '{tricky}'"), "POST", tricky),
        (format!("curl http://127.0.0.1:{port}/c -d 'a=1+2&b=%C3%A9'"), "POST", "a=1+2&b=%C3%A9"),
        (format!("curl http://127.0.0.1:{port}/d --data-binary '# not a comment\n// nor this\n'"), "POST", "# not a comment\n// nor this\n"),
        (format!("wget -q -O - --method=PUT --body-data=x http://127.0.0.1:{port}/e"), "PUT", "x"),
    ];
    for (index, (command, method, body)) in cases.iter().enumerate() {
        let parsed = parse(&words(command)).unwrap();
        // A name the snapshot can't have as it is.
        let name = format!("case {index}");
        let script = dir.join(format!("{name}.def"));
        write(&parsed.generate(&name), &script, false).unwrap();
        let script = script.to_str().unwrap();

        let source = fs::read_to_string(script).unwrap();
        let check = crate::checker::check_source(&source, &dir, script, Default::default());
        assert!(check.is_ok(), "{source}\n{:?}", check.diagnostics);

        for _ in 0..2 {
            let report = run_script(script, RunOptions { record: true, ..Default::default() });
            assert!(report.error.is_none(), "{source}\n{:?}", report.error);
            assert!(report.output.ends_with("answer\n"), "{}", report.output);
        }
        let (got_method, _, headers, got_body) = rx.try_recv().unwrap();
        assert_eq!((got_method.as_str(), got_body.as_str()), (*method, *body), "{command}");
        if index == 0 {
            assert!(headers.contains(&("x-q".into(), "say \"hi\" \\ {z}".into())), "{headers:?}");
        }
        assert!(rx.try_recv().is_err(), "the second run must replay the snapshot");
    }
    fs::remove_dir_all(&dir).unwrap();
}
