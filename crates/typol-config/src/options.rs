use core::fmt;
use opeo::{OResult, Out};
use typol_core::{
    BudgetError, ExcerptLimits, ExecutionBudget, ExecutionLimits, Read, ResourceLimit,
};
use typol_i18n::{Language, Translator};
use typol_policy::{RegexOptions, ValueLimits};
use typol_syntax::{InputLimits, StreamLimits};

const MAX_DIAGNOSTIC_COUNT: usize = 1024;

/// Configuration-specific cumulative limits with finite defaults that hosts can tune.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigLimits {
    max_source_bytes: usize,
    max_diagnostics: usize,
    values: ValueLimits,
    max_environment_entries: usize,
    max_environment_bytes: usize,
    max_constructed_text_bytes: usize,
    max_display_name_bytes: usize,
}

impl ConfigLimits {
    /// Hard limit for diagnostics; larger requests are capped at this value.
    pub const fn maximum_diagnostic_count() -> usize {
        MAX_DIAGNOSTIC_COUNT
    }

    pub const fn max_source_bytes(&self) -> usize {
        self.max_source_bytes
    }

    pub const fn max_diagnostics(&self) -> usize {
        self.max_diagnostics
    }

    pub const fn values(&self) -> &ValueLimits {
        &self.values
    }

    pub const fn max_nesting_depth(&self) -> usize {
        self.values.max_nesting_depth()
    }

    pub const fn max_string_bytes(&self) -> usize {
        self.values.max_string_bytes()
    }

    pub const fn max_value_nodes(&self) -> usize {
        self.values.max_value_nodes()
    }

    pub const fn input_limits(&self) -> InputLimits {
        InputLimits::new(self.max_source_bytes, self.values.max_string_bytes())
    }

    pub const fn max_environment_entries(&self) -> usize {
        self.max_environment_entries
    }

    pub const fn max_environment_bytes(&self) -> usize {
        self.max_environment_bytes
    }

    pub const fn max_constructed_text_bytes(&self) -> usize {
        self.max_constructed_text_bytes
    }

    pub const fn max_display_name_bytes(&self) -> usize {
        self.max_display_name_bytes
    }

    pub const fn with_max_environment_entries(mut self, value: usize) -> Self {
        self.max_environment_entries = value;
        self
    }

    pub const fn with_max_source_bytes(mut self, value: usize) -> Self {
        self.max_source_bytes = value;
        self
    }

    pub const fn with_max_diagnostics(mut self, value: usize) -> Self {
        self.max_diagnostics = if value > Self::maximum_diagnostic_count() {
            Self::maximum_diagnostic_count()
        } else {
            value
        };
        self
    }

    pub const fn with_max_environment_bytes(mut self, value: usize) -> Self {
        self.max_environment_bytes = value;
        self
    }

    pub const fn with_max_constructed_text_bytes(mut self, value: usize) -> Self {
        self.max_constructed_text_bytes = value;
        self
    }

    pub const fn with_max_display_name_bytes(mut self, value: usize) -> Self {
        self.max_display_name_bytes = value;
        self
    }

    pub const fn with_max_nesting_depth(mut self, value: usize) -> Self {
        self.values = ValueLimits::new(
            value,
            self.values.max_string_bytes(),
            self.values.max_value_nodes(),
        );
        self
    }

    pub const fn with_max_string_bytes(mut self, value: usize) -> Self {
        self.values = ValueLimits::new(
            self.values.max_nesting_depth(),
            value,
            self.values.max_value_nodes(),
        );
        self
    }

    pub const fn with_max_value_nodes(mut self, value: usize) -> Self {
        self.values = ValueLimits::new(
            self.values.max_nesting_depth(),
            self.values.max_string_bytes(),
            value,
        );
        self
    }
}

