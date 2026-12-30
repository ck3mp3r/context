# Testing Nushell from another language

Nushell code sits in two worlds: modules exercised by Nushell tests, and
scripts run by a host program (usually Rust). Each world has its own rule.

## The availability skip

A test that needs the interpreter must return early when `nu` is not on `PATH`.
The same test then passes on a machine without Nushell, and it still runs where
the interpreter exists.

```nu
export def --env "test demo" [] {
  if (which nu | is-empty) {
    print "skipped: nu is not on PATH"
    return
  }
  print "nu is available"
}
```

`which` returns an empty list for a missing program, so `is-empty` is the test.
Print the reason: a silent skip looks like a pass in a log.

## A unit test never spawns `nu`

A test that starts a real `nu` process, opens a PTY, or shells out to the
interpreter is an integration test in disguise. It is slow, it depends on the
machine, and it fails for reasons unrelated to the code under test. Fix the
design instead of gating the test.

Mock at the boundary that runs the process:

- the host owns a `CommandExecutor` trait; production uses the real
  implementation, tests use a mock in the test file;
- a host that embeds Nushell as a library mocks `EngineInterface` instead of
  evaluating against a live engine;
- the generic parameter carries the mock, so no trait object is needed.

```rust
// production code: the trait is the boundary, the runner is generic over it
pub trait CommandExecutor {
    fn execute(&self, program: &str, args: &[String]) -> Result<String, ExecError>;
}

pub struct ScriptRunner<E: CommandExecutor> {
    executor: E,
}

impl<E: CommandExecutor> ScriptRunner<E> {
    pub fn new(executor: E) -> Self {
        Self { executor }
    }

    pub fn run(&self, program: &str, args: &[String]) -> Result<String, ExecError> {
        self.executor.execute(program, args)
    }
}

// test code: the mock lives in the test file, never in production
struct MockExecutor {
    reply: String,
}

impl CommandExecutor for MockExecutor {
    fn execute(&self, _program: &str, _args: &[String]) -> Result<String, ExecError> {
        Ok(self.reply.clone())
    }
}

#[test]
fn run_returns_the_executor_output() {
    let runner = ScriptRunner::new(MockExecutor { reply: "ok".to_string() });
    let out = runner.run("nu", &["script.nu".to_string()]).expect("run should succeed");
    assert_eq!(out, "ok");
}
```

The mock lives in the test file, never in production code. Test through the
public boundary, and assert on what the host asked the executor to run: record
the arguments in the mock so a wrong argument list fails the test.

The availability skip above covers the tests that genuinely need the
interpreter, such as a golden test of a script's output. It does not license a
unit test to spawn `nu` for convenience.

## Pitfalls

- A unit test that spawns `nu` turns a fast suite into a machine-dependent one.
- Gating that test behind a feature hides the missing dependency instead of
  fixing it.
- A skip without a message reads as a pass.
- A mock that returns a value but never records the call cannot catch a wrong
  argument list.
