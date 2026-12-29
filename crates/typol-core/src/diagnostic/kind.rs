use super::foundation::{DiagnosticCode, DiagnosticContext};
use core::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticStage {
    Input,
    ExecutionBudget,
    Lexing,
    Parsing,
    SchemaResolution,
    SchemaCompilation,
    ConfigurationDecoding,
    ConstraintValidation,
    Environment,
    TypeBinding,
    Conversion,
    Encoding,
    Formatting,
    HostIo,
    Internal,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct DiagnosticKind {
    id: &'static str,
    stage: DiagnosticStage,
}

impl DiagnosticStage {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::ExecutionBudget => "execution_budget",
            Self::Lexing => "lexing",
            Self::Parsing => "parsing",
            Self::SchemaResolution => "schema_resolution",
            Self::SchemaCompilation => "schema_compilation",
            Self::ConfigurationDecoding => "configuration_decoding",
            Self::ConstraintValidation => "constraint_validation",
            Self::Environment => "environment",
            Self::TypeBinding => "type_binding",
            Self::Conversion => "conversion",
            Self::Encoding => "encoding",
            Self::Formatting => "formatting",
            Self::HostIo => "host_io",
            Self::Internal => "internal",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticFieldStatus {
    NotApplicable,
    Available,
    Unavailable,
    Redacted,
}

impl DiagnosticKind {
    pub const fn new(id: &'static str, stage: DiagnosticStage) -> Self {
        Self { id, stage }
    }

    pub const fn id(self) -> &'static str {
        self.id
    }

    pub const fn stage(self) -> DiagnosticStage {
        self.stage
    }

    pub(super) fn custom(code: DiagnosticCode, context: Option<DiagnosticContext>) -> Self {
        Self::new(
            code.name(),
            context
                .map(stage_for_context)
                .unwrap_or_else(|| stage_for_code(code)),
        )
    }

    pub(super) fn emergency(code: DiagnosticCode, context: Option<DiagnosticContext>) -> Self {
        let failure_point = context.map(|context| context.failure_point());
        let (id, stage) = match (code, failure_point) {
            (DiagnosticCode::TypeBindingDepthLimitExceeded, Some("conversion-depth-limit")) => (
                "typol.binding.conversion_depth_exceeded",
                DiagnosticStage::TypeBinding,
            ),
            (DiagnosticCode::TypeBindingError, Some("recursive-rust-type")) => (
                "typol.binding.recursive_rust_type",
                DiagnosticStage::TypeBinding,
            ),
            (DiagnosticCode::TypeBindingError, Some("array-length-unrepresentable")) => (
                "typol.binding.array_length_unrepresentable",
                DiagnosticStage::TypeBinding,
            ),
            (DiagnosticCode::TypeBindingError, Some("schema-type-mismatch")) => {
                ("typol.binding.type_mismatch", DiagnosticStage::TypeBinding)
            }
            (DiagnosticCode::RustConversionError, _) => {
                ("typol.conversion.failed", DiagnosticStage::Conversion)
            }
            (DiagnosticCode::ConfigEncodingError, Some("secret-output-rejected")) => (
                "typol.encoding.secret_output_rejected",
                DiagnosticStage::Encoding,
            ),
            (DiagnosticCode::ConfigEncodingError, _) => {
                ("typol.encoding.unrepresentable", DiagnosticStage::Encoding)
            }
            (DiagnosticCode::SchemaContextMismatch, _) => (
                "typol.schema.root_context_mismatch",
                DiagnosticStage::SchemaCompilation,
            ),
            (DiagnosticCode::SchemaSessionFinished, _) => (
                "typol.schema.session_finished",
                DiagnosticStage::SchemaCompilation,
            ),
            _ => return Self::custom(code, context),
        };
        Self::new(id, stage)
    }
}

impl fmt::Debug for DiagnosticKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DiagnosticKind")
            .field("id", &self.id)
            .field("stage", &self.stage)
            .finish()
    }
}

