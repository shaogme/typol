use opeo::{OResult, Out};
use std::{
    error::Error,
    fmt::{self, Display, Formatter},
};
use typol_config::{
    ConfigDocument, ConfigEdit, ConfigEditErrorKind, ConfigEditOptions, ConfigFormatErrorKind,
    ConfigFormatOptions, ConfigFormatter, ConfigLimits, ConfigParseErrors, ConfigParseOptions,
    ConfigParseRequest, ConfigParser, ConfigPath, ConfigReplacement, EmptyEnvironment, Environment,
    EnvironmentError, EnvironmentReadContext, SourceCommitError, SourceExpectation, SourceRevision,
    SourceWriter,
};
use typol_core::{
    ConfigValue, ConfigValueBuilder, DiagnosticCode, ExecutionBudget, ExecutionLimits,
    ResourceLimit, SliceSource, TextLayout, ValueKind, ValueScalar, ValueSource,
};
use typol_schema::{
    SchemaCompileOptions, SchemaCompiler, SchemaResolver, SchemaSource, SourceObserver,
};
use typol_semantic::CompiledSchema;
use typol_test_support::{
    Payload, TestExtract, TestFailure, TestOpeo, TestOpeoOutcome, TestResult,
    ValueFactory as Values, test_verify as test_assert, test_verify_eq as test_eq,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MemoryWriteError {
    Conflict,
    Failed,
}

impl Display for MemoryWriteError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Conflict => "source revision changed",
            Self::Failed => "memory backend failed",
        })
    }
}

impl Error for MemoryWriteError {}

struct MemoryWriter {
    contents: Option<Vec<u8>>,
    revision: u64,
    fail: bool,
}

impl SourceWriter for MemoryWriter {
    type Target = str;
    type Error = MemoryWriteError;

    fn replace_atomically(
        &mut self,
        _: &Self::Target,
        expectation: SourceExpectation<'_>,
        replacement: &[u8],
        max_bytes: usize,
    ) -> Result<SourceRevision, Self::Error> {
        if replacement.len() > max_bytes {
            return Err(MemoryWriteError::Failed);
        }
        match expectation {
            SourceExpectation::ExactSnapshot(expected)
                if self.contents.as_deref() != Some(expected) =>
            {
                return Err(MemoryWriteError::Conflict);
            }
            SourceExpectation::MustBeAbsent if self.contents.is_some() => {
                return Err(MemoryWriteError::Conflict);
            }
            SourceExpectation::DocumentSnapshot => return Err(MemoryWriteError::Conflict),
            SourceExpectation::ExactSnapshot(_)
            | SourceExpectation::MustBeAbsent
            | SourceExpectation::ReplaceAny => {}
        }
        if self.fail {
            return Err(MemoryWriteError::Failed);
        }
        let mut contents = Vec::new();
        contents
            .try_reserve_exact(replacement.len())
            .map_err(|_| MemoryWriteError::Failed)?;
        contents.extend_from_slice(replacement);
        self.contents = Some(contents);
        self.revision = self.revision.saturating_add(1);
        Ok(SourceRevision::new(self.revision))
    }
}

fn compile(text: &str) -> TestResult<CompiledSchema> {
    TestOpeo::outcome(|mut out| {
        let options = SchemaCompileOptions::default();
        let source = SchemaSource::from_str(b"root", text);
        let resolver: Option<&mut dyn SchemaResolver> = None;
        let observer: Option<&mut dyn SourceObserver> = None;
        let compiler = SchemaCompiler::new(options, out.reborrow())?;
        match resolver {
            Some(resolver) => compiler.compile(source, resolver, observer, out.reborrow()),
            None => match observer {
                Some(observer) => {
                    compiler.compile_without_imports_with_observer(source, observer, out)
                }
                None => compiler.compile_without_imports(source, out),
            },
        }
    })
    .test_value()
}

fn parse_document<'schema>(
    schema: &'schema CompiledSchema,
    source: &str,
) -> TestResult<ConfigDocument<'schema>> {
    parse_document_with_options(schema, source, ConfigParseOptions::default())
}

fn parse_document_with_options<'schema>(
    schema: &'schema CompiledSchema,
    source: &str,
    options: ConfigParseOptions,
) -> TestResult<ConfigDocument<'schema>> {
    let mut input = SliceSource::new(source.as_bytes());
    TestOpeo::value(|out| {
        ConfigParser::new(schema).parse_document(
            ConfigParseRequest::new(&mut input, "document", options),
            &mut EmptyEnvironment,
            out,
        )
    })
}

fn parse_document_with_step_limit<'schema>(
    schema: &'schema CompiledSchema,
    source: &str,
    max_steps: usize,
) -> TestOpeoOutcome<ConfigDocument<'schema>, ConfigParseErrors> {
    let options = ConfigParseOptions::default()
        .with_execution(ExecutionLimits::new(max_steps, 64 * 1024 * 1024));
    let mut input = SliceSource::new(source.as_bytes());
    TestOpeo::outcome(|out| {
        ConfigParser::new(schema).parse_document(
            ConfigParseRequest::new(&mut input, "document", options),
            &mut EmptyEnvironment,
            out,
        )
    })
}

fn minimum_parse_steps(schema: &CompiledSchema, source: &str) -> TestResult<usize> {
    let mut upper = source.len().max(1024);
    while !parse_document_with_step_limit(schema, source, upper).is_ok() {
        upper = upper
            .checked_mul(2)
            .ok_or_else(|| TestFailure::new("parse step limit overflowed"))?;
    }
    let mut lower = 0usize;
    while lower < upper {
        let middle = lower + (upper - lower) / 2;
        if parse_document_with_step_limit(schema, source, middle).is_ok() {
            upper = middle;
        } else {
            lower = middle + 1;
        }
    }
    Ok(lower)
}

fn format_document(
    document: &ConfigDocument<'_>,
    options: ConfigFormatOptions,
) -> TestResult<String> {
    let formatted = TestOpeo::value(|out| ConfigFormatter::format(document, options, out))?;
    Ok(formatted.as_str().to_owned())
}

