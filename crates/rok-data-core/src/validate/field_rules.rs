//! The field rules an input publishes for its API document (engine ADR
//! 0027, amended 2026-11-28): each rule a JSON Schema keyword can say, the
//! message the server answers when it fails, and the transforms that run
//! first.
//!
//! | Rule | Keyword |
//! |---|---|
//! | `length(min, max)`, `min_length`, `max_length`, `fixed_length` | `minLength` / `maxLength` (`minItems` / `maxItems` on an array) |
//! | `non_empty` | `minLength: 1` |
//! | `range(…)` | `minimum` / `maximum`, `exclusiveMinimum` / `exclusiveMaximum` |
//! | `email`, `uuid`, `ip(version = 4)`, `ip(version = 6)` | `format` |
//! | `one_of(values = […])` | `enum` |
//! | `starts_with`, `ends_with`, `alpha`, `alpha_numeric`, `ascii`, `hex_code`, `regex` | `pattern` |
//!
//! The rest stay on the server, where a form learns of them from the
//! validation failure: `iban`, `credit_card`, `jwt`, `coordinates`,
//! `mobile`, `postal_code`, `ulid`, `not_one_of`, `custom`, the
//! conditional rules, a field's rules under `when`, `validate_with` and the
//! database rules. So do `url`, which takes a value without a scheme that
//! `format: uri` refuses, and `ip` of either version, which no single
//! `format` names.

use super::Bound;

/// One field's rules as the API document states them.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldRules {
    /// The field's name on the wire.
    pub field: &'static str,
    /// Its rules, in declaration order.
    pub rules: Vec<FieldRule>,
    /// The transforms that run before them, in order: `trim`, `lowercase`.
    pub transforms: Vec<&'static str>,
}

/// A rule and the message the server answers when it fails.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldRule {
    /// What the rule holds the value to.
    pub keyword: Keyword,
    /// The server's message: the rule's own (`message = "…"`), or the
    /// built-in one.
    pub message: String,
}

/// What a rule holds a value to, as a JSON Schema keyword.
#[derive(Debug, Clone, PartialEq)]
pub enum Keyword {
    /// `minLength` (`minItems` on an array).
    MinLength(u64),
    /// `maxLength` (`maxItems` on an array).
    MaxLength(u64),
    /// `minimum`, or `exclusiveMinimum` for an exclusive bound.
    Minimum(Bound),
    /// `maximum`, or `exclusiveMaximum` for an exclusive bound.
    Maximum(Bound),
    /// `format`: `email`, `uuid`, `ipv4`, `ipv6`.
    Format(&'static str),
    /// `enum`: the values the field takes.
    Enum(Vec<&'static str>),
    /// `pattern`: an ECMA-262 regular expression.
    Pattern(&'static str),
}

impl Keyword {
    /// The keyword's name on a schema of an array (`array`) or of any
    /// other value: `minItems` or `minLength`, `exclusiveMinimum` or
    /// `minimum`, ….
    #[must_use]
    pub fn name(&self, array: bool) -> &'static str {
        match self {
            Keyword::MinLength(_) if array => "minItems",
            Keyword::MinLength(_) => "minLength",
            Keyword::MaxLength(_) if array => "maxItems",
            Keyword::MaxLength(_) => "maxLength",
            Keyword::Minimum(bound) if bound.exclusive => "exclusiveMinimum",
            Keyword::Minimum(_) => "minimum",
            Keyword::Maximum(bound) if bound.exclusive => "exclusiveMaximum",
            Keyword::Maximum(_) => "maximum",
            Keyword::Format(_) => "format",
            Keyword::Enum(_) => "enum",
            Keyword::Pattern(_) => "pattern",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_name_themselves_for_arrays_and_exclusive_bounds() {
        assert_eq!(Keyword::MinLength(1).name(false), "minLength");
        assert_eq!(Keyword::MinLength(1).name(true), "minItems");
        assert_eq!(Keyword::MaxLength(1).name(true), "maxItems");
        assert_eq!(
            Keyword::Minimum(Bound::exclusive(0.0)).name(false),
            "exclusiveMinimum"
        );
        assert_eq!(
            Keyword::Maximum(Bound::inclusive(9.0)).name(false),
            "maximum"
        );
    }
}
