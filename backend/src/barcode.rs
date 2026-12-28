//! EAN and UPC barcodes.

use std::{fmt, str::FromStr};

/// Digits only, 8 to 14 of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Barcode(String);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("a barcode has 8 to 14 digits")]
pub struct InvalidBarcode;

impl FromStr for Barcode {
    type Err = InvalidBarcode;

    /// Accepts the spaces and hyphens that are printed on sleeves.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let digits: String = value
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect();
        if (8..=14).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Self(digits))
        } else {
            Err(InvalidBarcode)
        }
    }
}

impl fmt::Display for Barcode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Barcode {
    /// The barcode itself, then the other notation if there is one.
    ///
    /// A UPC with 12 digits is the same as an EAN with a leading zero. Scanners report one form,
    /// the databases often know only the other.
    pub fn notations(&self) -> Vec<String> {
        let other = match (self.0.len(), self.0.strip_prefix('0')) {
            (13, Some(upc)) => Some(upc.to_owned()),
            (12, _) => Some(format!("0{}", self.0)),
            _ => None,
        };
        std::iter::once(self.0.clone()).chain(other).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_printed_barcodes() {
        let barcode: Barcode = " 6 02547-37878 1 ".parse().unwrap();
        assert_eq!(barcode.to_string(), "602547378781");
    }

    #[test]
    fn rejects_everything_else() {
        for value in [
            "",
            "1234567",
            "123456789012345",
            "60254737878X",
            "٦٠٢٥٤٧٣٧٨٧٨١",
        ] {
            assert_eq!(value.parse::<Barcode>(), Err(InvalidBarcode), "{value}");
        }
    }

    #[test]
    fn knows_both_notations_of_a_upc() {
        let notations = |value: &str| value.parse::<Barcode>().unwrap().notations();
        assert_eq!(notations("602547378781"), ["602547378781", "0602547378781"]);
        assert_eq!(
            notations("0602547378781"),
            ["0602547378781", "602547378781"]
        );
        assert_eq!(notations("5012394144777"), ["5012394144777"]);
    }
}