const fn stage_for_code(code: DiagnosticCode) -> DiagnosticStage {
    match code {
        DiagnosticCode::SourceInputError => DiagnosticStage::Input,
        DiagnosticCode::SourceBytesLimitExceeded
        | DiagnosticCode::SourceInputCapacityExceeded
        | DiagnosticCode::SourceInputInvariantFailure
        | DiagnosticCode::SourceLocationInvariantFailure => DiagnosticStage::Input,
        DiagnosticCode::ExecutionStepsLimitExceeded
        | DiagnosticCode::WorkspaceBytesLimitExceeded
        | DiagnosticCode::BudgetCapacityExceeded
        | DiagnosticCode::BudgetInvariantFailure => DiagnosticStage::ExecutionBudget,
        DiagnosticCode::LexicalError => DiagnosticStage::Lexing,
        DiagnosticCode::SchemaSyntaxError
        | DiagnosticCode::ConfigSyntaxError
        | DiagnosticCode::SchemaParseDepthLimitExceeded
        | DiagnosticCode::TokenBytesLimitExceeded
        | DiagnosticCode::StringBytesLimitExceeded
        | DiagnosticCode::SchemaAstNodesLimitExceeded
        | DiagnosticCode::SyntaxStorageCapacityExceeded
        | DiagnosticCode::SyntaxStorageInvariantFailure
        | DiagnosticCode::ConfigParserInvariantFailure => DiagnosticStage::Parsing,
        DiagnosticCode::SchemaResolverError
        | DiagnosticCode::SchemaTotalBytesLimitExceeded
        | DiagnosticCode::SchemaSourceCountLimitExceeded
        | DiagnosticCode::SchemaImportDepthLimitExceeded
        | DiagnosticCode::SchemaResolverInvariantFailure => DiagnosticStage::SchemaResolution,
        DiagnosticCode::SchemaSemanticError
        | DiagnosticCode::SchemaContextMismatch
        | DiagnosticCode::SchemaSessionFinished
        | DiagnosticCode::RegexCompilationBudgetExceeded
        | DiagnosticCode::RegexPatternBytesLimitExceeded
        | DiagnosticCode::RegexNestingDepthLimitExceeded
        | DiagnosticCode::RegexInstructionCountLimitExceeded
        | DiagnosticCode::RegexCharacterRangesLimitExceeded
        | DiagnosticCode::RegexCompilationCapacityExceeded
        | DiagnosticCode::RegexCompilationInvariantFailure
        | DiagnosticCode::SchemaStorageCapacityExceeded
        | DiagnosticCode::SchemaAstAccessInvariantFailure
        | DiagnosticCode::SchemaAccessInvariantFailure
        | DiagnosticCode::SchemaCompilationInvariantFailure
        | DiagnosticCode::DefaultConstructionInvariantFailure => DiagnosticStage::SchemaCompilation,
        DiagnosticCode::ConfigValueError
        | DiagnosticCode::ConfigParseDepthLimitExceeded
        | DiagnosticCode::ConfigValueDepthLimitExceeded
        | DiagnosticCode::ConfigValueNodesLimitExceeded
        | DiagnosticCode::ConfigTextBytesLimitExceeded
        | DiagnosticCode::ConfigValueCapacityExceeded
        | DiagnosticCode::ConfigValueInvariantFailure
        | DiagnosticCode::ConfigEncodingInvariantFailure
        | DiagnosticCode::ConfigIrInvariantFailure => DiagnosticStage::ConfigurationDecoding,
        DiagnosticCode::ConfigValidationError
        | DiagnosticCode::ValidationTraversalLimitExceeded
        | DiagnosticCode::RegexExecutionStepsLimitExceeded
        | DiagnosticCode::RegexSearchStepsLimitExceeded
        | DiagnosticCode::RegexWorkspaceBytesLimitExceeded
        | DiagnosticCode::RegexScratchStatesLimitExceeded
        | DiagnosticCode::ConfigDiagnosticCapacityExceeded
        | DiagnosticCode::ConfigValidationInvariantFailure
        | DiagnosticCode::SemanticEvaluationInvariantFailure
        | DiagnosticCode::ValueCopyInvariantFailure
        | DiagnosticCode::RegexExecutionCapacityExceeded
        | DiagnosticCode::RegexExecutionInvariantFailure => DiagnosticStage::ConstraintValidation,
        DiagnosticCode::ConfigEnvironmentError
        | DiagnosticCode::EnvironmentEntriesLimitExceeded
        | DiagnosticCode::EnvironmentBytesLimitExceeded
        | DiagnosticCode::EnvironmentCacheCapacityExceeded
        | DiagnosticCode::EnvironmentInvariantFailure => DiagnosticStage::Environment,
        DiagnosticCode::TypeBindingError
        | DiagnosticCode::TypeBindingDepthLimitExceeded
        | DiagnosticCode::TypeBindingNodesLimitExceeded
        | DiagnosticCode::TypeBindingInvariantFailure => DiagnosticStage::TypeBinding,
        DiagnosticCode::RustConversionError
        | DiagnosticCode::RustConversionCapacityExceeded
        | DiagnosticCode::RustConversionInvariantFailure => DiagnosticStage::Conversion,
        DiagnosticCode::ConfigEncodingError | DiagnosticCode::CodecCapacityExceeded => {
            DiagnosticStage::Encoding
        }
        DiagnosticCode::SchemaFormatOutputBytesLimitExceeded
        | DiagnosticCode::ConfigFormatOutputBytesLimitExceeded
        | DiagnosticCode::FormattingWorkspaceBytesLimitExceeded
        | DiagnosticCode::FormattingNestingDepthLimitExceeded
        | DiagnosticCode::FormatOutputCapacityExceeded
        | DiagnosticCode::ConfigEditCapacityExceeded
        | DiagnosticCode::ConfigEditInvariantFailure
        | DiagnosticCode::DiagnosticRenderingInvariantFailure
        | DiagnosticCode::SourceExcerptInvariantFailure => DiagnosticStage::Formatting,
        DiagnosticCode::HostSourceCapacityExceeded
        | DiagnosticCode::HostAdapterInvariantFailure => DiagnosticStage::HostIo,
        DiagnosticCode::DiagnosticPayloadCapacityExceeded
        | DiagnosticCode::ValueStructureInvariantFailure
        | DiagnosticCode::SecretPolicyInvariantFailure
        | DiagnosticCode::DiagnosticCollectionInvariantFailure => DiagnosticStage::Internal,
        _ => DiagnosticStage::Internal,
    }
}

fn stage_for_context(context: DiagnosticContext) -> DiagnosticStage {
    match context.stage() {
        "input" | "source-input" => DiagnosticStage::Input,
        "lexing" | "lexer" => DiagnosticStage::Lexing,
        "parsing" | "parser" | "schema-parser" | "config-parser" => DiagnosticStage::Parsing,
        "schema-resolution" | "schema-resolver" | "schema-loader" => {
            DiagnosticStage::SchemaResolution
        }
        "schema-compilation" | "schema-compiler" | "regex-compile" => {
            DiagnosticStage::SchemaCompilation
        }
        "configuration-decoding" | "config-decoding" => DiagnosticStage::ConfigurationDecoding,
        "constraint-validation" | "validation" => DiagnosticStage::ConstraintValidation,
        "environment" => DiagnosticStage::Environment,
        "type-binding" => DiagnosticStage::TypeBinding,
        "conversion" => DiagnosticStage::Conversion,
        "encoding" => DiagnosticStage::Encoding,
        "formatting" | "document-formatting" | "schema-formatting" => DiagnosticStage::Formatting,
        "host-io" | "filesystem" | "source-writer" => DiagnosticStage::HostIo,
        _ => DiagnosticStage::Internal,
    }
}
