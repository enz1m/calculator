use crate::number::{MAX_EXPRESSION_BYTES, Number};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CalcError {
    Syntax,
    DivisionByZero,
    Domain,
    TooLong,
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::i18n::tr(match self {
            Self::Syntax => "Check the expression and parentheses",
            Self::DivisionByZero => "Cannot divide by zero",
            Self::Domain => "Result is outside the real number range",
            Self::TooLong => "Expression is too long or deeply nested",
        }))
    }
}

pub(crate) fn evaluate(
    input: &str,
    degrees: bool,
    answer: &Number,
    decimal: char,
) -> Result<Number, CalcError> {
    if input.len() > MAX_EXPRESSION_BYTES {
        return Err(CalcError::TooLong);
    }
    let normalized = input
        .replace(decimal, ".")
        .replace('≈', "~")
        .replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-")
        .replace('π', "pi");
    let mut parser = Parser {
        input: normalized.as_bytes(),
        pos: 0,
        depth: 0,
        degrees,
        answer,
    };
    let result = parser.expression(0)?;
    parser.spaces();
    if parser.pos != parser.input.len() {
        return Err(CalcError::Syntax);
    }
    Ok(result)
}

// Results within a few ulps of the operands' magnitude are binary rounding residue.
const RESIDUE: f64 = 4.0 * f64::EPSILON;

// Large angles keep their result: there the tolerance would swallow real values.
fn without_residue(value: f64, operand_scale: f64) -> f64 {
    let tolerance = operand_scale.abs() * RESIDUE;
    if tolerance < 1e-9 && value.abs() <= tolerance {
        0.0
    } else {
        value
    }
}

