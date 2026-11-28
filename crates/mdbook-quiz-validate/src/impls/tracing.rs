use std::{
  fs,
  path::Path,
  process::{Command, Output},
};
use tempfile::TempDir;

use crate::{SpannedValue, SpannedValueExt, Validate, ValidationContext, cxensure, tomlcast};
use mdbook_quiz_schema::*;

/// `cairo_execute = "*"` resolves to the copy bundled with the installed Scarb,
/// so programs build offline against whatever toolchain the book pins.
const MANIFEST: &str = r#"[package]
name = "quiz"
version = "0.1.0"
edition = "2024_07"

[[target.executable]]

[cairo]
enable-gas = false

[dependencies]
cairo_execute = "*"
"#;

fn scarb(dir: &Path, args: &[&str]) -> anyhow::Result<Output> {
  Command::new("scarb")
    .arg("--quiet")
    .args(args)
    .current_dir(dir)
    .output()
    .map_err(|e| anyhow::anyhow!("failed to run scarb (is it installed?): {e}"))
}

impl Validate for Tracing {
  fn validate(&self, cx: &mut ValidationContext, value: &SpannedValue) {
    let QuestionFields {
      prompt: TracingPrompt { program },
      answer,
      ..
    } = &self.0;
    let mut inner = || -> anyhow::Result<()> {
      let dir = TempDir::new()?;
      fs::write(dir.path().join("Scarb.toml"), MANIFEST)?;
      fs::create_dir(dir.path().join("src"))?;
      fs::write(dir.path().join("src").join("lib.cairo"), program)?;

      let build_output = scarb(dir.path(), &["build"])?;
      let answer_val = tomlcast!(value.table["answer"]);

      if build_output.status.success() {
        cxensure!(
          cx,
          answer.does_compile,
          labels = vec![tomlcast!(answer_val.table["doesCompile"]).labeled_span()],
          "program compiles but doesCompile = false",
        );

        cxensure!(
          cx,
          answer.stdout.is_some(),
          labels = vec![answer_val.labeled_span()],
          "program compiles but stdout is missing"
        );

        let cmd_output = scarb(dir.path(), &["execute", "--no-build"])?;
        let cmd_stdout = String::from_utf8(cmd_output.stdout)?;
        let cmd_stderr = String::from_utf8(cmd_output.stderr)?;

        cxensure!(
          cx,
          cmd_output.status.success(),
          labels = vec![answer_val.labeled_span()],
          "program fails when executed. output:\n{}",
          textwrap::indent(&format!("{cmd_stdout}{cmd_stderr}"), "  ")
        );

        let expected_stdout = answer.stdout.as_ref().unwrap();
        cxensure!(
          cx,
          cmd_stdout.trim() == expected_stdout.trim(),
          labels = vec![tomlcast!(answer_val.table["stdout"]).labeled_span()],
          "expected stdout:\n{}\ndid not match actual stdout:\n{}",
          textwrap::indent(expected_stdout, "  "),
          textwrap::indent(&cmd_stdout, "  ")
        );
      } else {
        let diagnostics = format!(
          "{}{}",
          String::from_utf8(build_output.stdout)?,
          String::from_utf8(build_output.stderr)?
        );
        cxensure!(
          cx,
          !answer.does_compile,
          labels = vec![tomlcast!(answer_val.table["doesCompile"]).labeled_span()],
          "program does not compile but doesCompile = true. scarb output:\n{}",
          textwrap::indent(&diagnostics, "  ")
        );

        cxensure!(
          cx,
          answer.stdout.is_none(),
          labels = vec![answer_val.labeled_span()],
          "program does not compile but contains a stdout key"
        );
      }

      Ok(())
    };
    inner().unwrap();
  }
}

#[test]
fn validate_tracing_passes() {
  let contents = r#"
[[questions]]
type = "Tracing"
prompt.program = """
#[executable]
fn main() {
  let mut arr = array![1, 2, 3];
  let x = arr.pop_front().unwrap();
  println!("{x}");
}
"""
answer.doesCompile = true
answer.stdout = "1"
"#;
  assert!(crate::test::harness(contents).is_ok());
}

#[test]
fn validate_tracing_compile_fail() {
  let contents = r#"
[[questions]]
type = "Tracing"
prompt.program = """
#[executable]
fn main() {
  let x: ByteArray = 1;
}
"""
answer.doesCompile = true
answer.stdout = ""
"#;
  assert!(crate::test::harness(contents).is_err());
}

#[test]
fn validate_tracing_wrong_stdout() {
  let contents = r#"
[[questions]]
type = "Tracing"
prompt.program = """
#[executable]
fn main() {
  println!("Hello world");
}
"""
answer.doesCompile = true
answer.stdout = "meep meep"
"#;
  assert!(crate::test::harness(contents).is_err());
}
