use super::{Choice, ConversionTestSupport, Pair};
use crate::{
    BindingTestRoot as Root, BindingTestSupport,
    binding::ConversionErrorKind,
    binding_impl::TypedSchema,
    conversion::{Conversion, ConversionContext, ConversionValue},
    descriptor::{DescribeContext, TypeDescriptor, Typol},
    diagnostics::{CodecErrors, CodecStage},
    options::{BindOptions, ConversionLimits, WriteOptions},
    session::SessionBudget,
    test_support::{TestOpeo, TestValues},
    value::EnumPayload,
};
use opeo::{OResult, Out};
use typol_config::{ConfigParseOptions, ConfigParseRequest, EmptyEnvironment};
use typol_core::{ConfigValue, DiagnosticCode, InstancePath, PathSegment, SliceSource, ValueId};
use typol_model::BuiltinType;
use typol_test_support::{
    TestExpect, TestExtract, TestResult, test_verify as assert, test_verify_eq as assert_eq,
};

#[cfg(feature = "std")]
use std::collections::HashMap;

struct RejectingScalar;

#[derive(crate::Typol)]
#[typol(crate = "crate", trusted)]
struct SecretChild {
    reading: RejectingScalar,
}

impl Typol for RejectingScalar {
    fn describe<'slot, 'borrow>(
        context: &mut DescribeContext<'_>,
        out: Out<'slot, 'borrow, CodecErrors>,
    ) -> OResult<'slot, TypeDescriptor> {
        context.scalar::<Self>(BuiltinType::F32, context.depth(), out)
    }

    fn to_config_value<'slot>(
        &self,
        context: &mut ConversionContext<'_>,
        mut out: Out<'slot, '_, CodecErrors>,
    ) -> OResult<'slot, ValueId> {
        context.start::<Self>(out.reborrow())?;
        context.reject_with_path(out)
    }

    fn from_config_value<'slot>(
        _value: ConversionValue<'_>,
        context: &mut ConversionContext<'_>,
        mut out: Out<'slot, '_, CodecErrors>,
    ) -> OResult<'slot, Self> {
        context.start::<Self>(out.reborrow())?;
        context.reject_with_path(out)
    }
}

fn dynamic(value: ConfigValue) -> TestResult<ConfigValue> {
    ConversionTestSupport::dynamic(value)
}

fn decode_error<T: Typol>(
    binding: &TypedSchema<'_, T>,
    value: &ConfigValue,
    session: &SessionBudget,
    limits: ConversionLimits,
) -> TestResult<CodecErrors> {
    ConversionTestSupport::decode_error(binding, value, session, limits)
}

fn decode<T: Typol>(
    binding: &TypedSchema<'_, T>,
    value: &ConfigValue,
    session: &SessionBudget,
    limits: ConversionLimits,
) -> TestResult<T> {
    BindingTestSupport::codec_value(|out| Conversion::decode(binding, value, session, limits, out))
}

fn path_of(errors: &CodecErrors) -> TestResult<&InstancePath> {
    errors
        .diagnostics()
        .first()
        .and_then(|diagnostic| diagnostic.path())
        .test_expect("conversion errors should include the instance path")
}

fn assert_secret_path_is_redacted(
    errors: &CodecErrors,
    boundary: &str,
    hidden_segment: &str,
) -> TestResult {
    let diagnostic = errors
        .diagnostics()
        .first()
        .test_expect("conversion errors should have redacted diagnostics")?;
    assert_eq!(errors.stage(), CodecStage::Conversion);
    assert_eq!(diagnostic.message().test_value()?, "value is hidden");
    assert_eq!(path_of(errors)?.len(), 1);
    assert_eq!(
        path_of(errors)?
            .segments()
            .first()
            .and_then(PathSegment::as_field),
        Some(boundary)
    );
    let surfaces = format!("{errors} {errors:?} {diagnostic:?}");
    assert!(!surfaces.contains(hidden_segment));
    Ok(())
}