struct Operand {
    value: Number,
    percent: bool,
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
    depth: usize,
    degrees: bool,
    answer: &'a Number,
}
impl Parser<'_> {
    fn spaces(&mut self) {
        while self
            .input
            .get(self.pos)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.pos += 1;
        }
    }
    fn take(&mut self, byte: u8) -> bool {
        self.spaces();
        if self.input.get(self.pos) == Some(&byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expression(&mut self, minimum: u8) -> Result<Number, CalcError> {
        self.operand(minimum).map(|operand| operand.value)
    }
    fn operand(&mut self, minimum: u8) -> Result<Operand, CalcError> {
        self.depth += 1;
        if self.depth > 64 {
            return Err(CalcError::TooLong);
        }
        let (mut lhs, mut percent) = if self.take(b'-') {
            let operand = self.operand(5)?;
            (-operand.value, operand.percent)
        } else if self.take(b'+') {
            let operand = self.operand(5)?;
            (operand.value, operand.percent)
        } else if self.take(b'~') {
            let operand = self.operand(5)?;
            (
                Number::Approximate(operand.value.to_float()?),
                operand.percent,
            )
        } else if self.take(b'(') {
            let value = self.expression(0)?;
            if !self.take(b')') {
                return Err(CalcError::Syntax);
            }
            (value, false)
        } else {
            (self.atom()?, false)
        };
        loop {
            self.spaces();
            let Some(&operator) = self.input.get(self.pos) else {
                break;
            };
            if operator == b'%' || operator == b'!' {
                if 9 < minimum {
                    break;
                }
                self.pos += 1;
                percent = operator == b'%';
                lhs = if percent {
                    lhs / Number::integer(100)
                } else {
                    lhs.factorial()?
                }
                .checked()?;
                continue;
            }
            let implicit = operator == b'(' || operator.is_ascii_alphabetic();
            let operator = if implicit { b'*' } else { operator };
            let (left, right) = match operator {
                b'+' | b'-' => (1, 2),
                b'*' | b'/' => (3, 4),
                b'^' => (7, 6),
                _ => break,
            };
            if left < minimum {
                break;
            }
            if !implicit {
                self.pos += 1;
            }
            let rhs = self.operand(right)?;
            let rhs = match operator {
                b'+' | b'-' if rhs.percent => (lhs.clone() * rhs.value).checked()?,
                _ => rhs.value,
            };
            percent = false;
            lhs = match operator {
                b'+' => lhs + rhs,
                b'-' => lhs - rhs,
                b'*' => lhs * rhs,
                b'/' => {
                    if rhs.is_zero() {
                        return Err(CalcError::DivisionByZero);
                    }
                    lhs / rhs
                }
                b'^' => lhs.pow(rhs)?,
                _ => unreachable!(),
            }
            .checked()?;
        }
        self.depth -= 1;
        Ok(Operand {
            value: lhs,
            percent,
        })
    }
    fn atom(&mut self) -> Result<Number, CalcError> {
        self.spaces();
        let start = self.pos;
        if self.input.get(start).is_some_and(u8::is_ascii_alphabetic) {
            while self
                .input
                .get(self.pos)
                .is_some_and(u8::is_ascii_alphabetic)
            {
                self.pos += 1;
            }
            let name = &self.input[start..self.pos];
            match name {
                b"pi" => return Ok(Number::Approximate(std::f64::consts::PI)),
                b"e" => return Ok(Number::Approximate(std::f64::consts::E)),
                b"ans" => return Ok(self.answer.clone()),
                _ => {}
            }
            if !self.take(b'(') {
                return Err(CalcError::Syntax);
            }
            let x = self.expression(0)?;
            if !self.take(b')') {
                return Err(CalcError::Syntax);
            }
            match name {
                b"abs" => return Ok(x.abs()),
                b"sqrt" => return x.sqrt(),
                _ => {}
            }
            let angle = if self.degrees && matches!(name, b"sin" | b"cos" | b"tan") {
                let turn = x.degrees();
                if let Some(quarter) = turn.exact_quarter() {
                    let result = match name {
                        b"sin" => [0, 1, 0, -1][quarter],
                        b"cos" => [1, 0, -1, 0][quarter],
                        b"tan" if quarter % 2 == 0 => 0,
                        _ => return Err(CalcError::Domain),
                    };
                    return Ok(Number::integer(result));
                }
                turn.to_float()?.to_radians()
            } else {
                x.to_float()?
            };
            let value = match name {
                b"sin" => without_residue(angle.sin(), angle),
                b"cos" => without_residue(angle.cos(), angle),
                b"tan" => {
                    if angle.cos().abs() < 1e-14 {
                        return Err(CalcError::Domain);
                    }
                    without_residue(angle.tan(), angle)
                }
                b"asin" => {
                    let v = angle.asin();
                    if self.degrees { v.to_degrees() } else { v }
                }
                b"acos" => {
                    let v = angle.acos();
                    if self.degrees { v.to_degrees() } else { v }
                }
                b"atan" => {
                    let v = angle.atan();
                    if self.degrees { v.to_degrees() } else { v }
                }
                b"ln" => angle.ln(),
                b"log" => angle.log10(),
                b"exp" => angle.exp(),
                _ => return Err(CalcError::Syntax),
            };
            Number::Approximate(value).checked()
        } else {
            while self
                .input
                .get(self.pos)
                .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
            {
                self.pos += 1;
            }
            if self.input.get(self.pos) == Some(&b'e') || self.input.get(self.pos) == Some(&b'E') {
                self.pos += 1;
                if matches!(self.input.get(self.pos), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                while self.input.get(self.pos).is_some_and(u8::is_ascii_digit) {
                    self.pos += 1;
                }
            }
            let literal =
                std::str::from_utf8(&self.input[start..self.pos]).map_err(|_| CalcError::Syntax)?;
            Number::parse(literal)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{evaluate as evaluate_number, *};

    fn evaluate(input: &str, degrees: bool, answer: i32) -> Result<Number, CalcError> {
        evaluate_number(input, degrees, &Number::integer(answer), '.')
    }
    #[test]
    fn calculator_expression_contract() {
        for (input, expected) in [
            ("2+3*4", 14.0),
            ("(2+3)*4", 20.0),
            ("2(3+4)", 14.0),
            ("(2)(3)", 6.0),
            ("2^3^2", 512.0),
            ("-2^2", -4.0),
            ("2^-2", 0.25),
            ("5!", 120.0),
            ("200*15%", 30.0),
            ("sin(30)", 0.5),
            ("sqrt(81)+log(100)", 11.0),
            ("1e-3*1000", 1.0),
            ("ans+2", 9.0),
        ] {
            assert!(
                (evaluate(input, true, 7)
                    .expect(input)
                    .to_float()
                    .expect(input)
                    - expected)
                    .abs()
                    < 1e-10,
                "{input}"
            );
        }
        for (input, degrees, shown) in [
            ("0.1+0.2", true, "0.3"),
            ("0.1+0.2-0.3", true, "0"),
            ("sin(180)", true, "0"),
            ("cos(90)", true, "0"),
            ("cos(-180)", true, "-1"),
            ("tan(540)", true, "0"),
            ("sin(pi)", false, "≈0"),
            ("1.23456789012e-7", true, "0.000000123456789012"),
            ("sin(-1e-20)", true, "≈0"),
            ("123456789+0.000001-123456789", true, "0.000001"),
            ("1e-300+1e-300", true, "2.0000000000e-300"),
        ] {
            assert_eq!(
                evaluate(input, degrees, 0).expect(input).format(),
                shown,
                "{input}"
            );
        }
        assert!(
            (evaluate("sin(pi/2)", false, 0)
                .expect("radians")
                .to_float()
                .expect("finite")
                - 1.0)
                .abs()
                < 1e-10
        );
        assert!(
            evaluate("sin(1e20)", false, 0)
                .expect("radians")
                .to_float()
                .expect("finite")
                .abs()
                > 0.1
        );
    }
    #[test]
    fn exact_arithmetic_preserves_integer_units_and_decimal_digits() {
        for (input, shown) in [
            ("1234567890123456 − 1234567890123455", "1"),
            ("9007199254740993 − 9007199254740992", "1"),
            ("9007199254740993", "9.007199254740993e15"),
            ("0.1+0.2", "0.3"),
            ("1/3*3", "1"),
            ("2^53+1-2^53", "1"),
            ("abs(-9007199254740993)-9007199254740992", "1"),
            ("sqrt(0.0625)", "0.25"),
            ("2^53", "9.007199254740992e15"),
        ] {
            let value = evaluate(input, true, 0).expect(input);
            assert!(matches!(value, Number::Exact(_)), "{input}");
            assert_eq!(value.format(), shown, "{input}");
            assert_eq!(evaluate(shown, true, 0), Ok(value), "{input}");
        }
    }

    #[test]
    fn approximate_displays_are_marked_and_can_be_reentered() {
        for (input, shown) in [
            ("sqrt(2)", "≈1.41421356237"),
            ("ln(2)", "≈0.69314718056"),
            ("1/3", "≈0.333333333333"),
            ("2^0.5", "≈1.41421356237"),
            ("2^64", "≈1.8446744074e19"),
            ("100!", "≈9.3326215444e157"),
            ("2^-100", "≈7.8886090522e-31"),
        ] {
            assert_eq!(evaluate(input, true, 0).expect(input).format(), shown);
            assert_eq!(evaluate(shown, true, 0).expect(shown).format(), shown);
        }
    }

    #[test]
    fn percent_after_addition_or_subtraction_scales_the_left_operand() {
        for (input, shown) in [
            ("50+10%", "55"),
            ("50−10%", "45"),
            ("200-25%", "150"),
            ("100+10%+10%", "121"),
            ("100+10%-10%", "99"),
            ("50+-10%", "45"),
            ("50×10%", "5"),
            ("50÷10%", "500"),
            ("10%", "0.1"),
            ("50+2*10%", "50.2"),
            ("50+(10%)", "50.1"),
            ("50+300%!", "56"),
            ("2*(50+10%)", "110"),
            ("3+50+10%", "58.3"),
        ] {
            assert_eq!(
                evaluate(input, true, 0).expect(input).format(),
                shown,
                "{input}"
            );
        }
    }
    #[test]
    fn calculator_rejects_invalid_and_unbounded_input() {
        assert_eq!(evaluate("1/0", true, 0), Err(CalcError::DivisionByZero));
        for expression in [
            "sqrt(-1)", "ln(0)", "171!", "2.5!", "tan(90)", "tan(-90)", "10^10000",
        ] {
            assert_eq!(evaluate(expression, true, 0), Err(CalcError::Domain));
        }
        for expression in ["", "2+", "(2", "2)", "garbage(2)", "1..2", "2 3"] {
            assert_eq!(evaluate(expression, true, 0), Err(CalcError::Syntax));
        }
        assert_eq!(evaluate(&"(".repeat(70), true, 0), Err(CalcError::TooLong));
        assert_eq!(
            evaluate(&"1".repeat(1025), true, 0),
            Err(CalcError::TooLong)
        );
    }
}
