mod code;
pub use code::DiagnosticCode;

use typol_i18n::{Translator, t};
use u18n::RenderError;

/// A diagnostic context description composed of static identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiagnosticContextDescriptor {
    subsystem: &'static str,
    stage: &'static str,
    failure_point: &'static str,
}

impl DiagnosticContextDescriptor {
    pub const fn new(
        subsystem: &'static str,
        stage: &'static str,
        failure_point: &'static str,
    ) -> Self {
        Self {
            subsystem,
            stage,
            failure_point,
        }
    }

    pub const fn subsystem(self) -> &'static str {
        self.subsystem
    }

    pub const fn stage(self) -> &'static str {
        self.stage
    }

    pub const fn failure_point(self) -> &'static str {
        self.failure_point
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticObjectIdentifier {
    None,
    Id(u64),
    Index(usize),
    Range { start: usize, end: usize },
}

/// A compact context pointing to a static description with an optional bounded numeric object identifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiagnosticContext {
    descriptor: &'static DiagnosticContextDescriptor,
    object: DiagnosticObjectIdentifier,
}

impl DiagnosticContext {
    pub const fn new(descriptor: &'static DiagnosticContextDescriptor) -> Self {
        Self {
            descriptor,
            object: DiagnosticObjectIdentifier::None,
        }
    }

    pub const fn with_object_id(mut self, object_id: u64) -> Self {
        self.object = DiagnosticObjectIdentifier::Id(object_id);
        self
    }

    /// Retains an exact `usize` index for structured error queries.
    pub const fn with_object_index(mut self, object_index: usize) -> Self {
        self.object = DiagnosticObjectIdentifier::Index(object_index);
        self
    }

    /// Retains both `usize` endpoints of a range exactly.
    pub const fn with_object_range(mut self, start: usize, end: usize) -> Self {
        self.object = DiagnosticObjectIdentifier::Range { start, end };
        self
    }

