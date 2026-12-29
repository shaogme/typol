use std::{
    env,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use typol_config::{
    ConfigLimits, ConfigParseOptions, ConfigParseRequest, ConfigParser, Environment,
    EnvironmentError, EnvironmentReadContext,
    opeo::{OResult, Out},
};
use typol_core::{
    DiagnosticCode, DiagnosticContext, ExecutionLimits, InternalError, Read, SliceSource,
    ValueKind, ValuePayloadView, ValueView, diagnostic_context,
};
use typol_policy::{ExcerptLimits, RegexOptions};
use typol_schema::{
    SchemaCompileOptions, SchemaCompiler, SchemaLimits, SchemaResolver, SchemaSource,
    SourceObserver,
};
use typol_semantic::CompiledSchema;
use typol_test_support::{
    TestCheck, TestExpect, TestExtract, TestFailure, TestOpeo, TestResult, test_assert, test_eq,
};

static ENVIRONMENT_TEST_INVARIANT: DiagnosticContext = diagnostic_context!(
    "typol-config-tests",
    "environment-provider",
    "injected-internal-failure",
);

struct NoHost;

impl Environment for NoHost {
    fn read<'env, 'slot, 'borrow>(
        &'env mut self,
        _: &str,
        _: EnvironmentReadContext<'_>,
        out: Out<'slot, 'borrow, EnvironmentError>,
    ) -> OResult<'slot, Option<&'env [u8]>> {
        Err(out.fail(EnvironmentError::Internal(
            InternalError::EnvironmentInvariantFailure(ENVIRONMENT_TEST_INVARIANT),
        )))
    }
}

