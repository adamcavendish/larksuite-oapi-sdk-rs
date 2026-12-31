/// Job brand.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct JobBrand {
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Zh name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zh_name: Option<String>,
    /// En name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en_name: Option<String>,
    /// Localized name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i18n_name: Option<String>,
    /// Active status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_status: Option<i64>,
}
redacted_debug!(JobBrand);

/// Job detail brand.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct JobDetailBrand {
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Zh name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zh_name: Option<String>,
    /// En name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en_name: Option<String>,
    /// Localized name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i18n_name: Option<String>,
    /// Active status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_status: Option<i64>,
}
redacted_debug!(JobDetailBrand);

/// Object ID name.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct ObjectIdName {
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}
redacted_debug!(ObjectIdName);

/// Offer cost center allocation.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct OfferCostCenterAllocation {
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<i64>,
    /// New rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_rate: Option<f64>,
    /// Name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// En name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en_name: Option<String>,
}
redacted_debug!(OfferCostCenterAllocation);

/// Offer cost center allocation input.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct OfferCostCenterAllocationInput {
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<i64>,
    /// New rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_rate: Option<f64>,
}
redacted_debug!(OfferCostCenterAllocationInput);

/// Offer nationality.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct OfferNationality {
    /// Nationality code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nationality_code: Option<String>,
    /// Name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// En name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en_name: Option<String>,
}
redacted_debug!(OfferNationality);

/// Offer workforce city.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct OfferWorkforceCity {
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Zh name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zh_name: Option<String>,
    /// En name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en_name: Option<String>,
}
redacted_debug!(OfferWorkforceCity);
