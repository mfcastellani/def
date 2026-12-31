//! State shared by a script and every module it imports during one run: what
//! the script printed, the outcome of each assertion, the random
//! numbers, and what the script may touch.

use std::cell::RefCell;
use std::collections::HashSet;

use rand::{rngs::StdRng, Rng, SeedableRng};

use crate::ast::Stmt;
use crate::error::{DefResult, Span};
use crate::permissions::Permissions;

/// One executed `assert(...)`, `.expect(...)` or `.assert_snapshot(...)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Assertion {
    /// The function or method name as written in the script.
    pub kind: &'static str,
    pub passed: bool,
    /// The error message, when it failed.
    pub message: Option<String>,
    pub file: String,
    pub span: Option<Span>,
}

#[derive(Debug)]
pub struct Session {
    /// `Some` captures what the script prints instead of writing it to stdout.
    captured: RefCell<Option<String>>,
    assertions: RefCell<Vec<Assertion>>,
    /// Keep every assertion for the report. Otherwise each one is dropped once
    /// its statement ends, so long runs don't accumulate them.
    keep_assertions: bool,
    seed: u64,
    /// Created at the first random number, so `None` means none was drawn.
    rng: RefCell<Option<StdRng>>,
    pub permissions: Permissions,
    /// Environment variables the script itself set, with `envvars(...)`.
    env_from_files: RefCell<HashSet<String>>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            captured: RefCell::default(),
            assertions: RefCell::default(),
            keep_assertions: false,
            // 32 bits are plenty to tell runs apart, and stay short to retype
            // and exact in JSON readers that use floats.
            seed: u64::from(rand::random::<u32>()),
            rng: RefCell::default(),
            permissions: Permissions::default(),
            env_from_files: RefCell::default(),
        }
    }
}

impl Session {
    /// Captures what the script prints, for `take_output`.
    pub fn capturing() -> Session {
        Session { captured: RefCell::new(Some(String::new())), ..Session::default() }
    }

    /// For machine-readable reports, where stdout must carry the report alone:
    /// captures the output and keeps every assertion.
    pub fn recording() -> Session {
        Session { keep_assertions: true, ..Session::capturing() }
    }

    /// `--seed`: makes `random()` return the same values on every run.
    pub fn with_seed(mut self, seed: Option<u64>) -> Session {
        self.seed = seed.unwrap_or(self.seed);
        self
    }

    pub fn with_permissions(mut self, permissions: Permissions) -> Session {
        self.permissions = permissions;
        self
    }

    pub fn note_env_from_file(&self, name: &str) {
        self.env_from_files.borrow_mut().insert(name.to_string());
    }

    /// Whether the script may read an environment variable. One that came from
    /// its own `.edef` file tells it nothing new.
    pub fn check_env(&self, name: &str) -> DefResult<()> {
        if self.env_from_files.borrow().contains(name) {
            return Ok(());
        }
        self.permissions.check_env(name)
    }

    /// The seed behind this run's random values; `None` when it drew none.
    pub fn used_seed(&self) -> Option<u64> {
        self.rng.borrow().is_some().then_some(self.seed)
    }

    /// Draws a random value.
    pub fn random<T>(&self, draw: impl FnOnce(&mut StdRng) -> T) -> T {
        draw(self.rng.borrow_mut().get_or_insert_with(|| StdRng::seed_from_u64(self.seed)))
    }

    /// A random number from `min` to `max`, both included.
    pub fn random_between<T>(&self, min: T, max: T) -> T
    where
        T: rand::distributions::uniform::SampleUniform + PartialOrd,
    {
        self.random(|rng| rng.gen_range(min..=max))
    }

    /// Prints one line of script output.
    pub fn print(&self, line: &str) {
        match self.captured.borrow_mut().as_mut() {
            Some(captured) => {
                captured.push_str(line);
                captured.push('\n');
            }
            None => println!("{line}"),
        }
    }

    pub fn take_output(&self) -> String {
        self.captured.borrow_mut().take().unwrap_or_default()
    }

    pub fn take_assertions(&self) -> Vec<Assertion> {
        self.assertions.take()
    }

    /// Records an assertion of the statement being run; `failure` is its error
    /// message. Its position is filled in by `finish_statement`.
    pub fn record_assertion(&self, kind: &'static str, failure: Option<String>) {
        self.assertions.borrow_mut().push(Assertion {
            kind,
            passed: failure.is_none(),
            message: failure,
            file: String::new(),
            span: None,
        });
    }

    /// Marks the start of a statement, for `finish_statement`.
    pub fn assertion_count(&self) -> usize {
        self.assertions.borrow().len()
    }

    /// Positions the assertions recorded since `start` that belong to `stmt`
    /// itself; statements nested in it already positioned theirs. Assertions
    /// chained in one statement run in source order, so the n-th one of a kind
    /// is the n-th mention of its name.
    ///
    /// Returns the position of the assertion that failed, if one did.
    pub fn finish_statement(&self, start: usize, stmt: &Stmt, file: &str) -> Option<Span> {
        let mut assertions = self.assertions.borrow_mut();
        let mut seen: Vec<&'static str> = Vec::new();
        for assertion in assertions[start..].iter_mut().filter(|a| a.span.is_none()) {
            let nth = seen.iter().filter(|kind| **kind == assertion.kind).count();
            seen.push(assertion.kind);
            let mentions = || stmt.names.iter().filter(|(name, _)| name == assertion.kind);
            let mention = mentions().nth(nth).or_else(|| mentions().next_back());
            assertion.span = Some(mention.map_or(stmt.span, |(_, span)| *span));
            assertion.file = file.to_string();
        }
        let failed = assertions[start..].last().filter(|a| !a.passed).and_then(|a| a.span);
        if !self.keep_assertions {
            assertions.truncate(start);
        }
        failed
    }
}
