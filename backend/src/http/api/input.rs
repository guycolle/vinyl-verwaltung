//! Input that several routes have in common, with its rules.

use chrono::{Datelike, NaiveDate, Utc};
use serde::Deserialize;

use crate::{
    collection::{Condition, Purchase},
    error::ApiError,
};

pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

pub const DEFAULT_CURRENCY: &str = "CHF";
const MAX_SHOP: usize = 100;
const MAX_NOTES: usize = 5000;
const MAX_PRICE_CENTS: i64 = 100_000_000;
const EARLIEST_YEAR: i32 = 1900;

/// Optional year of a release. There are announcements for next year.
pub fn year(value: Option<i32>, field: &'static str) -> Result<Option<i32>, ApiError> {
    match value {
        Some(year) if !(EARLIEST_YEAR..=Utc::now().year() + 1).contains(&year) => {
            Err(ApiError::Invalid { field })
        }
        _ => Ok(value),
    }
}

/// Trims a text. Empty means that nothing was entered.
pub fn text(
    value: Option<String>,
    limit: usize,
    field: &'static str,
) -> Result<Option<String>, ApiError> {
    let value = value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    match &value {
        Some(text) if text.chars().count() > limit => Err(ApiError::Invalid { field }),
        _ => Ok(value),
    }
}

pub fn required_text(
    value: Option<String>,
    limit: usize,
    field: &'static str,
) -> Result<String, ApiError> {
    text(value, limit, field)?.ok_or(ApiError::Invalid { field })
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields = nullable))]
pub struct PurchaseInput {
    purchase_date: Option<NaiveDate>,
    shop: Option<String>,
    price_cents: Option<i64>,
    /// `CHF` by default.
    currency: Option<String>,
    media_condition: Option<Condition>,
    sleeve_condition: Option<Condition>,
    notes: Option<String>,
}

impl PurchaseInput {
    pub fn validate(self) -> Result<Purchase, ApiError> {
        // It may already be tomorrow where the user is.
        let latest = Utc::now().date_naive() + chrono::Days::new(1);
        let is_valid_date = |date: &NaiveDate| date.year() >= EARLIEST_YEAR && *date <= latest;
        if !self.purchase_date.iter().all(is_valid_date) {
            return Err(ApiError::Invalid {
                field: "purchase_date",
            });
        }
        if !self
            .price_cents
            .is_none_or(|price| (0..=MAX_PRICE_CENTS).contains(&price))
        {
            return Err(ApiError::Invalid {
                field: "price_cents",
            });
        }
        let currency = self.currency.unwrap_or_else(|| DEFAULT_CURRENCY.to_owned());
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(ApiError::Invalid { field: "currency" });
        }
        Ok(Purchase {
            purchase_date: self.purchase_date,
            shop: text(self.shop, MAX_SHOP, "shop")?,
            price_cents: self.price_cents,
            currency,
            media_condition: self.media_condition,
            sleeve_condition: self.sleeve_condition,
            notes: notes(self.notes)?,
        })
    }
}

pub fn notes(value: Option<String>) -> Result<Option<String>, ApiError> {
    text(value, MAX_NOTES, "notes")
}

/// Reads an uploaded image completely.
pub async fn image(field: axum::extract::multipart::Field<'_>) -> Result<Vec<u8>, ApiError> {
    let bytes = field.bytes().await?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ApiError::TooLarge);
    }
    Ok(bytes.to_vec())
}