#[test]
fn formatter_expands_containers_and_preserves_source_expressions_and_order() -> TestResult<()> {
    let schema = compile(
        r#"
        enum Mode { Ready, Named(string), Details { name: string, }, }
        entry struct Root {
            title: string,
            values: [u8],
            settings: map<string, u8>,
            mode: Mode,
            details: Mode,
            port: u16 @env("PORT"),
        }
        "#,
    )?;
    let source = r#"{title:"中,}/*",values:[1,2],settings:{"b":2,"a":1},mode:.Named("x, //"),details:.Details{name:"owner"},port:env("PORT",3)}"#;
    let document = parse_document(&schema, source)?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_assert!(!TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&document, ConfigFormatOptions::default(), out)
    })?);
    test_eq!(
        formatted,
        concat!(
            "{\n",
            "    title: \"中,}/*\",\n",
            "    values: [\n",
            "        1,\n",
            "        2,\n",
            "    ],\n",
            "    settings: {\n",
            "        \"b\": 2,\n",
            "        \"a\": 1,\n",
            "    },\n",
            "    mode: .Named(\n",
            "        \"x, //\"\n",
            "    ),\n",
            "    details: .Details {\n",
            "        name: \"owner\",\n",
            "    },\n",
            "    port: env(\"PORT\", 3),\n",
            "}\n"
        )
    );
    let formatted_document = parse_document(&schema, &formatted)?;
    test_assert!(TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&formatted_document, ConfigFormatOptions::default(), out)
    })?);
    test_eq!(
        format_document(&formatted_document, ConfigFormatOptions::default())?,
        formatted
    );
    Ok(())
}

#[test]
fn formatter_groups_single_enum_payloads_and_keeps_env_calls_compact() -> TestResult<()> {
    let schema = compile(
        r#"
        enum Child { Scalar(u8) }
        enum Choice {
            Scalar(u8),
            Array([u8]),
            Mapping(map<string, u8>),
            Object { child: Child, },
            Nested(Child),
            Unit,
        }
        entry struct Root {
            choices: [Choice],
            configured: u8 @env("PORT"),
        }
        "#,
    )?;
    let source = r#"{choices:[.Scalar/* between variant and payload */(1),.Array([2,3]),.Mapping({"b":4,"a":5}),.Object{child:.Scalar(6)},.Nested(.Scalar(7)),.Unit],configured:env("PORT",8)}"#;
    let document = parse_document(&schema, source)?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_eq!(
        formatted,
        concat!(
            "{\n",
            "    choices: [\n",
            "        .Scalar /* between variant and payload */ (\n",
            "            1\n",
            "        ),\n",
            "        .Array(\n",
            "            [\n",
            "                2,\n",
            "                3,\n",
            "            ]\n",
            "        ),\n",
            "        .Mapping(\n",
            "            {\n",
            "                \"b\": 4,\n",
            "                \"a\": 5,\n",
            "            }\n",
            "        ),\n",
            "        .Object {\n",
            "            child: .Scalar(\n",
            "                6\n",
            "            ),\n",
            "        },\n",
            "        .Nested(\n",
            "            .Scalar(\n",
            "                7\n",
            "            )\n",
            "        ),\n",
            "        .Unit,\n",
            "    ],\n",
            "    configured: env(\"PORT\", 8),\n",
            "}\n"
        )
    );
    let formatted_document = parse_document(&schema, &formatted)?;
    test_assert!(TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&formatted_document, ConfigFormatOptions::default(), out)
    })?);
    test_eq!(
        format_document(&formatted_document, ConfigFormatOptions::default())?,
        formatted
    );
    Ok(())
}

#[test]
fn formatter_recognizes_enum_variants_separated_from_the_dot() -> TestResult<()> {
    let schema = compile("enum Choice { Scalar(u8) } entry struct Root { choices: [Choice] }")?;
    let source = "{choices:[. Scalar(1),. /* between dot and variant */ Scalar(2)]}";
    let document = parse_document(&schema, source)?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_assert!(!TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&document, ConfigFormatOptions::default(), out)
    })?);
    test_eq!(
        formatted,
        concat!(
            "{\n",
            "    choices: [\n",
            "        . Scalar(\n",
            "            1\n",
            "        ),\n",
            "        . /* between dot and variant */ Scalar(\n",
            "            2\n",
            "        ),\n",
            "    ],\n",
            "}\n"
        )
    );
    let formatted_document = parse_document(&schema, &formatted)?;
    test_assert!(TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&formatted_document, ConfigFormatOptions::default(), out)
    })?);
    Ok(())
}

#[test]
fn formatter_removes_space_before_enum_payload_close_after_block_comment() -> TestResult<()> {
    let schema = compile("enum Choice { Scalar(u8) } entry struct Root { choice: Choice }")?;
    let document = parse_document(&schema, "{choice:.Scalar(1 /*note*/)}")?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_eq!(
        formatted,
        concat!(
            "{\n",
            "    choice: .Scalar(\n",
            "        1 /*note*/\n",
            "    ),\n",
            "}\n"
        )
    );
    let trailing_space = parse_document(
        &schema,
        "{\n    choice: .Scalar(\n        1 /*note*/ \n    ),\n}\n",
    )?;
    test_assert!(!TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&trailing_space, ConfigFormatOptions::default(), out)
    })?);
    let formatted_document = parse_document(&schema, &formatted)?;
    test_assert!(TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&formatted_document, ConfigFormatOptions::default(), out)
    })?);
    Ok(())
}

#[test]
fn formatter_expands_comment_only_empty_containers_without_commas() -> TestResult<()> {
    let schema = compile("entry struct Root { values: [u8], mapping: map<string, u8> }")?;
    let document = parse_document(
        &schema,
        "{values:[/* empty array */],mapping:{/* empty map */}}",
    )?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_eq!(
        formatted,
        concat!(
            "{\n",
            "    values: [\n",
            "        /* empty array */\n",
            "    ],\n",
            "    mapping: {\n",
            "        /* empty map */\n",
            "    },\n",
            "}\n"
        )
    );
    let reparsed = parse_document(&schema, &formatted)?;
    test_eq!(
        format_document(&reparsed, ConfigFormatOptions::default())?,
        formatted
    );
    Ok(())
}

