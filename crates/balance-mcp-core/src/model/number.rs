use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::value::MapAccessDeserializer;
use serde::de::{Deserializer, MapAccess, Visitor};

/// A number in a model file: either fixed (`1.5`) or tunable
/// (`{ "value": 1.5, "bounds": [1, 2], "locked": false }`).
#[derive(Debug, Clone, PartialEq)]
pub struct Number {
    /// The current value.
    pub value: f64,
    /// Present only on tunable numbers.
    pub tuning: Option<Tuning>,
}

/// Limits on how a tunable number may be patched.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// Lowest and highest allowed value.
    pub bounds: Option<[f64; 2]>,
    /// Whether patches are refused.
    pub locked: bool,
}

impl Number {
    /// Describes what is wrong with the number, if anything.
    pub(crate) fn problem(&self) -> Option<String> {
        if !self.value.is_finite() {
            return Some("value must be finite".into());
        }
        let [low, high] = self.tuning.as_ref()?.bounds?;
        if low > high {
            Some(format!("bounds are reversed: {low} is above {high}"))
        } else if self.value < low || self.value > high {
            Some(format!(
                "value {} is outside its bounds [{low}, {high}]",
                self.value
            ))
        } else {
            None
        }
    }
}

/// A number that may be tuned.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "TunableNumber")]
struct Tunable {
    /// Current value.
    value: f64,
    /// Lowest and highest allowed value.
    bounds: Option<[f64; 2]>,
    /// Refuse patches.
    #[serde(default)]
    locked: bool,
}

impl JsonSchema for Number {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Number".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A fixed number, or a tunable one with its bounds.",
            "anyOf": [{ "type": "number" }, generator.subschema_for::<Tunable>()]
        })
    }
}

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct NumberVisitor;
        impl<'de> Visitor<'de> for NumberVisitor {
            type Value = Number;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a number or { \"value\": number, \"bounds\": [low, high] }")
            }
            fn visit_f64<E>(self, value: f64) -> Result<Number, E> {
                Ok(Number {
                    value,
                    tuning: None,
                })
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Number, E> {
                self.visit_f64(v as f64)
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Number, E> {
                self.visit_f64(v as f64)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Number, A::Error> {
                let t = Tunable::deserialize(MapAccessDeserializer::new(map))?;
                Ok(Number {
                    value: t.value,
                    tuning: Some(Tuning {
                        bounds: t.bounds,
                        locked: t.locked,
                    }),
                })
            }
        }
        d.deserialize_any(NumberVisitor)
    }
}