    pub const fn subsystem(self) -> &'static str {
        self.descriptor.subsystem()
    }

    pub const fn stage(self) -> &'static str {
        self.descriptor.stage()
    }

    pub const fn failure_point(self) -> &'static str {
        self.descriptor.failure_point()
    }

    pub const fn object_id(self) -> Option<u64> {
        match self.object {
            DiagnosticObjectIdentifier::Id(object_id) => Some(object_id),
            DiagnosticObjectIdentifier::None
            | DiagnosticObjectIdentifier::Index(_)
            | DiagnosticObjectIdentifier::Range { .. } => None,
        }
    }

    pub const fn object_identifier(self) -> DiagnosticObjectIdentifier {
        self.object
    }

    pub(crate) const fn descriptor(self) -> &'static DiagnosticContextDescriptor {
        self.descriptor
    }

    /// Returns the exactly retained `usize` object index.
    pub const fn object_index(self) -> Option<usize> {
        match self.object {
            DiagnosticObjectIdentifier::Index(index) => Some(index),
            _ => None,
        }
    }

    /// Returns exactly retained range endpoints.
    pub const fn object_range(self) -> Option<(usize, usize)> {
        match self.object {
            DiagnosticObjectIdentifier::Range { start, end } => Some((start, end)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapacityExceeded {
    BudgetBookkeeping,
    SourceInput,
    DiagnosticPayload,
    SyntaxStorage,
    SchemaStorage,
    ConfigValue,
    ConfigDiagnostic,
    RegexCompilation,
    RegexExecution,
    EnvironmentCache,
    FormatOutput,
    ConfigEdit,
    HostSource,
    RustConversion,
    Codec,
}

impl CapacityExceeded {
    pub const fn from_diagnostic_code(code: DiagnosticCode) -> Option<Self> {
        match code {
            DiagnosticCode::BudgetCapacityExceeded => Some(Self::BudgetBookkeeping),
            DiagnosticCode::SourceInputCapacityExceeded => Some(Self::SourceInput),
            DiagnosticCode::DiagnosticPayloadCapacityExceeded => Some(Self::DiagnosticPayload),
            DiagnosticCode::SyntaxStorageCapacityExceeded => Some(Self::SyntaxStorage),
            DiagnosticCode::SchemaStorageCapacityExceeded => Some(Self::SchemaStorage),
            DiagnosticCode::ConfigValueCapacityExceeded => Some(Self::ConfigValue),
            DiagnosticCode::ConfigDiagnosticCapacityExceeded => Some(Self::ConfigDiagnostic),
            DiagnosticCode::RegexCompilationCapacityExceeded => Some(Self::RegexCompilation),
            DiagnosticCode::RegexExecutionCapacityExceeded => Some(Self::RegexExecution),
            DiagnosticCode::EnvironmentCacheCapacityExceeded => Some(Self::EnvironmentCache),
            DiagnosticCode::FormatOutputCapacityExceeded => Some(Self::FormatOutput),
            DiagnosticCode::ConfigEditCapacityExceeded => Some(Self::ConfigEdit),
            DiagnosticCode::HostSourceCapacityExceeded => Some(Self::HostSource),
            DiagnosticCode::RustConversionCapacityExceeded => Some(Self::RustConversion),
            DiagnosticCode::CodecCapacityExceeded => Some(Self::Codec),
            _ => None,
        }
    }

    pub const fn diagnostic_code(self) -> DiagnosticCode {
        match self {
            Self::BudgetBookkeeping => DiagnosticCode::BudgetCapacityExceeded,
            Self::SourceInput => DiagnosticCode::SourceInputCapacityExceeded,
            Self::DiagnosticPayload => DiagnosticCode::DiagnosticPayloadCapacityExceeded,
            Self::SyntaxStorage => DiagnosticCode::SyntaxStorageCapacityExceeded,
            Self::SchemaStorage => DiagnosticCode::SchemaStorageCapacityExceeded,
            Self::ConfigValue => DiagnosticCode::ConfigValueCapacityExceeded,
            Self::ConfigDiagnostic => DiagnosticCode::ConfigDiagnosticCapacityExceeded,
            Self::RegexCompilation => DiagnosticCode::RegexCompilationCapacityExceeded,
            Self::RegexExecution => DiagnosticCode::RegexExecutionCapacityExceeded,
            Self::EnvironmentCache => DiagnosticCode::EnvironmentCacheCapacityExceeded,
            Self::FormatOutput => DiagnosticCode::FormatOutputCapacityExceeded,
            Self::ConfigEdit => DiagnosticCode::ConfigEditCapacityExceeded,
            Self::HostSource => DiagnosticCode::HostSourceCapacityExceeded,
            Self::RustConversion => DiagnosticCode::RustConversionCapacityExceeded,
            Self::Codec => DiagnosticCode::CodecCapacityExceeded,
        }
    }

    pub fn emergency_message(self, translator: Translator) -> Result<&'static str, RenderError> {
        match self {
            Self::BudgetBookkeeping => t! {
                name: "diagnostic.emergency.budget_capacity_exceeded",
                locale: translator,
            },
            Self::SourceInput => t! {
                name: "diagnostic.emergency.source_input_capacity_exceeded",
                locale: translator,
            },
            Self::DiagnosticPayload => t! {
                name: "diagnostic.emergency.diagnostic_payload_capacity_exceeded",
                locale: translator,
            },
            Self::SyntaxStorage => t! {
                name: "diagnostic.emergency.syntax_storage_capacity_exceeded",
                locale: translator,
            },
            Self::SchemaStorage => t! {
                name: "diagnostic.emergency.schema_storage_capacity_exceeded",
                locale: translator,
            },
            Self::ConfigValue => t! {
                name: "diagnostic.emergency.config_value_capacity_exceeded",
                locale: translator,
            },
            Self::ConfigDiagnostic => t! {
                name: "diagnostic.emergency.config_diagnostic_capacity_exceeded",
                locale: translator,
            },
            Self::RegexCompilation => t! {
                name: "diagnostic.emergency.regex_compilation_capacity_exceeded",
                locale: translator,
            },
            Self::RegexExecution => t! {
                name: "diagnostic.emergency.regex_execution_capacity_exceeded",
                locale: translator,
            },
            Self::EnvironmentCache => t! {
                name: "diagnostic.emergency.environment_cache_capacity_exceeded",
                locale: translator,
            },
            Self::FormatOutput => t! {
                name: "diagnostic.emergency.format_output_capacity_exceeded",
                locale: translator,
            },
            Self::ConfigEdit => t! {
                name: "diagnostic.emergency.config_edit_capacity_exceeded",
                locale: translator,
            },
            Self::HostSource => t! {
                name: "diagnostic.emergency.host_source_capacity_exceeded",
                locale: translator,
            },
            Self::RustConversion => t! {
                name: "diagnostic.emergency.rust_conversion_capacity_exceeded",
                locale: translator,
            },
            Self::Codec => t! {
                name: "diagnostic.emergency.codec_capacity_exceeded",
                locale: translator,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InternalError {
    BudgetInvariantFailure(DiagnosticContext),
    SourceInputInvariantFailure(DiagnosticContext),
    SourceLocationInvariantFailure(DiagnosticContext),
    ValueStructureInvariantFailure(DiagnosticContext),
    SyntaxStorageInvariantFailure(DiagnosticContext),
    SchemaAstAccessInvariantFailure(DiagnosticContext),
    SchemaAccessInvariantFailure(DiagnosticContext),
    SchemaResolverInvariantFailure(DiagnosticContext),
    SchemaCompilationInvariantFailure(DiagnosticContext),
    ConfigParserInvariantFailure(DiagnosticContext),
    ConfigValueInvariantFailure(DiagnosticContext),
    ConfigValidationInvariantFailure(DiagnosticContext),
    EnvironmentInvariantFailure(DiagnosticContext),
    SecretPolicyInvariantFailure(DiagnosticContext),
    SemanticEvaluationInvariantFailure(DiagnosticContext),
    DefaultConstructionInvariantFailure(DiagnosticContext),
    ValueCopyInvariantFailure(DiagnosticContext),
    RegexCompilationInvariantFailure(DiagnosticContext),
    RegexExecutionInvariantFailure(DiagnosticContext),
    TypeBindingInvariantFailure(DiagnosticContext),
    RustConversionInvariantFailure(DiagnosticContext),
    ConfigEncodingInvariantFailure(DiagnosticContext),
    ConfigEditInvariantFailure(DiagnosticContext),
    ConfigIrInvariantFailure(DiagnosticContext),
    HostAdapterInvariantFailure(DiagnosticContext),
    DiagnosticCollectionInvariantFailure(DiagnosticContext),
    DiagnosticRenderingInvariantFailure(DiagnosticContext),
    SourceExcerptInvariantFailure(DiagnosticContext),
}

impl InternalError {
    pub(crate) const fn tag(self) -> usize {
        match self {
            Self::BudgetInvariantFailure(_) => 0,
            Self::SourceInputInvariantFailure(_) => 1,
            Self::SourceLocationInvariantFailure(_) => 2,
            Self::ValueStructureInvariantFailure(_) => 3,
            Self::SyntaxStorageInvariantFailure(_) => 4,
            Self::SchemaAstAccessInvariantFailure(_) => 5,
            Self::SchemaAccessInvariantFailure(_) => 6,
            Self::SchemaResolverInvariantFailure(_) => 7,
            Self::SchemaCompilationInvariantFailure(_) => 8,
            Self::ConfigParserInvariantFailure(_) => 9,
            Self::ConfigValueInvariantFailure(_) => 10,
            Self::ConfigValidationInvariantFailure(_) => 11,
            Self::EnvironmentInvariantFailure(_) => 12,
            Self::SecretPolicyInvariantFailure(_) => 13,
            Self::SemanticEvaluationInvariantFailure(_) => 14,
            Self::DefaultConstructionInvariantFailure(_) => 15,
            Self::ValueCopyInvariantFailure(_) => 16,
            Self::RegexCompilationInvariantFailure(_) => 17,
            Self::RegexExecutionInvariantFailure(_) => 18,
            Self::TypeBindingInvariantFailure(_) => 19,
            Self::RustConversionInvariantFailure(_) => 20,
            Self::ConfigEncodingInvariantFailure(_) => 21,
            Self::ConfigEditInvariantFailure(_) => 22,
            Self::ConfigIrInvariantFailure(_) => 23,
            Self::HostAdapterInvariantFailure(_) => 24,
            Self::DiagnosticCollectionInvariantFailure(_) => 25,
            Self::DiagnosticRenderingInvariantFailure(_) => 26,
            Self::SourceExcerptInvariantFailure(_) => 27,
        }
    }

    pub(crate) const fn from_tag(tag: usize, context: DiagnosticContext) -> Option<Self> {
        match tag {
            0 => Some(Self::BudgetInvariantFailure(context)),
            1 => Some(Self::SourceInputInvariantFailure(context)),
            2 => Some(Self::SourceLocationInvariantFailure(context)),
            3 => Some(Self::ValueStructureInvariantFailure(context)),
            4 => Some(Self::SyntaxStorageInvariantFailure(context)),
            5 => Some(Self::SchemaAstAccessInvariantFailure(context)),
            6 => Some(Self::SchemaAccessInvariantFailure(context)),
            7 => Some(Self::SchemaResolverInvariantFailure(context)),
            8 => Some(Self::SchemaCompilationInvariantFailure(context)),
            9 => Some(Self::ConfigParserInvariantFailure(context)),
            10 => Some(Self::ConfigValueInvariantFailure(context)),
            11 => Some(Self::ConfigValidationInvariantFailure(context)),
            12 => Some(Self::EnvironmentInvariantFailure(context)),
            13 => Some(Self::SecretPolicyInvariantFailure(context)),
            14 => Some(Self::SemanticEvaluationInvariantFailure(context)),
            15 => Some(Self::DefaultConstructionInvariantFailure(context)),
            16 => Some(Self::ValueCopyInvariantFailure(context)),
            17 => Some(Self::RegexCompilationInvariantFailure(context)),
            18 => Some(Self::RegexExecutionInvariantFailure(context)),
            19 => Some(Self::TypeBindingInvariantFailure(context)),
            20 => Some(Self::RustConversionInvariantFailure(context)),
            21 => Some(Self::ConfigEncodingInvariantFailure(context)),
            22 => Some(Self::ConfigEditInvariantFailure(context)),
            23 => Some(Self::ConfigIrInvariantFailure(context)),
            24 => Some(Self::HostAdapterInvariantFailure(context)),
            25 => Some(Self::DiagnosticCollectionInvariantFailure(context)),
            26 => Some(Self::DiagnosticRenderingInvariantFailure(context)),
            27 => Some(Self::SourceExcerptInvariantFailure(context)),
            _ => None,
        }
    }

    pub const fn from_diagnostic_code(
        code: DiagnosticCode,
        context: DiagnosticContext,
    ) -> Option<Self> {
        let Some(tag) = code.get().checked_sub(1000) else {
            return None;
        };
        if tag > 27 {
            return None;
        }
        Self::from_tag(tag as usize, context)
    }

    pub const fn context(self) -> DiagnosticContext {
        match self {
            Self::BudgetInvariantFailure(context) => context,
            Self::SourceInputInvariantFailure(context)
            | Self::SourceLocationInvariantFailure(context)
            | Self::ValueStructureInvariantFailure(context)
            | Self::SyntaxStorageInvariantFailure(context)
            | Self::SchemaAstAccessInvariantFailure(context)
            | Self::SchemaAccessInvariantFailure(context)
            | Self::SchemaResolverInvariantFailure(context)
            | Self::SchemaCompilationInvariantFailure(context)
            | Self::ConfigParserInvariantFailure(context)
            | Self::ConfigValueInvariantFailure(context)
            | Self::ConfigValidationInvariantFailure(context)
            | Self::EnvironmentInvariantFailure(context)
            | Self::SecretPolicyInvariantFailure(context)
            | Self::SemanticEvaluationInvariantFailure(context)
            | Self::DefaultConstructionInvariantFailure(context)
            | Self::ValueCopyInvariantFailure(context)
            | Self::RegexCompilationInvariantFailure(context)
            | Self::RegexExecutionInvariantFailure(context)
            | Self::TypeBindingInvariantFailure(context)
            | Self::RustConversionInvariantFailure(context)
            | Self::ConfigEncodingInvariantFailure(context)
            | Self::ConfigEditInvariantFailure(context)
            | Self::ConfigIrInvariantFailure(context)
            | Self::HostAdapterInvariantFailure(context)
            | Self::DiagnosticCollectionInvariantFailure(context)
            | Self::DiagnosticRenderingInvariantFailure(context)
            | Self::SourceExcerptInvariantFailure(context) => context,
        }
    }

    pub const fn diagnostic_code(self) -> DiagnosticCode {
        match self {
            Self::BudgetInvariantFailure(_) => DiagnosticCode::BudgetInvariantFailure,
            Self::SourceInputInvariantFailure(_) => DiagnosticCode::SourceInputInvariantFailure,
            Self::SourceLocationInvariantFailure(_) => {
                DiagnosticCode::SourceLocationInvariantFailure
            }
            Self::ValueStructureInvariantFailure(_) => {
                DiagnosticCode::ValueStructureInvariantFailure
            }
            Self::SyntaxStorageInvariantFailure(_) => DiagnosticCode::SyntaxStorageInvariantFailure,
            Self::SchemaAstAccessInvariantFailure(_) => {
                DiagnosticCode::SchemaAstAccessInvariantFailure
            }
            Self::SchemaAccessInvariantFailure(_) => DiagnosticCode::SchemaAccessInvariantFailure,
            Self::SchemaResolverInvariantFailure(_) => {
                DiagnosticCode::SchemaResolverInvariantFailure
            }
            Self::SchemaCompilationInvariantFailure(_) => {
                DiagnosticCode::SchemaCompilationInvariantFailure
            }
            Self::ConfigParserInvariantFailure(_) => DiagnosticCode::ConfigParserInvariantFailure,
            Self::ConfigValueInvariantFailure(_) => DiagnosticCode::ConfigValueInvariantFailure,
            Self::ConfigValidationInvariantFailure(_) => {
                DiagnosticCode::ConfigValidationInvariantFailure
            }
            Self::EnvironmentInvariantFailure(_) => DiagnosticCode::EnvironmentInvariantFailure,
            Self::SecretPolicyInvariantFailure(_) => DiagnosticCode::SecretPolicyInvariantFailure,
            Self::SemanticEvaluationInvariantFailure(_) => {
                DiagnosticCode::SemanticEvaluationInvariantFailure
            }
            Self::DefaultConstructionInvariantFailure(_) => {
                DiagnosticCode::DefaultConstructionInvariantFailure
            }
            Self::ValueCopyInvariantFailure(_) => DiagnosticCode::ValueCopyInvariantFailure,
            Self::RegexCompilationInvariantFailure(_) => {
                DiagnosticCode::RegexCompilationInvariantFailure
            }
            Self::RegexExecutionInvariantFailure(_) => {
                DiagnosticCode::RegexExecutionInvariantFailure
            }
            Self::TypeBindingInvariantFailure(_) => DiagnosticCode::TypeBindingInvariantFailure,
            Self::RustConversionInvariantFailure(_) => {
                DiagnosticCode::RustConversionInvariantFailure
            }
            Self::ConfigEncodingInvariantFailure(_) => {
                DiagnosticCode::ConfigEncodingInvariantFailure
            }
            Self::ConfigEditInvariantFailure(_) => DiagnosticCode::ConfigEditInvariantFailure,
            Self::ConfigIrInvariantFailure(_) => DiagnosticCode::ConfigIrInvariantFailure,
            Self::HostAdapterInvariantFailure(_) => DiagnosticCode::HostAdapterInvariantFailure,
            Self::DiagnosticCollectionInvariantFailure(_) => {
                DiagnosticCode::DiagnosticCollectionInvariantFailure
            }
            Self::DiagnosticRenderingInvariantFailure(_) => {
                DiagnosticCode::DiagnosticRenderingInvariantFailure
            }
            Self::SourceExcerptInvariantFailure(_) => DiagnosticCode::SourceExcerptInvariantFailure,
        }
    }

    pub fn emergency_message(self, translator: Translator) -> Result<&'static str, RenderError> {
        match self {
            Self::BudgetInvariantFailure(_) => t! {
                name: "diagnostic.emergency.budget_invariant_failure",
                locale: translator,
            },
            Self::SourceInputInvariantFailure(_) => t! {
                name: "diagnostic.emergency.source_input_invariant_failure",
                locale: translator,
            },
            Self::SourceLocationInvariantFailure(_) => t! {
                name: "diagnostic.emergency.source_location_invariant_failure",
                locale: translator,
            },
            Self::ValueStructureInvariantFailure(_) => t! {
                name: "diagnostic.emergency.value_structure_invariant_failure",
                locale: translator,
            },
            Self::SyntaxStorageInvariantFailure(_) => t! {
                name: "diagnostic.emergency.syntax_storage_invariant_failure",
                locale: translator,
            },
            Self::SchemaAstAccessInvariantFailure(_) => t! {
                name: "diagnostic.emergency.schema_ast_access_invariant_failure",
                locale: translator,
            },
            Self::SchemaAccessInvariantFailure(_) => t! {
                name: "diagnostic.emergency.schema_access_invariant_failure",
                locale: translator,
            },
            Self::SchemaResolverInvariantFailure(_) => t! {
                name: "diagnostic.emergency.schema_resolver_invariant_failure",
                locale: translator,
            },
            Self::SchemaCompilationInvariantFailure(_) => t! {
                name: "diagnostic.emergency.schema_compilation_invariant_failure",
                locale: translator,
            },
            Self::ConfigParserInvariantFailure(_) => t! {
                name: "diagnostic.emergency.config_parser_invariant_failure",
                locale: translator,
            },
            Self::ConfigValueInvariantFailure(_) => t! {
                name: "diagnostic.emergency.config_value_invariant_failure",
                locale: translator,
            },
            Self::ConfigValidationInvariantFailure(_) => t! {
                name: "diagnostic.emergency.config_validation_invariant_failure",
                locale: translator,
            },
            Self::EnvironmentInvariantFailure(_) => t! {
                name: "diagnostic.emergency.environment_invariant_failure",
                locale: translator,
            },
            Self::SecretPolicyInvariantFailure(_) => t! {
                name: "diagnostic.emergency.secret_policy_invariant_failure",
                locale: translator,
            },
            Self::SemanticEvaluationInvariantFailure(_) => t! {
                name: "diagnostic.emergency.semantic_evaluation_invariant_failure",
                locale: translator,
            },
            Self::DefaultConstructionInvariantFailure(_) => t! {
                name: "diagnostic.emergency.default_construction_invariant_failure",
                locale: translator,
            },
            Self::ValueCopyInvariantFailure(_) => t! {
                name: "diagnostic.emergency.value_copy_invariant_failure",
                locale: translator,
            },
            Self::RegexCompilationInvariantFailure(_) => t! {
                name: "diagnostic.emergency.regex_compilation_invariant_failure",
                locale: translator,
            },
            Self::RegexExecutionInvariantFailure(_) => t! {
                name: "diagnostic.emergency.regex_execution_invariant_failure",
                locale: translator,
            },
            Self::TypeBindingInvariantFailure(_) => t! {
                name: "diagnostic.emergency.type_binding_invariant_failure",
                locale: translator,
            },
            Self::RustConversionInvariantFailure(_) => t! {
                name: "diagnostic.emergency.rust_conversion_invariant_failure",
                locale: translator,
            },
            Self::ConfigEncodingInvariantFailure(_) => t! {
                name: "diagnostic.emergency.config_encoding_invariant_failure",
                locale: translator,
            },
            Self::ConfigEditInvariantFailure(_) => t! {
                name: "diagnostic.emergency.config_edit_invariant_failure",
                locale: translator,
            },
            Self::ConfigIrInvariantFailure(_) => t! {
                name: "diagnostic.emergency.config_ir_invariant_failure",
                locale: translator,
            },
            Self::HostAdapterInvariantFailure(_) => t! {
                name: "diagnostic.emergency.host_adapter_invariant_failure",
                locale: translator,
            },
            Self::DiagnosticCollectionInvariantFailure(_) => t! {
                name: "diagnostic.emergency.diagnostic_collection_invariant_failure",
                locale: translator,
            },
            Self::DiagnosticRenderingInvariantFailure(_) => t! {
                name: "diagnostic.emergency.diagnostic_rendering_invariant_failure",
                locale: translator,
            },
            Self::SourceExcerptInvariantFailure(_) => t! {
                name: "diagnostic.emergency.source_excerpt_invariant_failure",
                locale: translator,
            },
        }
    }
}