#[test]
fn multiline_strings_are_opaque_to_formatting_and_document_edits() -> TestResult<()> {
    let schema = compile("entry struct Root { text: string, values: [u8], extra: u8 = 0 }")?;
    let block = "\"\"\"\n    [}, /* //, \\\"quoted\\\"\n    tail\n    \"\"\"";
    let source = format!("{{text: {block}, values: [1]}}");
    let mut document = parse_document(&schema, &source)?;
    let ValueKind::Structure(mut entries) = document.as_config_value().root().as_ref() else {
        return Err(TestFailure::new("expected a structure value"));
    };
    let text_entry = entries
        .find(|entry| entry.name() == Some("text"))
        .test_value()?;
    let ValueKind::String(decoded) = text_entry.value().as_ref() else {
        return Err(TestFailure::new("expected a string value"));
    };
    test_eq!(decoded, "[}, /* //, \"quoted\"\ntail");
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_assert!(formatted.contains(block));
    let formatted_document = parse_document(&schema, &formatted)?;
    test_assert!(TestOpeo::value(|out| {
        ConfigFormatter::is_formatted(&formatted_document, ConfigFormatOptions::default(), out)
    })?);

    let extra = ConfigPath::new().field("extra");
    let value = unsigned(7)?;
    let edit = ConfigEdit::InsertField {
        path: &extra,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(document.source().contains("extra: 7"));
    parse_document(&schema, document.source())?;
    Ok(())
}

#[test]
fn formatter_preserves_comments_and_crlf_while_ending_with_a_newline() -> TestResult<()> {
    let schema = compile("entry struct Root { first: u8, second: [u8] }")?;
    let source = "{/* leading */first:1,/* between */second:[/* item */2]}";
    let document = parse_document(&schema, source)?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_assert!(formatted.contains("/* leading */"));
    test_assert!(formatted.contains("/* between */"));
    test_assert!(formatted.contains("/* item */"));
    let formatted_document = parse_document(&schema, &formatted)?;
    test_eq!(
        format_document(&formatted_document, ConfigFormatOptions::default())?,
        formatted
    );

    let line_comments = "{ // root\nfirst:1, // first\nsecond:[2] // trailing\n}";
    let line_document = parse_document(&schema, line_comments)?;
    let formatted_lines = format_document(&line_document, ConfigFormatOptions::default())?;
    test_assert!(formatted_lines.contains("// root\n"));
    test_assert!(formatted_lines.contains("first: 1, // first\n"));
    test_assert!(formatted_lines.contains("], // trailing\n"));
    let formatted_line_document = parse_document(&schema, &formatted_lines)?;
    test_eq!(
        format_document(&formatted_line_document, ConfigFormatOptions::default())?,
        formatted_lines
    );

    let crlf = "{\r\nfirst:1,\r\nsecond:[],\r\n}";
    let crlf_document = parse_document(&schema, crlf)?;
    let formatted_crlf = format_document(&crlf_document, ConfigFormatOptions::default())?;
    test_assert!(formatted_crlf.contains("\r\n"));
    test_assert!(!formatted_crlf.replace("\r\n", "").contains('\n'));
    test_assert!(formatted_crlf.ends_with("}\r\n"));
    Ok(())
}

#[test]
fn formatter_scans_a_dense_comment_run_within_a_linear_execution_budget() -> TestResult<()> {
    let schema = compile("entry struct Root { value: u8 }")?;
    let comments = "/*x*/".repeat(512);
    let source = format!("{{value:1{comments},}}");
    let options =
        ConfigParseOptions::default().with_execution(ExecutionLimits::new(50_000, 16_777_216));
    let document = parse_document_with_options(&schema, &source, options)?;
    let formatted = format_document(&document, ConfigFormatOptions::default())?;
    test_eq!(formatted.matches("/*x*/").count(), 512);
    Ok(())
}

#[test]
fn formatter_keeps_root_comments_at_column_zero_and_removes_comment_tail_space() -> TestResult<()> {
    let schema = compile("entry struct Root { first: u8, second: [u8] }")?;
    let root_line_comment = "// note\n{first:1,second:[]}";
    let line_document = parse_document(&schema, root_line_comment)?;
    let formatted_line = format_document(&line_document, ConfigFormatOptions::default())?;
    test_eq!(
        formatted_line,
        "// note\n{\n    first: 1,\n    second: [],\n}\n"
    );

    let root_block_comment = "/* note */\n{first:1,second:[]}";
    let block_document = parse_document(&schema, root_block_comment)?;
    let formatted_block = format_document(&block_document, ConfigFormatOptions::default())?;
    test_eq!(
        formatted_block,
        "/* note */\n{\n    first: 1,\n    second: [],\n}\n"
    );

    let trailing_comment_schema = compile("entry struct Root { value: u8 }")?;
    let trailing_comment_document = parse_document(&trailing_comment_schema, "{value:1 /*note*/}")?;
    let formatted_trailing_comment =
        format_document(&trailing_comment_document, ConfigFormatOptions::default())?;
    test_eq!(formatted_trailing_comment, "{\n    value: 1, /*note*/\n}\n");
    let reparsed = parse_document(&trailing_comment_schema, &formatted_trailing_comment)?;
    test_eq!(
        format_document(&reparsed, ConfigFormatOptions::default())?,
        formatted_trailing_comment
    );
    Ok(())
}

#[test]
fn formatter_enforces_output_and_workspace_limits_without_returning_partial_text() -> TestResult<()>
{
    let schema = compile("entry struct Root { value: u8 }")?;
    let document = parse_document(&schema, "{value:1}")?;
    let output_error = TestOpeo::error(|out| {
        ConfigFormatter::format(
            &document,
            ConfigFormatOptions::default().with_max_output_bytes(1),
            out,
        )
    })?;
    test_eq!(
        output_error.kind(),
        ConfigFormatErrorKind::ResourceLimit(ResourceLimit::ConfigFormatOutputBytes)
    );

    let workspace_error = TestOpeo::error(|out| {
        ConfigFormatter::format(
            &document,
            ConfigFormatOptions::default().with_max_workspace_bytes(0),
            out,
        )
    })?;
    test_eq!(
        workspace_error.kind(),
        ConfigFormatErrorKind::ResourceLimit(ResourceLimit::FormattingWorkspaceBytes)
    );
    Ok(())
}

struct FailingEnvironment;

impl Environment for FailingEnvironment {
    fn read<'env, 'slot, 'borrow>(
        &'env mut self,
        _name: &str,
        _context: EnvironmentReadContext<'_>,
        out: Out<'slot, 'borrow, EnvironmentError>,
    ) -> OResult<'slot, Option<&'env [u8]>> {
        Err(out.fail(EnvironmentError::HostFailure))
    }
}

fn unsigned(value: u128) -> TestResult<ConfigValue> {
    let budget = TestOpeo::value(|out| {
        ExecutionBudget::new(ExecutionLimits::new(1_000_000, 1_000_000), out)
    })?;
    TestOpeo::value(|mut out| {
        let mut builder = ConfigValueBuilder::new(Some(&budget), out.reborrow())?;
        let root = builder.add_unsigned(value, ValueSource::RustValue, out.reborrow())?;
        builder.finish(root, out)
    })
}

fn text(value: &str) -> TestResult<ConfigValue> {
    let budget = TestOpeo::value(|out| {
        ExecutionBudget::new(ExecutionLimits::new(1_000_000, 1_000_000), out)
    })?;
    TestOpeo::value(|mut out| {
        let mut builder = ConfigValueBuilder::new(Some(&budget), out.reborrow())?;
        let root = builder.add_string(value, ValueSource::RustValue, out.reborrow())?;
        builder.finish(root, out)
    })
}