impl Default for ConfigLimits {
    fn default() -> Self {
        Self {
            max_source_bytes: 1_048_576,
            max_diagnostics: 100,
            values: ValueLimits::default(),
            max_environment_entries: 1024,
            max_environment_bytes: 8_388_608,
            max_constructed_text_bytes: 16_777_216,
            max_display_name_bytes: 4096,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigParseOptions {
    excerpts: ExcerptLimits,
    regex: RegexOptions,
    config: ConfigLimits,
    execution: ExecutionLimits,
    stream: StreamLimits,
    translator: Translator,
}

impl ConfigParseOptions {
    pub const fn new(
        excerpts: ExcerptLimits,
        regex: RegexOptions,
        config: ConfigLimits,
        execution: ExecutionLimits,
    ) -> Self {
        Self {
            excerpts,
            regex,
            config,
            execution,
            stream: StreamLimits::default_limits(),
            translator: Translator::new(Language::English),
        }
    }

    pub const fn with_stream(mut self, stream: StreamLimits) -> Self {
        self.stream = stream;
        self
    }

    pub const fn with_excerpts(mut self, excerpts: ExcerptLimits) -> Self {
        self.excerpts = excerpts;
        self
    }

    pub const fn with_regex(mut self, regex: RegexOptions) -> Self {
        self.regex = regex;
        self
    }

    pub const fn with_config(mut self, config: ConfigLimits) -> Self {
        self.config = config;
        self
    }

    pub const fn with_execution(mut self, execution: ExecutionLimits) -> Self {
        self.execution = execution;
        self
    }

    pub const fn with_translator(mut self, translator: Translator) -> Self {
        self.translator = translator;
        self
    }

    pub const fn stream(&self) -> StreamLimits {
        self.stream
    }

    pub const fn excerpts(&self) -> &ExcerptLimits {
        &self.excerpts
    }

    pub const fn regex(&self) -> &RegexOptions {
        &self.regex
    }

    pub const fn config(&self) -> &ConfigLimits {
        &self.config
    }

    pub const fn execution(&self) -> &ExecutionLimits {
        &self.execution
    }

    pub const fn translator(&self) -> Translator {
        self.translator
    }
}

impl Default for ConfigParseOptions {
    fn default() -> Self {
        Self::new(
            ExcerptLimits::default(),
            RegexOptions::default(),
            ConfigLimits::default(),
            ExecutionLimits::new(16_777_216, 67_108_864),
        )
    }
}

/// Shared resource, configuration, and execution limits for external value normalization and validation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigValidationOptions {
    excerpts: ExcerptLimits,
    regex: RegexOptions,
    config: ConfigLimits,
    execution: ExecutionLimits,
    translator: Translator,
}

impl ConfigValidationOptions {
    pub const fn new(
        excerpts: ExcerptLimits,
        regex: RegexOptions,
        config: ConfigLimits,
        execution: ExecutionLimits,
    ) -> Self {
        Self {
            excerpts,
            regex,
            config,
            execution,
            translator: Translator::new(Language::English),
        }
    }

    pub const fn with_excerpts(mut self, excerpts: ExcerptLimits) -> Self {
        self.excerpts = excerpts;
        self
    }

    pub const fn with_regex(mut self, regex: RegexOptions) -> Self {
        self.regex = regex;
        self
    }

    pub const fn with_config(mut self, config: ConfigLimits) -> Self {
        self.config = config;
        self
    }

    pub const fn with_execution(mut self, execution: ExecutionLimits) -> Self {
        self.execution = execution;
        self
    }

    pub const fn with_translator(mut self, translator: Translator) -> Self {
        self.translator = translator;
        self
    }

    pub const fn excerpts(&self) -> &ExcerptLimits {
        &self.excerpts
    }

    pub const fn regex(&self) -> &RegexOptions {
        &self.regex
    }

    pub const fn config(&self) -> &ConfigLimits {
        &self.config
    }

    pub const fn execution(&self) -> &ExecutionLimits {
        &self.execution
    }

    pub const fn translator(&self) -> Translator {
        self.translator
    }
}

impl Default for ConfigValidationOptions {
    fn default() -> Self {
        Self::new(
            ExcerptLimits::default(),
            RegexOptions::default(),
            ConfigLimits::default(),
            ExecutionLimits::new(16_777_216, 67_108_864),
        )
    }
}

pub struct ConfigParseRequest<'input, R: Read + ?Sized = dyn Read + 'input> {
    input: &'input mut R,
    display_name: &'input str,
    options: ConfigParseOptions,
}

pub(crate) struct RequestParts<'input, R: Read + ?Sized = dyn Read + 'input> {
    pub(crate) input: &'input mut R,
    pub(crate) display_name: &'input str,
    pub(crate) options: ConfigParseOptions,
}

impl<'input, R: Read + ?Sized> ConfigParseRequest<'input, R> {
    pub fn new(
        input: &'input mut R,
        display_name: &'input str,
        options: ConfigParseOptions,
    ) -> Self {
        Self {
            input,
            display_name,
            options,
        }
    }

    pub const fn options(&self) -> &ConfigParseOptions {
        &self.options
    }

    pub(crate) const fn display_name(&self) -> &'input str {
        self.display_name
    }

    pub(crate) fn into_parts(self) -> RequestParts<'input, R> {
        RequestParts {
            input: self.input,
            display_name: self.display_name,
            options: self.options,
        }
    }
}

