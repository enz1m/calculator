use crate::engine::CalcError;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use serde::{Deserialize, Serialize};
use std::ops::{Add, Div, Mul, Neg, Sub};

pub(crate) const MAX_EXPRESSION_BYTES: usize = 1024;
const MAX_BITS: u64 = 3400;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum Number {
    Exact(BigRational),
    Approximate(f64),
}

impl Default for Number {
    fn default() -> Self {
        Self::integer(0)
    }
}

impl Number {
    pub(crate) fn integer(value: i32) -> Self {
        Self::Exact(BigRational::from_integer(value.into()))
    }

    pub(crate) fn parse(text: &str) -> Result<Self, CalcError> {
        let (mantissa, exponent) = match text.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => {
                let exponent = exponent.parse::<i32>().map_err(|error| {
                    use std::num::IntErrorKind;
                    match error.kind() {
                        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => CalcError::Domain,
                        _ => CalcError::Syntax,
                    }
                })?;
                (mantissa, exponent)
            }
            None => (text, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{whole}{fraction}");
        let coefficient = digits.parse::<BigInt>().map_err(|_| CalcError::Syntax)?;
        let scale = i64::from(exponent) - fraction.len() as i64;
        if scale.unsigned_abs() > MAX_EXPRESSION_BYTES as u64 * 2 {
            return Err(CalcError::Domain);
        }
        let power = BigInt::from(10).pow(scale.unsigned_abs() as u32);
        if scale >= 0 {
            Self::Exact(BigRational::from_integer(coefficient * power)).checked()
        } else {
            Self::Exact(BigRational::new(coefficient, power)).checked()
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        match self {
            Self::Exact(value) => {
                value.numer().bits() <= MAX_BITS
                    && value.denom().bits() <= MAX_BITS
                    && value.denom().is_positive()
            }
            Self::Approximate(value) => value.is_finite(),
        }
    }

    pub(crate) fn checked(self) -> Result<Self, CalcError> {
        if self.is_valid() {
            Ok(self)
        } else {
            Err(CalcError::Domain)
        }
    }

    fn as_float(&self) -> f64 {
        match self {
            Self::Exact(value) => value.to_f64().unwrap_or(f64::NAN),
            Self::Approximate(value) => *value,
        }
    }

    pub(crate) fn to_float(&self) -> Result<f64, CalcError> {
        let value = self.as_float();
        if value.is_finite() {
            Ok(value)
        } else {
            Err(CalcError::Domain)
        }
    }

    pub(crate) fn is_zero(&self) -> bool {
        match self {
            Self::Exact(value) => value.is_zero(),
            Self::Approximate(value) => *value == 0.0,
        }
    }

    pub(crate) fn abs(self) -> Self {
        match self {
            Self::Exact(value) => Self::Exact(value.abs()),
            Self::Approximate(value) => Self::Approximate(value.abs()),
        }
    }

    fn integer_value(&self) -> Option<i32> {
        match self {
            Self::Exact(value) if value.is_integer() => value.to_integer().to_i32(),
            Self::Approximate(value)
                if value.fract() == 0.0
                    && *value >= f64::from(i32::MIN)
                    && *value <= f64::from(i32::MAX) =>
            {
                Some(*value as i32)
            }
            _ => None,
        }
    }

    pub(crate) fn factorial(&self) -> Result<Self, CalcError> {
        let n = self
            .integer_value()
            .filter(|n| (0..=170).contains(n))
            .ok_or(CalcError::Domain)?;
        match self {
            Self::Exact(_) => {
                let product = (1..=n).fold(BigInt::one(), |value, factor| value * factor);
                Ok(Self::Exact(BigRational::from_integer(product)))
            }
            Self::Approximate(_) => Ok(Self::Approximate(
                (1..=n).fold(1.0, |value, factor| value * f64::from(factor)),
            )),
        }
    }

    pub(crate) fn pow(self, exponent: Self) -> Result<Self, CalcError> {
        if let (Self::Exact(base), Self::Exact(power)) = (&self, &exponent)
            && power.is_integer()
        {
            if base.is_zero() && power.is_negative() {
                return Err(CalcError::Domain);
            }
            if base.is_one() || (base.is_zero() && power.is_positive()) {
                return Ok(self);
            }
            if base.numer() == &-base.denom() {
                return Ok(Self::integer(if (power.numer() % 2_i32).is_zero() {
                    1
                } else {
                    -1
                }));
            }
            let n = exponent.integer_value().ok_or(CalcError::Domain)?;
            let bits = base
                .numer()
                .bits()
                .max(base.denom().bits())
                .saturating_sub(1);
            if bits * u64::from(n.unsigned_abs()) > MAX_BITS {
                return Err(CalcError::Domain);
            }
            return Self::Exact(base.pow(n)).checked();
        }
        Self::Approximate(self.to_float()?.powf(exponent.to_float()?)).checked()
    }

    pub(crate) fn sqrt(self) -> Result<Self, CalcError> {
        if let Self::Exact(value) = &self {
            if value.is_negative() {
                return Err(CalcError::Domain);
            }
            let numerator = value.numer().sqrt();
            let denominator = value.denom().sqrt();
            if &numerator * &numerator == *value.numer()
                && &denominator * &denominator == *value.denom()
            {
                return Ok(Self::Exact(BigRational::new(numerator, denominator)));
            }
        }
        Self::Approximate(self.to_float()?.sqrt()).checked()
    }

    pub(crate) fn degrees(&self) -> Self {
        match self {
            Self::Exact(value) => {
                let turn = BigRational::from_integer(360.into());
                let remainder = value % &turn;
                Self::Exact(if remainder.is_negative() {
                    remainder + turn
                } else {
                    remainder
                })
            }
            Self::Approximate(value) => Self::Approximate(value.rem_euclid(360.0)),
        }
    }

    pub(crate) fn exact_quarter(&self) -> Option<usize> {
        let quarter = self.clone() / Self::integer(90);
        match quarter {
            Self::Exact(_) => quarter.integer_value().map(|n| n as usize),
            Self::Approximate(_) => None,
        }
    }

    pub(crate) fn format(&self) -> String {
        match self {
            Self::Exact(value) if value.is_zero() => "0".into(),
            Self::Exact(value) => format_rational(value),
            Self::Approximate(value) => format!("≈{}", format_float(*value)),
        }
    }

    pub(crate) fn input(&self) -> String {
        match self {
            Self::Exact(value) => {
                let formatted = self.format();
                match (formatted.starts_with('≈'), value.is_integer()) {
                    (true, false) => format!("({value})"),
                    (true, true) => value.to_integer().to_string(),
                    (false, _) => formatted,
                }
            }
            Self::Approximate(value) => format!("≈{value:e}"),
        }
    }
}

macro_rules! number_op {
    ($trait:ident, $method:ident, $op:tt) => {
        impl $trait for Number {
            type Output = Self;

            fn $method(self, rhs: Self) -> Self {
                match (self, rhs) {
                    (Self::Exact(lhs), Self::Exact(rhs)) => Self::Exact(lhs $op rhs),
                    (lhs, rhs) => Self::Approximate(lhs.as_float() $op rhs.as_float()),
                }
            }
        }
    };
}

number_op!(Add, add, +);
number_op!(Sub, sub, -);
number_op!(Mul, mul, *);
number_op!(Div, div, /);

impl Neg for Number {
    type Output = Self;

    fn neg(self) -> Self {
        match self {
            Self::Exact(value) => Self::Exact(-value),
            Self::Approximate(value) => Self::Approximate(-value),
        }
    }
}

fn format_rational(value: &BigRational) -> String {
    let numerator = value.numer().abs();
    let denominator = value.denom();
    let sign = if value.is_negative() { "-" } else { "" };
    let ten = BigInt::from(10);
    let mut exponent =
        numerator.to_str_radix(10).len() as i32 - denominator.to_str_radix(10).len() as i32;
    let (mut leading, divisor) = if exponent < 0 {
        (
            &numerator * ten.pow(exponent.unsigned_abs()),
            denominator.clone(),
        )
    } else {
        (numerator, denominator * ten.pow(exponent as u32))
    };
    if leading < divisor {
        exponent -= 1;
        leading *= 10;
    }
    let scientific = !(-9..12).contains(&exponent);

    // Check whether the display can show every digit before rounding a projection.
    let scaled = &leading * ten.pow((MAX_EXPRESSION_BYTES - 1) as u32);
    if (&scaled % &divisor).is_zero() {
        let digits = (&scaled / &divisor).to_str_radix(10);
        let shown = decimal_digits(sign, digits.trim_end_matches('0'), exponent, scientific);
        if shown.len() <= MAX_EXPRESSION_BYTES {
            return shown;
        }
    }
    let precision = if scientific { 11 } else { 12 };
    leading *= ten.pow(precision - 1);
    let rounded = ((leading * 2_i32 + &divisor) / (&divisor * 2_i32)).to_str_radix(10);
    if rounded.len() > precision as usize {
        exponent += 1;
    }
    let shown = decimal_digits(sign, rounded.trim_end_matches('0'), exponent, scientific);
    format!("≈{shown}")
}

fn decimal_digits(sign: &str, digits: &str, exponent: i32, scientific: bool) -> String {
    if scientific {
        let (leading, fraction) = digits.split_at(1);
        return format!("{sign}{leading}.{fraction:0<10}e{exponent}");
    }
    if exponent < 0 {
        return format!("{sign}0.{}{digits}", "0".repeat((-exponent - 1) as usize));
    }
    let point = exponent as usize + 1;
    if point < digits.len() {
        let (leading, fraction) = digits.split_at(point);
        format!("{sign}{leading}.{fraction}")
    } else {
        format!("{sign}{digits}{}", "0".repeat(point - digits.len()))
    }
}

pub(crate) fn format_float(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.abs() >= 1e12 || value.abs() < 1e-9 {
        return format!("{value:.10e}");
    }
    let significant_places = 11 - value.abs().log10().floor() as i32;
    let places = significant_places.clamp(0, 20) as usize;
    let output = format!("{value:.places$}");
    if output.contains('.') {
        output.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        output
    }
}