fn environment_text(name: &str, fallback: &str, value: &str) -> TestResult<ConfigValue> {
    let budget = TestOpeo::value(|out| {
        ExecutionBudget::new(ExecutionLimits::new(1_000_000, 1_000_000), out)
    })?;
    TestOpeo::value(|mut out| {
        let mut builder = ConfigValueBuilder::new(Some(&budget), out.reborrow())?;
        let root = builder.add_string(value, ValueSource::RustValue, out.reborrow())?;
        builder.add_environment_reference(
            &[root],
            name,
            Some(ValueScalar::String(fallback)),
            out.reborrow(),
        )?;
        builder.finish(root, out)
    })
}

fn float32(value: f32) -> TestResult<ConfigValue> {
    let budget = TestOpeo::value(|out| {
        ExecutionBudget::new(ExecutionLimits::new(1_000_000, 1_000_000), out)
    })?;
    TestOpeo::value(|mut out| {
        let mut builder = ConfigValueBuilder::new(Some(&budget), out.reborrow())?;
        let root = builder.add_float32(value, ValueSource::RustValue, out.reborrow())?;
        builder.finish(root, out)
    })
}

fn unsigned_array(first: u128, second: u128) -> TestResult<ConfigValue> {
    let budget = TestOpeo::value(|out| {
        ExecutionBudget::new(ExecutionLimits::new(1_000_000, 1_000_000), out)
    })?;
    TestOpeo::value(|mut out| {
        let mut builder = ConfigValueBuilder::new(Some(&budget), out.reborrow())?;
        let first = builder.add_unsigned(first, ValueSource::RustValue, out.reborrow())?;
        let second = builder.add_unsigned(second, ValueSource::RustValue, out.reborrow())?;
        let array = builder.add_array(&[first, second], ValueSource::RustValue, out.reborrow())?;
        builder.finish(array, out)
    })
}