#[test]
fn nested_shape_mismatch_reports_field_and_array_index() -> TestResult {
    let schema = BindingTestSupport::compile("entry struct Root { value: [u8] }")?;
    let binding = BindingTestSupport::bind::<Root<Vec<u8>>>(&schema, BindOptions::default())?;
    let session = BindingTestSupport::codec_session()?;
    let input = dynamic(TestValues::array_unmetered(vec![
        TestValues::unsigned(1),
        TestValues::signed(2),
    ]))?;
    let errors = decode_error(&binding, &input, &session, ConversionLimits::default())?;
    let diagnostic = errors
        .diagnostics()
        .first()
        .test_expect("value shape errors should have diagnostics")?;

    assert_eq!(errors.stage(), CodecStage::Conversion);
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::ValueShapeMismatch)
    );
    assert_eq!(diagnostic.code(), DiagnosticCode::RustConversionError);
    let message = diagnostic.message().test_value()?;
    assert!(message.contains("expected: u8"));
    assert!(message.contains("actual: signed integer"));
    assert_eq!(path_of(&errors)?.len(), 2);
    assert_eq!(
        path_of(&errors)?
            .segments()
            .first()
            .and_then(PathSegment::as_field),
        Some("value")
    );
    assert_eq!(
        path_of(&errors)?
            .segments()
            .get(1)
            .and_then(PathSegment::as_index),
        Some(1)
    );
    Ok(())
}

#[test]
fn enum_payload_mismatch_reports_the_schema_variant() -> TestResult {
    let schema = BindingTestSupport::compile(ConversionTestSupport::enum_schema())?;
    let binding = BindingTestSupport::bind::<Root<Choice>>(&schema, BindOptions::default())?;
    let session = BindingTestSupport::codec_session()?;
    let input = dynamic(TestValues::enumeration_unmetered(
        "Number".into(),
        EnumPayload::unit(),
    ))?;
    let errors = decode_error(&binding, &input, &session, ConversionLimits::default())?;
    let diagnostic = errors
        .diagnostics()
        .first()
        .test_expect("enum payload errors should have diagnostics")?;

    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::EnumPayloadMismatch)
    );
    let message = diagnostic.message().test_value()?;
    assert!(message.contains("single-value payload"));
    assert!(message.contains("unit payload"));
    assert_eq!(path_of(&errors)?.len(), 2);
    assert_eq!(
        path_of(&errors)?
            .segments()
            .get(1)
            .and_then(PathSegment::as_enum_payload),
        Some("Number")
    );
    Ok(())
}

#[test]
fn missing_field_and_map_value_errors_do_not_echo_input_names_or_keys() -> TestResult {
    let schema = BindingTestSupport::compile(
        "struct Renamed { b: string, a: u8 } entry struct Root { value: Renamed }",
    )?;
    let binding = BindingTestSupport::bind::<Root<Pair>>(&schema, BindOptions::default())?;
    let session = BindingTestSupport::codec_session()?;
    let fields = TestOpeo::value(|out| {
        TestValues::try_structure(
            vec![
                TestValues::field("b".into(), TestValues::string_unmetered("ok".into())),
                TestValues::field("sensitive-input-name".into(), TestValues::unsigned(1)),
            ],
            out,
        )
    })?;
    let input = dynamic(fields)?;
    let errors = decode_error(&binding, &input, &session, ConversionLimits::default())?;
    let diagnostic = errors
        .diagnostics()
        .first()
        .test_expect("missing fields should have diagnostics")?;
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::MissingField)
    );
    assert_eq!(
        path_of(&errors)?
            .segments()
            .last()
            .and_then(PathSegment::as_field),
        Some("a")
    );
    assert!(
        !diagnostic
            .message()
            .test_value()?
            .contains("sensitive-input-name")
    );

    #[cfg(feature = "std")]
    {
        let map_schema =
            BindingTestSupport::compile("entry struct Root { value: map<string, u8> }")?;
        let map_binding = BindingTestSupport::bind::<Root<HashMap<String, u8>>>(
            &map_schema,
            BindOptions::default(),
        )?;
        let map_value = TestOpeo::value(|out| {
            TestValues::try_map(
                vec![TestValues::map_entry(
                    "api-secret-key".into(),
                    TestValues::string_unmetered("raw-secret-value".into()),
                )],
                out,
            )
        })?;
        let map_input = dynamic(map_value)?;
        let map_session = BindingTestSupport::codec_session()?;
        let map_errors = decode_error(
            &map_binding,
            &map_input,
            &map_session,
            ConversionLimits::default(),
        )?;
        let map_diagnostic = map_errors
            .diagnostics()
            .first()
            .test_expect("map value shape errors should have diagnostics")?;
        assert_eq!(
            map_errors.conversion_error_kind(),
            Some(ConversionErrorKind::ValueShapeMismatch)
        );
        assert_eq!(path_of(&map_errors)?.len(), 1);
        let message = map_diagnostic.message().test_value()?;
        assert!(!message.contains("api-secret-key"));
        assert!(!message.contains("raw-secret-value"));
        assert!(!map_errors.to_string().contains("api-secret-key"));
        assert!(!map_errors.to_string().contains("raw-secret-value"));
    }
    Ok(())
}

