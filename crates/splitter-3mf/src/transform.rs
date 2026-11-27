//! Affine transform in the 3MF notation.

use crate::error::{Error, Result};

/// 3×4 matrix as written in 3MF (`m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32`):
/// row-vector convention, the last three numbers are the translation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform(pub [f64; 12]);

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform = Transform([1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.]);

    pub fn translation(t: [f64; 3]) -> Self {
        Transform([1., 0., 0., 0., 1., 0., 0., 0., 1., t[0], t[1], t[2]])
    }

    /// Parses the 3MF `transform` attribute (12 numbers separated by whitespace).
    pub fn parse(s: &str) -> Result<Self> {
        let mut m = [0.0; 12];
        let mut n = 0;
        for tok in s.split_ascii_whitespace() {
            if n == 12 {
                return Err(Error::Invalid(format!(
                    "transform with more than 12 numbers: {s:?}"
                )));
            }
            m[n] = parse_f64(tok)
                .ok_or_else(|| Error::Invalid(format!("bad number in transform: {tok:?}")))?;
            n += 1;
        }
        if n != 12 {
            return Err(Error::Invalid(format!(
                "transform needs 12 numbers, found {n}"
            )));
        }
        Ok(Transform(m))
    }

    /// Parses a 4×4 matrix in row-major column-vector notation, as used in `model_settings.config` (`matrix`).
    pub fn parse_matrix4(s: &str) -> Result<Self> {
        let v: Vec<f64> = s
            .split_ascii_whitespace()
            .map(parse_f64)
            .collect::<Option<_>>()
            .ok_or_else(|| Error::Invalid(format!("bad matrix: {s:?}")))?;
        if v.len() != 16 {
            return Err(Error::Invalid(format!(
                "matrix needs 16 numbers, found {}",
                v.len()
            )));
        }
        Ok(Transform([
            v[0], v[4], v[8], v[1], v[5], v[9], v[2], v[6], v[10], v[3], v[7], v[11],
        ]))
    }

    /// 4×4 notation of `model_settings.config`.
    pub fn to_matrix4_string(&self) -> String {
        let m = &self.0;
        format!(
            "{} {} {} {} {} {} {} {} {} {} {} {} 0 0 0 1",
            m[0], m[3], m[6], m[9], m[1], m[4], m[7], m[10], m[2], m[5], m[8], m[11]
        )
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let m = &self.0;
        [
            p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9],
            p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10],
            p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11],
        ]
    }

    /// The transform that applies `self` first and `next` afterwards.
    pub fn then(&self, next: &Transform) -> Transform {
        let a = &self.0;
        let b = &next.0;
        let mut r = [0.0; 12];
        for row in 0..4 {
            for col in 0..3 {
                let mut v = 0.0;
                for k in 0..3 {
                    v += a[row * 3 + k] * b[k * 3 + col];
                }
                if row == 3 {
                    v += b[9 + col];
                }
                r[row * 3 + col] = v;
            }
        }
        Transform(r)
    }

    /// Determinant of the linear part; negative for mirroring transforms.
    pub fn determinant(&self) -> f64 {
        let m = &self.0;
        m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6])
            + m[2] * (m[3] * m[7] - m[4] * m[6])
    }

    /// Inverse transform, or `None` if the matrix is singular.
    pub fn inverse(&self) -> Option<Transform> {
        let m = &self.0;
        let det = self.determinant();
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let d = 1.0 / det;
        let i = [
            (m[4] * m[8] - m[5] * m[7]) * d,
            (m[2] * m[7] - m[1] * m[8]) * d,
            (m[1] * m[5] - m[2] * m[4]) * d,
            (m[5] * m[6] - m[3] * m[8]) * d,
            (m[0] * m[8] - m[2] * m[6]) * d,
            (m[2] * m[3] - m[0] * m[5]) * d,
            (m[3] * m[7] - m[4] * m[6]) * d,
            (m[1] * m[6] - m[0] * m[7]) * d,
            (m[0] * m[4] - m[1] * m[3]) * d,
        ];
        let t = [
            -(m[9] * i[0] + m[10] * i[3] + m[11] * i[6]),
            -(m[9] * i[1] + m[10] * i[4] + m[11] * i[7]),
            -(m[9] * i[2] + m[10] * i[5] + m[11] * i[8]),
        ];
        Some(Transform([
            i[0], i[1], i[2], i[3], i[4], i[5], i[6], i[7], i[8], t[0], t[1], t[2],
        ]))
    }

    /// Same transform with an additional translation applied afterwards.
    pub fn translated(&self, d: [f64; 3]) -> Transform {
        let mut m = self.0;
        m[9] += d[0];
        m[10] += d[1];
        m[11] += d[2];
        Transform(m)
    }
}

impl std::fmt::Display for Transform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, v) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{v}")?;
        }
        Ok(())
    }
}

/// Parses a finite decimal number as XML Schema `double` writes it (no `inf`/`nan`, no hex).
pub(crate) fn parse_f64(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.is_empty()
        || !b
            .iter()
            .all(|c| matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_apply_compose_inverse() {
        let t = Transform::parse("0 1 0 -1 0 0 0 0 1 10 20 30").unwrap();
        assert_eq!(t.apply([1., 0., 0.]), [10., 21., 30.]);
        let s = Transform::translation([1., 2., 3.]);
        assert_eq!(t.then(&s).apply([1., 0., 0.]), [11., 23., 33.]);
        assert_eq!(s.then(&t).apply([0., 0., 0.]), t.apply([1., 2., 3.]));
        let inv = t.inverse().unwrap();
        let p = inv.apply(t.apply([3., 4., 5.]));
        assert!(
            (p[0] - 3.).abs() < 1e-12 && (p[1] - 4.).abs() < 1e-12 && (p[2] - 5.).abs() < 1e-12
        );
        assert_eq!(Transform::parse(&t.to_string()).unwrap(), t);
        assert_eq!(Transform::parse_matrix4(&t.to_matrix4_string()).unwrap(), t);
        assert!(Transform::parse("1 2 3").is_err());
        assert!(Transform::parse("1 0 0 0 1 0 0 0 1 0 0 nan").is_err());
        assert!(Transform::parse("1 0 0 0 1 0 0 0 1 0 0 inf").is_err());
    }
}