#[test]
fn retained_source_round_trips_and_batch_replaces_only_value_spans() -> TestResult {
    let schema = compile("entry struct Root { port: u16, name: string }")?;
    let original = "{\r\n  port: 8080, // port comment\r\n  name: \"private-name\"\r\n}\r\n";
    let mut document = parse_document(&schema, original)?;
    let mut output = String::new();
    document.write_to(&mut output).test_value()?;
    test_eq!(output, original);
    test_assert!(!format!("{document:?}").contains("private-name"));

    let port = ConfigPath::new().field("port");
    let name = ConfigPath::new().field("name");
    let port_value = unsigned(9090)?;
    let name_value = text("updated")?;
    let replacements = [
        ConfigReplacement::new(&port, &port_value),
        ConfigReplacement::new(&name, &name_value),
    ];
    TestOpeo::value(|out| {
        document.replace_values(
            &replacements,
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;

    test_eq!(
        document.source(),
        "{\r\n  port: 9090, // port comment\r\n  name: \"updated\"\r\n}\r\n"
    );
    Ok(())
}

#[test]
fn pretty_value_encoding_does_not_spend_steps_for_empty_or_removal_batches() -> TestResult {
    let schema = compile("entry struct Root { note: string }")?;
    let note = "x".repeat(32_768);
    let source = format!("{{note: \"{note}\"}}");
    let parse_steps = minimum_parse_steps(&schema, &source)?;
    let mut empty_document = match parse_document_with_step_limit(&schema, &source, parse_steps) {
        TestOpeoOutcome::Value(document) => document,
        TestOpeoOutcome::Error(_) => {
            return Err(TestFailure::new(
                "document did not parse at its minimum step limit",
            ));
        }
    };
    let pretty = ConfigEditOptions::new().with_layout(TextLayout::Pretty);
    TestOpeo::value(|out| empty_document.replace_values(&[], pretty, &mut EmptyEnvironment, out))?;
    test_eq!(empty_document.source(), source);

    let schema = compile("entry struct Root { note: string, items: [u16] }")?;
    let source = format!("{{note: \"{note}\", items: [1, 2]}}");
    let parse_steps = minimum_parse_steps(&schema, &source)?;
    let max_steps = parse_steps
        .checked_mul(2)
        .and_then(|steps| steps.checked_add(4096))
        .ok_or_else(|| TestFailure::new("parse step limit overflowed"))?;
    let mut document = match parse_document_with_step_limit(&schema, &source, max_steps) {
        TestOpeoOutcome::Value(document) => document,
        TestOpeoOutcome::Error(_) => {
            return Err(TestFailure::new(
                "document did not parse at the derived step limit",
            ));
        }
    };
    let item = ConfigPath::new().field("items").index(0);
    TestOpeo::value(|out| {
        document.apply_edits(
            &[ConfigEdit::Remove { path: &item }],
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(document.source().ends_with("2]}"));
    Ok(())
}

#[test]
fn failed_batch_validation_preserves_document_source() -> TestResult {
    let schema = compile("entry struct Root { port: u16 }")?;
    let original = "{ port: 8080 }";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("port");
    let invalid = text("not-a-number")?;
    let replacement = unsigned(9000)?;
    let conflicts = [
        ConfigReplacement::new(&path, &replacement),
        ConfigReplacement::new(&path, &replacement),
    ];
    let conflict = TestOpeo::error(|out| {
        document.replace_values(
            &conflicts,
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(conflict.kind(), ConfigEditErrorKind::EditConflict);
    test_eq!(document.source(), original);

    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &invalid),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::ValidationFailed);
    test_eq!(document.source(), original);
    Ok(())
}

#[test]
fn enum_variant_restrictions_validate_document_edits_before_commit() -> TestResult {
    let schema = compile(
        "enum Mode { Fast, Safe, Legacy } entry struct Root { mode: Mode @variants(allow = [\"Fast\", \"Safe\"]) }",
    )?;
    let original = "{mode: .Fast}";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("mode");
    let accepted = Values::enumeration("Safe", Payload::Unit)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &accepted),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(document.source(), "{mode: .Safe}");

    let rejected = Values::enumeration("Legacy", Payload::Unit)?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &rejected),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::ValidationFailed);
    test_eq!(document.source(), "{mode: .Safe}");
    Ok(())
}

#[test]
fn environment_replacement_preserves_reference_and_rejects_unauthorized_name() -> TestResult {
    let schema = compile("entry struct Root { token: string @env(\"SERVICE_TOKEN\") }")?;
    let original = "{ token: \"initial\" }";
    let path = ConfigPath::new().field("token");
    let replacement = environment_text("SERVICE_TOKEN", "local-token", "provider-secret")?;
    let mut document = parse_document(&schema, original)?;

    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{ token: env(\"SERVICE_TOKEN\", \"local-token\") }"
    );
    test_assert!(!document.source().contains("provider-secret"));

    let invalid = environment_text("OTHER_TOKEN", "local-token", "provider-secret")?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &invalid),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::ValidationFailed);
    test_eq!(
        document.source(),
        "{ token: env(\"SERVICE_TOKEN\", \"local-token\") }"
    );

    Ok(())
}

#[test]
fn string_encoding_rejects_unrepresentable_control_characters_before_validation() -> TestResult {
    let schema = compile("entry struct Root { value: string }")?;
    let original = "{value: \"safe\"}";
    let path = ConfigPath::new().field("value");
    let mut document = parse_document(&schema, original)?;
    for invalid in ["nul\0value", "c1\u{0085}value"] {
        let replacement = text(invalid)?;
        let error = TestOpeo::error(|out| {
            document.set_value(
                ConfigReplacement::new(&path, &replacement),
                ConfigEditOptions::default(),
                &mut EmptyEnvironment,
                out,
            )
        })?;
        test_eq!(error.kind(), ConfigEditErrorKind::EncodingFailed);
        test_eq!(document.source(), original);
    }
    Ok(())
}

#[test]
fn validation_failure_does_not_expose_a_secret_source_value() -> TestResult {
    let schema = compile("entry struct Root { password: string @secret, port: u8 }")?;
    let original = "{password: \"do-not-expose-this\", port: 1}";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("port");
    let replacement = text("invalid")?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    let display = format!("{error}");
    let debug = format!("{error:?}");
    let source_debug = format!("{:?}", Error::source(&error));
    test_eq!(error.kind(), ConfigEditErrorKind::ValidationFailed);
    test_assert!(!display.contains("do-not-expose-this"));
    test_assert!(!debug.contains("do-not-expose-this"));
    test_assert!(!source_debug.contains("do-not-expose-this"));
    test_eq!(document.source(), original);
    Ok(())
}

#[test]
fn environment_provider_failure_rolls_back_the_edit() -> TestResult {
    let schema = compile(r#"entry struct Root { port: u8 @env("PORT"), label: string }"#)?;
    let original = "{port: env(\"PORT\", 1), label: \"before\"}";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("label");
    let replacement = text("after")?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut FailingEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::ValidationFailed);
    test_eq!(document.source(), original);
    Ok(())
}

#[test]
fn candidate_source_limit_is_enforced_before_document_commit() -> TestResult {
    let schema = compile("entry struct Root { value: u16 }")?;
    let original = "{value: 1}";
    let options = ConfigParseOptions::default()
        .with_config(ConfigLimits::default().with_max_source_bytes(original.len()));
    let mut document = parse_document_with_options(&schema, original, options)?;
    let path = ConfigPath::new().field("value");
    let replacement = unsigned(10_000)?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        error.kind(),
        ConfigEditErrorKind::ResourceLimit(ResourceLimit::SourceBytes)
    );
    test_eq!(document.source(), original);
    Ok(())
}

#[test]
fn pretty_replacement_uses_document_line_endings_and_preserves_unedited_source() -> TestResult {
    let schema = compile("entry struct Root { value: [u16], other: u16 }")?;
    let original = "{\r\n  value: [1, 2], // keep\r\n  other: 9\r\n}";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("value");
    let replacement = unsigned_array(5, 6)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{\r\n  value: [\r\n      5,\r\n      6,\r\n  ], // keep\r\n  other: 9\r\n}"
    );
    Ok(())
}

#[test]
fn pretty_newlines_follow_document_crlf_even_when_only_a_block_string_uses_it() -> TestResult {
    let schema = compile("entry struct Root { values: [u16], note: string }")?;
    let original = "{\n  values: [1],\n  note: \"\"\"\r\n    text\r\n  \"\"\",\n}";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("values");
    let replacement = unsigned_array(5, 6)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(
        document
            .source()
            .contains("values: [\r\n      5,\r\n      6,\r\n  ],")
    );
    test_assert!(
        document
            .source()
            .contains("note: \"\"\"\r\n    text\r\n  \"\"")
    );
    Ok(())
}

#[test]
fn pretty_replacement_counts_inline_parent_containers_after_physical_indent() -> TestResult {
    let schema =
        compile("struct Nested { value: [u16] } entry struct Root { nested: Nested, other: u16 }")?;
    let original = "{\n  nested: { value: [1, 2] },\n  other: 9\n}";
    let mut document = parse_document(&schema, original)?;
    let path = ConfigPath::new().field("nested").field("value");
    let replacement = unsigned_array(5, 6)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{\n  nested: { value: [\n          5,\n          6,\n      ] },\n  other: 9\n}"
    );
    Ok(())
}

#[test]
fn pretty_insertion_formats_new_value_without_reformatting_its_parent() -> TestResult {
    let schema = compile("entry struct Root { items: [[u16]] }")?;
    let original = "{\n  items: [\n    [1, 2],\n  ],\n}";
    let mut document = parse_document(&schema, original)?;
    let items = ConfigPath::new().field("items");
    let value = unsigned_array(3, 4)?;
    let edit = ConfigEdit::InsertArrayItem {
        container: &items,
        index: 1,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{\n  items: [\n    [1, 2],\n    [\n        3,\n        4,\n    ],\n  ],\n}"
    );
    Ok(())
}

#[test]
fn pretty_field_insertion_in_nested_empty_container_keeps_local_indent_depth() -> TestResult {
    let schema = compile(
        "struct Inner { value: u16 = 0 } struct Outer { inner: Inner } entry struct Root { outer: Outer }",
    )?;
    let original = "{\n  outer: {\n    inner: {\n    }\n  }\n}";
    let mut document = parse_document(&schema, original)?;
    let value_path = ConfigPath::new()
        .field("outer")
        .field("inner")
        .field("value");
    let value = unsigned(7)?;
    let edit = ConfigEdit::InsertField {
        path: &value_path,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{\n  outer: {\n    inner: {\n      value: 7\n    }\n  }\n}"
    );
    Ok(())
}

#[test]
fn pretty_empty_nested_container_ignores_block_string_body_when_inferring_indent() -> TestResult {
    let schema = compile(
        "struct Inner { value: u16 = 0 } struct Outer { note: string, inner: Inner } entry struct Root { outer: Outer }",
    )?;
    let original = concat!(
        "{\n",
        "  outer: {\n",
        "    note: \"\"\"\n",
        "x\n",
        "    \"\"\",\n",
        "    inner: {\n",
        "    }\n",
        "  }\n",
        "}",
    );
    let mut document = parse_document(&schema, original)?;
    let value_path = ConfigPath::new()
        .field("outer")
        .field("inner")
        .field("value");
    let value = unsigned(7)?;
    let edit = ConfigEdit::InsertField {
        path: &value_path,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        concat!(
            "{\n",
            "  outer: {\n",
            "    note: \"\"\"\n",
            "x\n",
            "    \"\"\",\n",
            "    inner: {\n",
            "      value: 7\n",
            "    }\n",
            "  }\n",
            "}",
        )
    );
    Ok(())
}

#[test]
fn pretty_insertion_keeps_local_boundary_newlines_and_document_value_newlines() -> TestResult {
    let schema = compile("entry struct Root { items: [[u16]], note: string }")?;
    let original = "{\n  items: [\n    [1, 2],\n  ],\n  note: \"\"\"\r\n    text\r\n  \"\"\",\n}";
    let mut document = parse_document(&schema, original)?;
    let items = ConfigPath::new().field("items");
    let value = unsigned_array(3, 4)?;
    let edit = ConfigEdit::InsertArrayItem {
        container: &items,
        index: 1,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(
        document
            .source()
            .contains("[1, 2],\n    [\r\n        3,\r\n        4,\r\n    ],\n  ]")
    );
    Ok(())
}

#[test]
fn pretty_optional_and_map_values_keep_transparent_layout_and_entry_order() -> TestResult {
    let schema =
        compile("entry struct Root { optional: option<[u16]>, mapping: map<string, u16> }")?;
    let mut document = parse_document(&schema, "{\n  optional: none,\n  mapping: {},\n}")?;
    let pretty = ConfigEditOptions::new().with_layout(TextLayout::Pretty);
    let optional_path = ConfigPath::new().field("optional");
    let optional = Values::some(unsigned_array(1, 2)?)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&optional_path, &optional),
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(
        document
            .source()
            .contains("  optional: [\n      1,\n      2,\n  ],")
    );

    let mapping_path = ConfigPath::new().field("mapping");
    let mapping = Values::map(vec![
        Values::named("z", unsigned(1)?),
        Values::named("a", unsigned(2)?),
    ])?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&mapping_path, &mapping),
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(
        document
            .source()
            .contains("  mapping: {\n      \"z\": 1,\n      \"a\": 2,\n  },")
    );
    Ok(())
}

