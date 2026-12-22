//! EQ profiles, their frequency response and Equalizer APO text (FR-20..22, FR-26, FR-27).
//!
//! Pure code: no file access and nothing Windows-specific.

pub mod apo;
pub mod response;

use std::fmt;

use serde::{Deserialize, Serialize};

/// Limits of the filter values, for the parser and the UI.
pub const FC_MIN_HZ: f64 = 10.0;
pub const FC_MAX_HZ: f64 = 20_000.0;
pub const GAIN_MIN_DB: f64 = -30.0;
pub const GAIN_MAX_DB: f64 = 30.0;
pub const Q_MIN: f64 = 0.1;
pub const Q_MAX: f64 = 100.0;
/// Limits of the manual preamp. The auto preamp has none.
pub const PREAMP_MIN_DB: f64 = -60.0;
pub const PREAMP_MAX_DB: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterKind {
    /// Peaking.
    Pk,
    /// Low shelf, `fc` is the centre frequency.
    Lsc,
    /// High shelf, `fc` is the centre frequency.
    Hsc,
    /// Low pass.
    Lp,
    /// High pass.
    Hp,
}

impl FilterKind {
    /// False for LP and HP, whose `gain_db` is ignored.
    pub fn has_gain(self) -> bool {
        !matches!(self, Self::Lp | Self::Hp)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    pub enabled: bool,
    pub kind: FilterKind,
    /// Hz.
    pub fc: f64,
    pub gain_db: f64,
    pub q: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqProfile {
    pub id: String,
    pub name: String,
    /// The manual preamp, used when `auto_preamp` is off.
    pub preamp_db: f64,
    pub auto_preamp: bool,
    pub filters: Vec<Filter>,
}

/// A numeric value of a profile, named in errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Fc,
    Gain,
    Q,
    Preamp,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Fc => "frequency",
            Self::Gain => "gain",
            Self::Q => "Q",
            Self::Preamp => "preamp",
        })
    }
}

/// A value outside its limits, or not a finite number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{0} is out of range")]
pub struct OutOfRange(pub Field);

/// Checks a manual preamp against its limits. Rejects values that are not finite.
pub fn check_preamp(db: f64) -> Result<(), OutOfRange> {
    if (PREAMP_MIN_DB..=PREAMP_MAX_DB).contains(&db) {
        Ok(())
    } else {
        Err(OutOfRange(Field::Preamp))
    }
}

impl Filter {
    /// Checks the values against the limits. The gain of LP and HP is ignored.
    pub fn check(&self) -> Result<(), OutOfRange> {
        // NaN is in no range, so this also rejects values that are not finite.
        if !(FC_MIN_HZ..=FC_MAX_HZ).contains(&self.fc) {
            return Err(OutOfRange(Field::Fc));
        }
        if self.kind.has_gain() && !(GAIN_MIN_DB..=GAIN_MAX_DB).contains(&self.gain_db) {
            return Err(OutOfRange(Field::Gain));
        }
        if !(Q_MIN..=Q_MAX).contains(&self.q) {
            return Err(OutOfRange(Field::Q));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PK: Filter = Filter {
        enabled: true,
        kind: FilterKind::Pk,
        fc: 105.0,
        gain_db: 3.0,
        q: 0.71,
    };

    #[test]
    fn check_accepts_the_limits() {
        for (fc, gain_db, q) in [
            (FC_MIN_HZ, GAIN_MIN_DB, Q_MIN),
            (FC_MAX_HZ, GAIN_MAX_DB, Q_MAX),
        ] {
            assert_eq!(
                Filter {
                    fc,
                    gain_db,
                    q,
                    ..PK
                }
                .check(),
                Ok(())
            );
        }
    }

    #[test]
    fn check_rejects_out_of_range_and_not_finite() {
        for fc in [9.9, 20000.1, f64::NAN, f64::INFINITY] {
            assert_eq!(Filter { fc, ..PK }.check(), Err(OutOfRange(Field::Fc)));
        }
        for gain_db in [-30.1, 30.1, f64::NAN, f64::NEG_INFINITY] {
            let filter = Filter { gain_db, ..PK };
            assert_eq!(filter.check(), Err(OutOfRange(Field::Gain)));
            let kind = FilterKind::Lp;
            assert_eq!(Filter { kind, ..filter }.check(), Ok(()));
        }
        for q in [0.0, 0.09, 100.1, f64::NAN, f64::INFINITY] {
            assert_eq!(Filter { q, ..PK }.check(), Err(OutOfRange(Field::Q)));
        }
    }

    #[test]
    fn profile_survives_json() {
        let profile = EqProfile {
            id: "a1".into(),
            name: "Old Fashioned".into(),
            preamp_db: -6.3,
            auto_preamp: false,
            filters: vec![PK],
        };
        let json = serde_json::to_string(&profile).unwrap();
        assert_eq!(
            json,
            r#"{"id":"a1","name":"Old Fashioned","preamp_db":-6.3,"auto_preamp":false,"filters":[{"enabled":true,"kind":"pk","fc":105.0,"gain_db":3.0,"q":0.71}]}"#
        );
        assert_eq!(serde_json::from_str::<EqProfile>(&json).unwrap(), profile);
    }
}
