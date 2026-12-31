use std::rc::Rc;
use std::sync::mpsc;

use super::*;
use crate::error::{DefResult, ErrorCode};
use crate::permissions::{HostGrant, PathGrant, Permissions};
use crate::session::Session;

/// A folder with a script's folder in it (`script/`) and files outside it.
struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("def-sandbox-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["", "script/", "script/snapshots/"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            let file = |name: &str, text: &str| fs::write(root.join(dir).join(name), text).unwrap();
            file("a.txt", "text");
            file("a.hdef", "X-A: 1");
            file("a.qdef", "a: 1");
            file("a.fdef", "a: 1");
            file("a.jdef", "{}");
            file("a.edef", &format!("{}=from-file", env_name(name)));
            file("a.def", "def x as integer(1)\n");
            file("a.sdef", "200");
        }
        Sandbox { root }
    }

    fn run(&self, source: &str, permissions: Permissions, dry_run: bool) -> DefResult<Value> {
        let script = self.root.join("script");
        let permissions = permissions.with_script_folder(&script);
        let session = Session::capturing().with_permissions(permissions);
        let tokens = Lexer::new(source).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        Interpreter::with_base_dir(script)
            .with_dry_run(dry_run)
            .with_session(Rc::new(session))
            .interpret(&program)
    }

    fn grant(&self, path: &str) -> PathGrant {
        PathGrant::parse(self.root.join(path).to_str().unwrap()).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn env_name(test: &str) -> String {
    format!("DEF_SANDBOX_{}", test.to_uppercase())
}

fn nothing() -> Permissions {
    Permissions::restricted(None, None, None, None)
}

fn net(hosts: &[&str]) -> Permissions {
    let hosts = hosts.iter().map(|h| HostGrant::parse(h).unwrap()).collect();
    Permissions::restricted(Some(hosts), None, None, None)
}

#[track_caller]
fn assert_denied(result: DefResult<Value>, what: &str) {
    let error = result.expect_err(what);
    let report = error.report().unwrap();
    assert_eq!(report.code, ErrorCode::PermissionDenied, "{what}: {error}");
    assert!(report.hint.as_ref().unwrap().contains("--allow-"), "{what}: {error}");
}

/// Every way a script can name a file to read, from outside and inside its folder.
#[test]
fn reads_only_the_scripts_folder() {
    let sandbox = Sandbox::new("reads");
    let request = "def r as request(GET)\n";
    let mock = "def m as mock(GET, \"/x\")";
    let routes = [
        "def f as file(READ).path(\"DIR/a.txt\")\nf.open()\nf.close()\n".to_string(),
        "def l as imported(\"DIR/a\")\n".to_string(),
        "def e as envvars(\"DIR/a.edef\")\n".to_string(),
        format!("{request}r.headers_from(\"DIR/a.hdef\")\n"),
        format!("{request}r.query_string_from(\"DIR/a.qdef\")\n"),
        format!("{request}r.body_from(\"DIR/a.jdef\")\n"),
        format!("{request}r.form_from(\"DIR/a.fdef\")\n"),
        format!("{mock}.headers_from(\"DIR/a.hdef\").reply(200)\n"),
        format!("{mock}.body_from(\"DIR/a.txt\")\n"),
        format!("{mock}.from_snapshot(\"DIR/a\")\n"),
    ];
    for route in &routes {
        for dry_run in [false, true] {
            let outside = route.replace("DIR", "..");
            assert_denied(sandbox.run(&outside, nothing(), dry_run), &outside);
            let inside = route.replace("DIR", ".");
            sandbox.run(&inside, nothing(), dry_run).expect(&inside);
            let granted = Permissions::restricted(None, Some(vec![sandbox.grant("")]), None, None);
            sandbox.run(&outside, granted, dry_run).expect(&outside);
        }
    }
}

#[test]
fn writes_only_where_allowed() {
    let sandbox = Sandbox::new("writes");
    for mode in ["WRITE", "APPEND"] {
        let source = format!("def f as file({mode}).path(\"out/x.txt\")\nf.open()\nf.write(\"hi\")\nf.close()\n");
        fs::create_dir_all(sandbox.root.join("script/out")).unwrap();
        let file = sandbox.root.join("script/out/x.txt");
        assert_denied(sandbox.run(&source, nothing(), false), mode);
        assert_denied(sandbox.run(&source, nothing(), true), "def check says so too");
        assert!(!file.exists(), "a denied {mode} must not create the file");

        let granted = || Permissions::restricted(None, None, Some(vec![sandbox.grant("script/out")]), None);
        sandbox.run(&source, granted(), false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "hi");
        assert_denied(sandbox.run(&source.replace("out/", ""), granted(), false), "next to the granted folder");
        fs::remove_file(&file).unwrap();
    }
}

#[test]
fn snapshots_are_not_recorded_without_write_access() {
    let sandbox = Sandbox::new("snapshots");
    let source = "def m as mock(GET, \"/x\").reply(200, \"hi\")\n\
        def r as response(request(GET).path(\"https://a.com/x\").with_mocks(m).snapshot(\"new\").do())\n";
    assert_denied(sandbox.run(source, nothing(), false), "snapshot");
    assert!(!sandbox.root.join("script/snapshots/new.sdef").exists());
    let granted = Permissions::restricted(None, None, Some(vec![sandbox.grant("script/snapshots")]), None);
    sandbox.run(source, granted, false).unwrap();
    assert!(sandbox.root.join("script/snapshots/new.sdef").exists());
}

#[test]
fn environment_variables_need_permission_unless_the_script_set_them() {
    let sandbox = Sandbox::new("env");
    assert_denied(sandbox.run("def p as string().from_env_var(\"PATH\")\n", nothing(), false), "PATH");
    let granted = Permissions::restricted(None, None, None, Some(vec!["PATH".into()]));
    sandbox.run("def p as string().from_env_var(\"PATH\")\n", granted, false).unwrap();

    let own = format!(
        "def e as envvars(\"a.edef\")\ndef v as string().from_env_var(\"{}\")\nassert(v == \"from-file\")\n",
        env_name("env")
    );
    sandbox.run(&own, nothing(), false).unwrap();
}

#[test]
fn denied_hosts_are_reported_offline_and_mocks_need_no_permission() {
    let sandbox = Sandbox::new("hosts");
    let source = "def r as response(request(GET).path(\"https://evil.com/x\").do())\n";
    assert_denied(sandbox.run(source, net(&["api.example.com"]), true), "def check");
    let error = sandbox.run(source, net(&["api.example.com"]), false).unwrap_err();
    assert_eq!(error.message(), "connecting to 'evil.com:443' is not allowed");
    sandbox.run(source, net(&["evil.com"]), true).unwrap();

    let mocked = "def m as mock(GET, \"/x\").reply(200, \"hi\")\n\
        def r as response(request(GET).path(\"https://evil.com/x\").with_mocks(m).do())\n";
    sandbox.run(mocked, nothing(), false).unwrap();
}

/// Spellings that make a denied host look allowed, or an allowed one denied.
#[test]
fn the_host_checked_is_the_host_connected_to() {
    let sandbox = Sandbox::new("spellings");
    let check = |url: &str| {
        let source = format!("def r as response(request(GET).path(\"{url}\").do())\n");
        sandbox.run(&source, net(&["api.example.com"]), true)
    };
    for url in [
        "https://api.example.com@evil.com/",
        "https://evil.com/api.example.com",
        "https://evil.com#api.example.com",
        "https://evil.com\\\\@api.example.com/",
        "https://api.example.com.evil.com/",
    ] {
        assert_denied(check(url), url);
    }
    check("https://user@API.example.com:8443/x").unwrap();
}

/// A local server that answers `requests` requests: `/hop` redirects to `to`.
fn server(to: String, requests: usize) -> (u16, mpsc::Receiver<String>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for _ in 0..requests {
            let Ok(request) = server.recv() else { return };
            let url = request.url().to_string();
            let _ = tx.send(url.clone());
            let status = if url == "/hop" { 302 } else { 200 };
            let location = tiny_http::Header::from_bytes("Location", to.as_bytes()).unwrap();
            let _ = request.respond(
                tiny_http::Response::from_string("done").with_status_code(status).with_header(location),
            );
        }
    });
    (port, rx)
}