#[test]
fn pretty_enum_payloads_use_multiline_groups_while_empty_and_environment_values_stay_inline()
-> TestResult {
    let schema = compile(
        "enum Choice { Unit, Single([u16]), Object { values: [u16] } } entry struct Root { choice: Choice, empty: [u16] }",
    )?;
    let original = "{\n  choice: .Unit,\n  empty: [1],\n}";
    let mut document = parse_document(&schema, original)?;
    let choice = ConfigPath::new().field("choice");
    let single = Values::enumeration("Single", Payload::Single(Box::new(unsigned_array(1, 2)?)))?;
    let pretty = ConfigEditOptions::new().with_layout(TextLayout::Pretty);
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&choice, &single),
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(
        document
            .source()
            .contains("  choice: .Single(\n      [\n          1,\n          2,\n      ]\n  ),")
    );

    let object = Values::enumeration(
        "Object",
        Payload::Structure(vec![Values::named("values", unsigned_array(3, 4)?)]),
    )?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&choice, &object),
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(document.source().contains(
        "  choice: .Object {\n      values: [\n          3,\n          4,\n      ],\n  },"
    ));

    let empty_path = ConfigPath::new().field("empty");
    let empty = Values::array(Vec::new())?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&empty_path, &empty),
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_assert!(document.source().contains("  empty: [],"));

    let environment_schema = compile("entry struct Root { source: string @env(\"MODE\") }")?;
    let mut environment_document = parse_document(&environment_schema, "{source: \"initial\"}")?;
    let source_path = ConfigPath::new().field("source");
    let environment = environment_text("MODE", "safe", "ignored")?;
    TestOpeo::value(|out| {
        environment_document.set_value(
            ConfigReplacement::new(&source_path, &environment),
            pretty,
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        environment_document.source(),
        "{source: env(\"MODE\", \"safe\")}"
    );
    Ok(())
}

#[test]
fn candidate_source_is_charged_to_constructed_text_before_parse() -> TestResult {
    let schema = compile("entry struct Root { value: u16 }")?;
    let original = "{value:1}";
    let limits = ConfigLimits::default().with_max_constructed_text_bytes(original.len() - 1);
    let options = ConfigParseOptions::default().with_config(limits);
    let mut document = parse_document_with_options(&schema, original, options)?;
    let path = ConfigPath::new().field("value");
    let replacement = unsigned(2)?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        error.kind(),
        ConfigEditErrorKind::ResourceLimit(ResourceLimit::ConfigTextBytes)
    );
    test_eq!(document.source(), original);
    Ok(())
}

#[test]
fn candidate_parser_resource_diagnostics_are_classified_and_preserved() -> TestResult {
    let schema = compile("entry struct Root { items: [u16] }")?;
    let options =
        ConfigParseOptions::default().with_config(ConfigLimits::default().with_max_value_nodes(2));
    let original = "{items:[]}";
    let mut document = parse_document_with_options(&schema, original, options)?;
    let path = ConfigPath::new().field("items");
    let replacement = unsigned_array(1, 2)?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        error.kind(),
        ConfigEditErrorKind::ResourceLimit(ResourceLimit::ConfigValueNodes)
    );
    test_assert!(error.validation_errors().is_some_and(|errors| {
        errors
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code() == DiagnosticCode::ConfigValueNodesLimitExceeded)
    }));
    test_eq!(document.source(), original);
    Ok(())
}

#[test]
fn defaulted_values_are_not_given_fabricated_source_spans() -> TestResult {
    let schema = compile("entry struct Root { port: u16 = 8080 }")?;
    let mut document = parse_document(&schema, "{}")?;
    let path = ConfigPath::new().field("port");
    let replacement = unsigned(9000)?;
    let error = TestOpeo::error(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::InvalidPath);
    test_eq!(document.source(), "{}");
    Ok(())
}

#[test]
fn float_and_anonymous_enum_paths_use_parser_metadata() -> TestResult {
    let schema =
        compile("enum Choice { Object { ratio: f32 } } entry struct Root { choice: Choice }")?;
    let mut document = parse_document(&schema, "{choice: .Object {ratio: 1.0}}")?;
    let path = ConfigPath::new()
        .field("choice")
        .variant("Object")
        .field("ratio");
    let value = float32(-0.0)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &value),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(document.source(), "{choice: .Object {ratio: -0.0}}");
    Ok(())
}

#[test]
fn writer_conflicts_and_failures_leave_document_and_target_unchanged() -> TestResult {
    let schema = compile("entry struct Root { port: u16 }")?;
    let original = "{port: 8080}";
    let mut document = parse_document(&schema, original)?;
    let mut writer = MemoryWriter {
        contents: Some(b"{port: 9000}".to_vec()),
        revision: 3,
        fail: false,
    };
    let expectation = document.source_expectation();
    let conflict = document.write_source("config", &mut writer, expectation);
    test_assert!(matches!(
        conflict,
        Err(SourceCommitError::Writer(MemoryWriteError::Conflict))
    ));
    test_eq!(document.source(), original);
    test_eq!(writer.contents.as_deref(), Some(b"{port: 9000}".as_slice()));

    writer.contents = Some(original.as_bytes().to_vec());
    writer.fail = true;
    let expectation = document.source_expectation();
    let failure = document.write_source("config", &mut writer, expectation);
    test_assert!(matches!(
        failure,
        Err(SourceCommitError::Writer(MemoryWriteError::Failed))
    ));
    test_eq!(document.source(), original);
    test_eq!(writer.contents.as_deref(), Some(original.as_bytes()));
    Ok(())
}