impl<R: Read + ?Sized> fmt::Debug for ConfigParseRequest<'_, R> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfigParseRequest")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

/// The cumulative environment-cache quota and shared text-construction balance belong to this config call.
pub(crate) struct ConfigBudget {
    limits: ConfigLimits,
    execution: ExecutionBudget,
    entries: usize,
    environment_bytes: usize,
}

impl ConfigBudget {
    pub(crate) fn new<'slot, E>(
        limits: ConfigLimits,
        execution: &ExecutionBudget,
        mut out: Out<'slot, '_, E>,
    ) -> OResult<'slot, Self>
    where
        E: From<BudgetError>,
    {
        let execution = execution.try_clone(out.reborrow())?;
        Ok(Self {
            limits,
            execution,
            entries: 0,
            environment_bytes: 0,
        })
    }

    pub(crate) fn environment_entry<'slot, 'borrow, E>(
        &mut self,
        out: Out<'slot, 'borrow, E>,
    ) -> OResult<'slot, ()>
    where
        E: From<BudgetError>,
    {
        let Some(entries) = self
            .entries
            .checked_add(1)
            .filter(|count| *count <= self.limits.max_environment_entries())
        else {
            return Err(out.fail(E::from(BudgetError::ResourceLimit(
                ResourceLimit::EnvironmentEntries,
            ))));
        };
        self.entries = entries;
        Ok(())
    }

    pub(crate) fn environment_bytes<'slot, 'borrow, E>(
        &mut self,
        bytes: usize,
        out: Out<'slot, 'borrow, E>,
    ) -> OResult<'slot, ()>
    where
        E: From<BudgetError>,
    {
        let Some(environment_bytes) = self
            .environment_bytes
            .checked_add(bytes)
            .filter(|count| *count <= self.limits.max_environment_bytes())
        else {
            return Err(out.fail(E::from(BudgetError::ResourceLimit(
                ResourceLimit::EnvironmentBytes,
            ))));
        };
        self.environment_bytes = environment_bytes;
        Ok(())
    }

    pub(crate) const fn execution(&self) -> &ExecutionBudget {
        &self.execution
    }

    pub(crate) const fn environment_bytes_remaining(&self) -> usize {
        self.limits
            .max_environment_bytes()
            .saturating_sub(self.environment_bytes)
    }

    pub(crate) fn construct_text<'slot, 'borrow, E>(
        execution: &ExecutionBudget,
        limits: ConfigLimits,
        bytes: usize,
        out: Out<'slot, 'borrow, E>,
    ) -> OResult<'slot, ()>
    where
        E: From<BudgetError>,
    {
        execution.construct_text(bytes, limits.max_constructed_text_bytes(), out)
    }
}

/// Call-level limits for validating a value tree without source text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigValidationRequest {
    options: ConfigValidationOptions,
}

impl ConfigValidationRequest {
    pub const fn new(options: ConfigValidationOptions) -> Self {
        Self { options }
    }

    pub const fn options(&self) -> &ConfigValidationOptions {
        &self.options
    }
}