#[test]
fn a_redirect_cannot_leave_the_allowed_hosts() {
    let sandbox = Sandbox::new("redirect");
    let (target, reached) = server(String::new(), 1);
    let (start, visited) = server(format!("http://localhost:{target}/secret"), 2);
    let source = format!(
        "def r as response(request(GET).path(\"http://127.0.0.1:{start}/hop\").retries(3)\
         .timeout(5000, \"custom timeout\").do())\nassert(r.body() == \"done\")\n"
    );

    let error = sandbox.run(&source, net(&["127.0.0.1"]), false).unwrap_err();
    assert_eq!(error.message(), format!("connecting to 'localhost:{target}' is not allowed"));
    assert_eq!(error.report().unwrap().code, ErrorCode::PermissionDenied);
    assert_eq!(visited.try_iter().count(), 1, "a denied request is not retried");
    assert!(reached.try_recv().is_err(), "nothing reached the other host");

    sandbox.run(&source, net(&["127.0.0.1", "localhost"]), false).unwrap();
    assert_eq!(reached.recv().unwrap(), "/secret");
}

#[test]
fn modules_run_under_the_same_limits() {
    let sandbox = Sandbox::new("modules");
    fs::write(
        sandbox.root.join("script/lib.def"),
        "def save as function() (\n  def f as file(WRITE).path(\"x.txt\")\n  f.open()\n)\n",
    )
    .unwrap();
    let source = "def lib as imported(\"lib\")\nlib.save()\n";
    assert_denied(sandbox.run(source, nothing(), false), "write in a module");
    assert!(!sandbox.root.join("script/x.txt").exists());
}