#[test]
fn successful_source_commit_advances_the_document_snapshot() -> TestResult {
    let schema = compile("entry struct Root { port: u16 }")?;
    let original = "{port: 1}";
    let mut document = parse_document(&schema, original)?;
    let mut writer = MemoryWriter {
        contents: Some(original.as_bytes().to_vec()),
        revision: 0,
        fail: false,
    };
    let path = ConfigPath::new().field("port");

    let replacement = unsigned(2)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    let expectation = document.source_expectation();
    let revision = document
        .write_source("config", &mut writer, expectation)
        .test_value()?;
    test_eq!(revision.value(), 1);
    test_eq!(writer.contents.as_deref(), Some(b"{port: 2}".as_slice()));

    let replacement = unsigned(3)?;
    TestOpeo::value(|out| {
        document.set_value(
            ConfigReplacement::new(&path, &replacement),
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    let expectation = document.source_expectation();
    let revision = document
        .write_source("config", &mut writer, expectation)
        .test_value()?;
    test_eq!(revision.value(), 2);
    test_eq!(writer.contents.as_deref(), Some(b"{port: 3}".as_slice()));
    Ok(())
}

#[test]
fn structural_edit_batch_inserts_fields_map_entries_and_array_items() -> TestResult {
    let schema =
        compile("entry struct Root { port: u16 = 8080, labels: map<string, u16>, items: [u16] }")?;
    let mut document = parse_document(&schema, "{labels: {\"one\":1}, items: [1, 2]}")?;
    let port = ConfigPath::new().field("port");
    let labels = ConfigPath::new().field("labels");
    let items = ConfigPath::new().field("items");
    let port_value = unsigned(9000)?;
    let label_value = unsigned(2)?;
    let item_value = unsigned(9)?;
    let edits = [
        ConfigEdit::InsertField {
            path: &port,
            value: &port_value,
        },
        ConfigEdit::InsertMapEntry {
            container: &labels,
            key: "ø",
            value: &label_value,
        },
        ConfigEdit::InsertArrayItem {
            container: &items,
            index: 1,
            value: &item_value,
        },
    ];
    TestOpeo::value(|out| {
        document.apply_edits(
            &edits,
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{labels: {\"one\":1, \"ø\":2}, items: [1, 9, 2], port: 9000}"
    );
    Ok(())
}

#[test]
fn source_document_reports_explicit_and_defaulted_paths() -> TestResult {
    let schema = compile("entry struct Root { value: u16 = 3, items: [u16] = [] }")?;
    let document = parse_document(&schema, "{items: []}")?;
    test_assert!(document.is_explicit(&ConfigPath::new().field("items")));
    test_assert!(!document.is_explicit(&ConfigPath::new().field("value")));
    Ok(())
}

#[test]
fn structural_edit_batch_can_remove_and_append_the_last_array_item() -> TestResult {
    struct RemovalAppendCase {
        source: &'static str,
        expected: &'static str,
        last_index: usize,
    }

    let schema = compile("entry struct Root { items: [u16] }")?;
    let items = ConfigPath::new().field("items");
    let value = unsigned(3)?;

    for case in [
        RemovalAppendCase {
            source: "{items:[1,2]}",
            expected: "{items:[1, 3]}",
            last_index: 1,
        },
        RemovalAppendCase {
            source: "{items:[1,2,]}",
            expected: "{items:[1, 3,]}",
            last_index: 1,
        },
        RemovalAppendCase {
            source: "{items: [1, 2 ]}",
            expected: "{items: [1, 3 ]}",
            last_index: 1,
        },
        RemovalAppendCase {
            source: "{items: [2 ]}",
            expected: "{items: [ 3 ]}",
            last_index: 0,
        },
        RemovalAppendCase {
            source: "{items: [\n  1,\n  2 \n]}",
            expected: "{items: [\n  1,\n  3 \n]}",
            last_index: 1,
        },
    ] {
        let mut document = parse_document(&schema, case.source)?;
        let last = items.clone().index(case.last_index);
        let edits = [
            ConfigEdit::Remove { path: &last },
            ConfigEdit::InsertArrayItem {
                container: &items,
                index: case.last_index + 1,
                value: &value,
            },
        ];
        TestOpeo::value(|out| {
            document.apply_edits(
                &edits,
                ConfigEditOptions::default(),
                &mut EmptyEnvironment,
                out,
            )
        })?;
        test_eq!(document.source(), case.expected);
    }
    Ok(())
}

#[test]
fn structural_edit_batch_can_remove_and_append_last_fields_and_map_entries() -> TestResult {
    let field_schema =
        compile("entry struct Root { first: u16, second: u16 = 2, third: u16 = 0 }")?;
    let field_source = "{first: 1, second: 2 }";
    let mut field_document = parse_document(&field_schema, field_source)?;
    let second = ConfigPath::new().field("second");
    let third = ConfigPath::new().field("third");
    let field_value = unsigned(3)?;
    let field_edits = [
        ConfigEdit::Remove { path: &second },
        ConfigEdit::InsertField {
            path: &third,
            value: &field_value,
        },
    ];
    TestOpeo::value(|out| {
        field_document.apply_edits(
            &field_edits,
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(field_document.source(), "{first: 1, third: 3 }");

    let map_schema = compile("entry struct Root { values: map<string, u16> }")?;
    let map_source = "{values: {\"a\": 1, \"b\": 2 }}";
    let mut map_document = parse_document(&map_schema, map_source)?;
    let values = ConfigPath::new().field("values");
    let second = values.clone().map_key("b");
    let map_value = unsigned(3)?;
    let map_edits = [
        ConfigEdit::Remove { path: &second },
        ConfigEdit::InsertMapEntry {
            container: &values,
            key: "c",
            value: &map_value,
        },
    ];
    TestOpeo::value(|out| {
        map_document.apply_edits(
            &map_edits,
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(map_document.source(), "{values: {\"a\": 1, \"c\": 3 }}");
    Ok(())
}

#[test]
fn inserted_map_keys_escape_quotes_and_backslashes() -> TestResult {
    let schema = compile("entry struct Root { values: map<string, u16> }")?;
    let mut document = parse_document(&schema, "{values: {}}")?;
    let values = ConfigPath::new().field("values");
    let replacement = unsigned(7)?;
    let edit = ConfigEdit::InsertMapEntry {
        container: &values,
        key: "quote\"and\\slash",
        value: &replacement,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{values: {\"quote\\\"and\\\\slash\": 7}}"
    );
    Ok(())
}

#[test]
fn map_entry_insertion_rejects_an_existing_key_without_changing_source() -> TestResult {
    let schema = compile("entry struct Root { values: map<string, u16> }")?;
    let source = "{values: {\"a\": 1, \"m\": 2, \"z\": 3}}";
    let mut document = parse_document(&schema, source)?;
    let values = ConfigPath::new().field("values");
    let value = unsigned(4)?;
    let edit = ConfigEdit::InsertMapEntry {
        container: &values,
        key: "m",
        value: &value,
    };
    let error = TestOpeo::error(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::EntryAlreadyExists);
    test_eq!(document.source(), source);
    Ok(())
}

#[test]
fn structural_insertions_follow_multiline_crlf_indentation() -> TestResult {
    let schema = compile("entry struct Root { port: u16 = 8080, items: [u16] }")?;
    let source = "{\r\n  items: [\r\n    1,\r\n    2,\r\n  ],\r\n}";
    let mut document = parse_document(&schema, source)?;
    let port = ConfigPath::new().field("port");
    let items = ConfigPath::new().field("items");
    let port_value = unsigned(9000)?;
    let item_value = unsigned(9)?;
    let edits = [
        ConfigEdit::InsertField {
            path: &port,
            value: &port_value,
        },
        ConfigEdit::InsertArrayItem {
            container: &items,
            index: 1,
            value: &item_value,
        },
    ];
    TestOpeo::value(|out| {
        document.apply_edits(
            &edits,
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        "{\r\n  items: [\r\n    1,\r\n    9,\r\n    2,\r\n  ],\r\n  port: 9000,\r\n}"
    );
    Ok(())
}

#[test]
fn structural_insertion_uses_the_nearest_multiline_item_layout() -> TestResult {
    let schema = compile("entry struct Root { first: u16, second: u16, third: u16 = 0 }")?;
    let mut document = parse_document(&schema, "{first:1,\n  second:2}")?;
    let third = ConfigPath::new().field("third");
    let value = unsigned(3)?;
    let edit = ConfigEdit::InsertField {
        path: &third,
        value: &value,
    };

    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(document.source(), "{first:1,\n  second:2,\n  third:3}");
    Ok(())
}

#[test]
fn outer_insertion_layout_ignores_block_string_line_endings() -> TestResult {
    let schema = compile("entry struct Root { note: string, values: [u16] = [] }")?;
    let source = concat!(
        "{\n",
        "  note: \"\"\"\r\n",
        "    first\r\n",
        "    second\r\n",
        "    \"\"\",\n",
        "}\n",
    );
    let mut document = parse_document(&schema, source)?;
    let values = ConfigPath::new().field("values");
    let value = unsigned_array(1, 2)?;
    let edit = ConfigEdit::InsertField {
        path: &values,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::new().with_layout(TextLayout::Pretty),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(
        document.source(),
        concat!(
            "{\n",
            "  note: \"\"\"\r\n",
            "    first\r\n",
            "    second\r\n",
            "    \"\"\",\n",
            "  values: [\r\n",
            "      1,\r\n",
            "      2,\r\n",
            "  ],\n",
            "}\n",
        )
    );
    Ok(())
}

#[test]
fn array_insertion_handles_empty_containers_and_composite_values() -> TestResult {
    let schema = compile("entry struct Root { items: [[u16]] }")?;
    let mut document = parse_document(&schema, "{items: []}")?;
    let items = ConfigPath::new().field("items");
    let value = unsigned_array(3, 4)?;
    let edit = ConfigEdit::InsertArrayItem {
        container: &items,
        index: 0,
        value: &value,
    };
    TestOpeo::value(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(document.source(), "{items: [[3, 4]]}");
    Ok(())
}

#[test]
fn removal_migrates_comments_and_keeps_the_remaining_document_valid() -> TestResult {
    let schema = compile("entry struct Root { first: u16, second: option<u16>, third: u16 }")?;
    let source = "{\n  first: 1, // before the removed field\n  second: 2, /* inside the removed field */\n  third: 3,\n}";
    let mut document = parse_document(&schema, source)?;
    let second = ConfigPath::new().field("second");
    TestOpeo::value(|out| document.remove(&second, &mut EmptyEnvironment, out))?;
    test_assert!(!document.source().contains("second"));
    test_assert!(document.source().contains("// before the removed field\n"));
    test_assert!(document.source().contains("/* inside the removed field */"));
    test_assert!(document.source().contains("third: 3"));
    Ok(())
}

#[test]
fn removal_preserves_comments_at_first_middle_and_last_positions() -> TestResult {
    let schema = compile(
        "entry struct Root { first: option<u16>, second: option<u16>, third: option<u16> }",
    )?;
    let source = "{\n  // before first\n  first: 1, /* after first */\n  /* before second */ second: 2, // after second\n  third: 3 // after third\n}";
    for field in ["first", "second", "third"] {
        let mut document = parse_document(&schema, source)?;
        let path = ConfigPath::new().field(field);
        TestOpeo::value(|out| document.remove(&path, &mut EmptyEnvironment, out))?;
        test_assert!(!document.source().contains(&format!("{field}:")));
        test_assert!(document.source().contains("// before first\n"));
        test_assert!(document.source().contains("/* after first */"));
        test_assert!(document.source().contains("/* before second */"));
        test_assert!(document.source().contains("// after second\n"));
        test_assert!(document.source().contains("// after third\n"));
    }
    Ok(())
}

#[test]
fn structural_edit_failures_leave_the_document_unchanged() -> TestResult {
    let schema = compile("entry struct Root { values: [u16] }")?;
    let original = "{values: [1]}";
    let mut document = parse_document(&schema, original)?;
    let values = ConfigPath::new().field("values");
    let value = unsigned(2)?;
    let edit = ConfigEdit::InsertArrayItem {
        container: &values,
        index: 2,
        value: &value,
    };
    let error = TestOpeo::error(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::InvalidPath);
    test_eq!(document.source(), original);

    let invalid = text("bad")?;
    let edit = ConfigEdit::InsertArrayItem {
        container: &values,
        index: 1,
        value: &invalid,
    };
    let error = TestOpeo::error(|out| {
        document.apply_edits(
            &[edit],
            ConfigEditOptions::default(),
            &mut EmptyEnvironment,
            out,
        )
    })?;
    test_eq!(error.kind(), ConfigEditErrorKind::ValidationFailed);
    test_eq!(document.source(), original);
    Ok(())
}