#[test]
fn typed_schema_conversion_redacts_secret_paths_in_both_directions() -> TestResult {
    let schema = BindingTestSupport::compile(
        "struct SecretChild { reading: f32 } entry struct Root { value: SecretChild @secret }",
    )?;
    let binding = BindingTestSupport::bind::<Root<SecretChild>>(&schema, BindOptions::default())?;
    let value = Root::new(SecretChild {
        reading: RejectingScalar,
    });
    let errors = BindingTestSupport::codec_error(|out| {
        binding.serialize_to_string(&value, WriteOptions::default(), out)
    })?;
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::Rejected)
    );
    assert_secret_path_is_redacted(&errors, "value", "reading")?;

    let mut source = SliceSource::new(b"{value: {reading: 1.0}}");
    let request = ConfigParseRequest::new(&mut source, "secret", ConfigParseOptions::default());
    let errors = BindingTestSupport::codec_error(|out| {
        binding.deserialize(
            request,
            &mut EmptyEnvironment,
            ConversionLimits::default(),
            out,
        )
    })?;
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::Rejected)
    );
    assert_secret_path_is_redacted(&errors, "value", "reading")
}

#[test]
fn secret_array_elements_and_enum_payloads_hide_dynamic_suffixes() -> TestResult {
    let scalar_schema = BindingTestSupport::compile("entry struct Root { value: f32 @secret }")?;
    let scalar_binding =
        BindingTestSupport::bind::<Root<f32>>(&scalar_schema, BindOptions::default())?;
    let errors = BindingTestSupport::codec_error(|out| {
        scalar_binding.serialize_to_string(&Root::new(f32::NAN), WriteOptions::default(), out)
    })?;
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::InvalidScalar)
    );
    assert_secret_path_is_redacted(&errors, "value", "non-finite floating-point value")?;

    let array_schema = BindingTestSupport::compile(
        "type SecretFloat = f32 @secret; entry struct Root { value: [SecretFloat] }",
    )?;
    let array_binding =
        BindingTestSupport::bind::<Root<Vec<f32>>>(&array_schema, BindOptions::default())?;
    let errors = BindingTestSupport::codec_error(|out| {
        array_binding.serialize_to_string(
            &Root::new(vec![1.0, f32::NAN]),
            WriteOptions::default(),
            out,
        )
    })?;
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::InvalidScalar)
    );
    assert_secret_path_is_redacted(&errors, "value", "[1]")?;

    let enum_schema = BindingTestSupport::compile(
        "enum Choice { Unit, Number(i128 @secret), Object { count: u8, name: string } } entry struct Root { value: Choice }",
    )?;
    let enum_binding =
        BindingTestSupport::bind::<Root<Choice>>(&enum_schema, BindOptions::default())?;
    let input = dynamic(TestValues::enumeration_unmetered(
        "Number".into(),
        EnumPayload::unit(),
    ))?;
    let session = BindingTestSupport::codec_session()?;
    let errors = decode_error(&enum_binding, &input, &session, ConversionLimits::default())?;
    assert_eq!(
        errors.conversion_error_kind(),
        Some(ConversionErrorKind::EnumPayloadMismatch)
    );
    assert_secret_path_is_redacted(&errors, "value", "Number")
}

#[test]
fn unordered_manual_field_slices_keep_name_checks() -> TestResult {
    let schema = BindingTestSupport::compile("entry struct Renamed { a: u8, b: string }")?;
    let binding = BindingTestSupport::bind::<Pair>(&schema, BindOptions::default())?;
    for names in [["b", "a"], ["a", "b"]] {
        let fields = names
            .into_iter()
            .map(|name| {
                TestValues::field(
                    name.into(),
                    if name == "a" {
                        TestValues::unsigned(42)
                    } else {
                        TestValues::string_unmetered("out-of-order".into())
                    },
                )
            })
            .collect();
        let value = TestOpeo::value(|out| TestValues::try_structure(fields, out))?;
        let session = BindingTestSupport::codec_session()?;
        assert_eq!(
            decode(&binding, &value, &session, ConversionLimits::default())?,
            Pair {
                first: 42,
                second: "out-of-order".into()
            }
        );
    }
    let value = TestOpeo::value(|out| {
        TestValues::try_structure(
            vec![
                TestValues::field("a".into(), TestValues::unsigned(42)),
                TestValues::field(
                    "unknown".into(),
                    TestValues::string_unmetered("error name".into()),
                ),
            ],
            out,
        )
    })?;
    let session = BindingTestSupport::codec_session()?;
    assert_eq!(
        BindingTestSupport::code(decode_error(
            &binding,
            &value,
            &session,
            ConversionLimits::default()
        )?)?,
        15
    );
    Ok(())
}