fn compile(text: &str, limits: SchemaLimits) -> TestResult<CompiledSchema> {
    TestOpeo::outcome(|mut out| {
        let options = SchemaCompileOptions::new(limits);
        let source = SchemaSource::from_str(b"schema", text);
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

#[derive(Clone, Copy)]
enum Layer {
    Array,
    Map,
    Struct,
    Option,
    Single,
    Object,
}

struct Input {
    schema: String,
    prefix: String,
    suffix: String,
}

impl Input {
    fn new(layers: &[Layer], depth: usize) -> TestResult<Self> {
        let mut schema = String::from("struct Leaf { n: u8 } @assert(self.n > 0, \"leaf\")\n");
        let mut ty = String::from("Leaf");
        let mut opens = Vec::new();
        let mut closes = Vec::new();
        for index in 0..depth {
            let name = format!("N{index}");
            match *layers
                .get(index % layers.len())
                .test_expect("deep input requires at least one container layer")?
            {
                Layer::Array => {
                    ty = format!("[{ty}]");
                    opens.push("[");
                    closes.push("]");
                }
                Layer::Map => {
                    ty = format!("map<string, {ty}>");
                    opens.push("{\"key\":");
                    closes.push("}");
                }
                Layer::Struct => {
                    schema.push_str(&format!(
                        "struct {name} {{ child: {ty} }} @assert(true, \"branch\")\n"
                    ));
                    ty = name;
                    opens.push("{child:");
                    closes.push("}");
                }
                Layer::Option => {
                    ty = format!("option<[{ty}]>");
                    opens.push("[");
                    closes.push("]");
                }
                Layer::Single => {
                    schema.push_str(&format!("enum {name} {{ V({ty}) }}\n"));
                    ty = name;
                    opens.push(".V(");
                    closes.push(")");
                }
                Layer::Object => {
                    schema.push_str(&format!("enum {name} {{ V {{ child: {ty} }} }}\n"));
                    ty = name;
                    opens.push(".V{child:");
                    closes.push("}");
                }
            }
        }
        schema.push_str(&format!("entry struct Root {{ value: {ty}, tail: u8 }}"));
        Ok(Self {
            schema,
            prefix: opens.into_iter().rev().collect(),
            suffix: closes.into_iter().collect(),
        })
    }

    fn source(&self, leaf: &str, tail: &str) -> String {
        format!("{{value:{}{leaf}{},tail:{tail}}}", self.prefix, self.suffix)
    }
}

fn leaf_number(mut value: ValueView<'_>) -> TestResult<u128> {
    loop {
        match value.as_ref() {
            ValueKind::Structure(fields) => {
                let mut child = None;
                for field in fields {
                    match field.name().unwrap_or_default() {
                        "n" => {
                            let ValueKind::Unsigned(number) = field.value().as_ref() else {
                                return Err(TestFailure::new(
                                    "deep leaf value should be an unsigned integer",
                                ));
                            };
                            return Ok(number);
                        }
                        "tail" => {}
                        _ => child = Some(field.value()),
                    }
                }
                value = child.test_value()?;
            }
            ValueKind::Array(mut values) => value = values.next().test_value()?.value(),
            ValueKind::Map(mut entries) => value = entries.next().test_value()?.value(),
            ValueKind::Optional(Some(inner)) => value = inner,
            ValueKind::Enumeration {
                payload: ValuePayloadView::Single(inner),
                ..
            } => value = inner,
            ValueKind::Enumeration {
                payload: ValuePayloadView::Structure(mut fields),
                ..
            } => value = fields.next().test_value()?.value(),
            _ => {
                return Err(TestFailure::new(
                    "deep container shape does not match the test input",
                ));
            }
        }
    }
}

fn verify_deep_value(
    input: &Input,
    schema: &CompiledSchema,
    config_limits: ConfigLimits,
) -> TestResult<()> {
    let source = input.source("{n:1}", "2");
    let value = TestOpeo::outcome(|out| {
        ConfigParser::new(schema).parse(
            config_request(
                (&mut SliceSource::new(source.as_bytes()), "config"),
                &config_limits,
            ),
            &mut NoHost,
            out,
        )
    })
    .map(|value| value.into_config_value())
    .test_value()?;
    test_eq!(leaf_number(value.root())?, 1)?;
    drop(value);
    Ok(())
}

fn verify_deep_errors(
    input: &Input,
    schema: &CompiledSchema,
    depth: usize,
    config_limits: ConfigLimits,
) -> TestResult<()> {
    for (leaf, code) in [
        ("{n:999}", DiagnosticCode::ConfigValueError),
        ("{n:0}", DiagnosticCode::ConfigValidationError),
    ] {
        let source = input.source(leaf, if leaf == "{n:999}" { "999" } else { "2" });
        let errors = TestOpeo::outcome(|out| {
            ConfigParser::new(schema).parse(
                config_request(
                    (&mut SliceSource::new(source.as_bytes()), "config"),
                    &config_limits,
                ),
                &mut NoHost,
                out,
            )
        })
        .map(|value| value.into_config_value())
        .test_error()?;
        let first_error = TestCheck::item(errors.diagnostics(), 0)?;
        test_eq!(first_error.code(), code)?;
        if code == DiagnosticCode::ConfigValueError {
            test_eq!(errors.diagnostics().len(), 2)?;
            let second_error = TestCheck::item(errors.diagnostics(), 1)?;
            test_eq!(second_error.code(), code)?;
            test_eq!(
                second_error
                    .path()
                    .test_value()?
                    .segments()
                    .first()
                    .test_value()?
                    .as_field(),
                Some("tail")
            )?;
        } else {
            test_eq!(errors.diagnostics().len(), 1)?;
            let span = first_error.primary().test_value()?.span();
            test_eq!(source.get(span.start()..span.end()).test_value()?, "{n:0}")?;
            test_assert!(first_error.path().test_value()?.len() >= depth)?;
        }
    }

    let limited = config_limits.with_max_nesting_depth(depth);
    let source = input.source("{n:0}", "2");
    let errors = TestOpeo::outcome(|out| {
        ConfigParser::new(schema).parse(
            config_request(
                (&mut SliceSource::new(source.as_bytes()), "config"),
                &limited,
            ),
            &mut NoHost,
            out,
        )
    })
    .map(|value| value.into_config_value())
    .test_error()?;
    test_eq!(
        errors.diagnostics().last().test_value()?.code(),
        DiagnosticCode::ConfigValueDepthLimitExceeded
    )?;

    let truncated = format!("{{value:{}{{n:1", input.prefix);
    let errors = TestOpeo::outcome(|out| {
        ConfigParser::new(schema).parse(
            config_request(
                (&mut SliceSource::new(truncated.as_bytes()), "config"),
                &config_limits,
            ),
            &mut NoHost,
            out,
        )
    })
    .map(|value| value.into_config_value())
    .test_error()?;
    test_eq!(
        errors.diagnostics().last().test_value()?.code(),
        DiagnosticCode::ConfigSyntaxError
    )?;
    test_assert!(errors.diagnostics().iter().all(|error| {
        error.message().unwrap_or("diagnostic rendering failed") != "required field is missing"
    }))?;

    let mismatched = format!("{{value:{}{{n:1]", input.prefix);
    let errors = TestOpeo::outcome(|out| {
        ConfigParser::new(schema).parse(
            config_request(
                (&mut SliceSource::new(mismatched.as_bytes()), "config"),
                &config_limits,
            ),
            &mut NoHost,
            out,
        )
    })
    .map(|value| value.into_config_value())
    .test_error()?;
    test_eq!(
        errors.diagnostics().last().test_value()?.code(),
        DiagnosticCode::ConfigSyntaxError
    )?;
    Ok(())
}

fn run_layer_case(
    layers: &[Layer],
    depth: usize,
    schema_limits: SchemaLimits,
    config_limits: ConfigLimits,
) -> TestResult<()> {
    let input = Input::new(layers, depth)?;
    let schema = compile(&input.schema, schema_limits)?;
    verify_deep_value(&input, &schema, config_limits)?;
    verify_deep_errors(&input, &schema, depth, config_limits)?;
    drop(schema);
    Ok(())
}

#[test]
fn parser_stack_child() -> TestResult<()> {
    if env::var_os("TYPOL_PARSER_STACK_CHILD").is_none() {
        return Ok(());
    }
    thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| -> TestResult<()> {
            let depth = 4096;
            let mut schema_limits = SchemaLimits::default();
            schema_limits.set_max_nesting_depth(depth * 3 + 16);
            let mut config_limits = ConfigLimits::default();
            config_limits = config_limits.with_max_nesting_depth(depth * 3 + 16);
            for layers in [
                &[Layer::Array][..],
                &[Layer::Map],
                &[Layer::Struct],
                &[Layer::Option],
                &[Layer::Single],
                &[Layer::Object],
                &[
                    Layer::Array,
                    Layer::Map,
                    Layer::Struct,
                    Layer::Option,
                    Layer::Single,
                    Layer::Object,
                ],
            ] {
                run_layer_case(layers, depth, schema_limits, config_limits)?;
            }
            Ok(())
        })
        .test_value()?
        .join()
        .map_err(|_| TestFailure::new("deep-parser thread terminated unexpectedly"))?
}

#[test]
fn explicit_containers_and_deep_assertions_use_bounded_host_stack() -> TestResult<()> {
    let mut child = Command::new(env::current_exe().test_value()?)
        .args(["--exact", "parser_stack_child"])
        .env("TYPOL_PARSER_STACK_CHILD", "1")
        .stdout(Stdio::null())
        .spawn()
        .test_value()?;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = child.try_wait().test_value()? {
            test_assert!(status.success())?;
            return Ok(());
        }
        if Instant::now() >= deadline {
            let terminated = child.kill();
            let reaped = child.wait();
            terminated.test_value()?;
            reaped.test_value()?;
            return Err(TestFailure::new(
                "explicit-container parsing did not finish before the deadline",
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn explicit_container_depth_and_node_limits_accept_exact_boundaries() -> TestResult<()> {
    let depth = 12;
    for layer in [
        Layer::Array,
        Layer::Map,
        Layer::Struct,
        Layer::Option,
        Layer::Single,
        Layer::Object,
    ] {
        let input = Input::new(&[layer], depth)?;
        let source = input.source("{n:1}", "2");
        let schema = compile(&input.schema, SchemaLimits::default())?;
        let mut limits = ConfigLimits::default();
        let nesting = match layer {
            Layer::Option | Layer::Object => depth * 2 + 2,
            _ => depth + 2,
        };
        let nodes = match layer {
            Layer::Option | Layer::Map => depth * 2 + 4,
            _ => depth + 4,
        };
        limits = limits.with_max_nesting_depth(nesting);
        limits = limits.with_max_value_nodes(nodes);
        drop(
            TestOpeo::outcome(|out| {
                ConfigParser::new(&schema).parse(
                    config_request(
                        (&mut SliceSource::new(source.as_bytes()), "config"),
                        &limits,
                    ),
                    &mut NoHost,
                    out,
                )
            })
            .map(|value| value.into_config_value())
            .test_value()?,
        );
        for reduced in ["depth", "nodes"] {
            let mut limited = limits;
            if reduced == "depth" {
                limited = limited.with_max_nesting_depth(nesting - 1);
            } else {
                limited = limited.with_max_value_nodes(nodes - 1);
            }
            let errors = TestOpeo::outcome(|out| {
                ConfigParser::new(&schema).parse(
                    config_request(
                        (&mut SliceSource::new(source.as_bytes()), "config"),
                        &limited,
                    ),
                    &mut NoHost,
                    out,
                )
            })
            .map(|value| value.into_config_value())
            .test_error()?;
            test_eq!(
                errors.diagnostics().last().test_value()?.code(),
                if reduced == "depth" {
                    DiagnosticCode::ConfigValueDepthLimitExceeded
                } else {
                    DiagnosticCode::ConfigValueNodesLimitExceeded
                }
            )?;
        }
    }

    Ok(())
}

fn config_request<'a>(
    source: (&'a mut impl Read, &'a str),
    limits: &ConfigLimits,
) -> ConfigParseRequest<'a> {
    ConfigParseRequest::new(
        source.0,
        source.1,
        ConfigParseOptions::new(
            ExcerptLimits::default(),
            RegexOptions::default(),
            *limits,
            ExecutionLimits::new(1_000_000_000, 268_435_456),
        ),
    )
}
