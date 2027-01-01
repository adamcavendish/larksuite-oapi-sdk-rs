//! Check the protocol envelopes at the resource boundary, including restored
//! writes. Platform-specific component placement remains a server decision.

use serde_json::Value;

use super::{
    BatchUpdateCardReqBody, ContentCardElementReqBody, CreateCardElementReqBody,
    CreateCardInstanceReqBody, CreateCardReqBody, PatchCardElementReqBody, SettingsCardReqBody,
    UpdateCardElementReqBody, UpdateCardInstanceReqBody, UpdateCardReqBody,
};
use crate::LarkError;
use crate::id::{ElementId, TemplateId};

pub(crate) fn validate_length(
    field: &'static str,
    value: &str,
    max_chars: usize,
) -> Result<(), LarkError> {
    if value.is_empty() {
        return Err(LarkError::missing_parameter(field));
    }
    if value.len() > max_chars && value.chars().count() > max_chars {
        return Err(LarkError::out_of_range(
            field,
            "exceeds the CardKit character limit",
        ));
    }
    Ok(())
}

fn required<'a>(field: &'static str, value: Option<&'a str>) -> Result<&'a str, LarkError> {
    value.ok_or_else(|| LarkError::missing_parameter(field))
}

fn decoded(field: &'static str, value: Option<&str>, max_chars: usize) -> Result<Value, LarkError> {
    let wire = required(field, value)?;
    validate_length(field, wire, max_chars)?;
    serde_json::from_str(wire).map_err(|_| LarkError::invalid_parameter(field))
}

fn document(value: &Value) -> Result<(), LarkError> {
    if value["schema"] != "2.0" || !value["body"]["elements"].is_array() {
        return Err(LarkError::invalid(
            "data",
            "CardKit requires a shared Card JSON 2.0 document",
        ));
    }
    // The REST examples can omit config. Validate any explicit fields using
    // the same constraints as the settings resource.
    if value.get("config").is_some() || value.get("card_link").is_some() {
        settings(value)?;
    }
    Ok(())
}

impl CreateCardReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        let value = decoded("data", self.data.as_deref(), 3_000_000)?;
        match self.r#type.as_deref() {
            Some("card_json") => document(&value),
            Some("template") => {
                required("template_id", value["template_id"].as_str())?.parse::<TemplateId>()?;
                if value
                    .get("template_variable")
                    .is_some_and(|v| !v.is_object())
                {
                    return Err(LarkError::invalid_parameter("template_variable"));
                }
                if value
                    .get("template_version_name")
                    .is_some_and(|v| v.as_str().is_none_or(|name| name.trim().is_empty()))
                {
                    return Err(LarkError::invalid_parameter("template_version_name"));
                }
                Ok(())
            }
            _ => Err(LarkError::invalid_parameter("type")),
        }
    }
}

impl UpdateCardReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        let card = self
            .card
            .as_ref()
            .ok_or_else(|| LarkError::missing_parameter("card"))?;
        if card.r#type.as_deref() != Some("card_json") {
            return Err(LarkError::invalid_parameter("card.type"));
        }
        document(&decoded("data", card.data.as_deref(), 1_000_000)?)
    }
}

fn settings(value: &Value) -> Result<(), LarkError> {
    if value.get("config").is_none() && value.get("card_link").is_none() {
        return Err(LarkError::missing_parameter("settings"));
    }
    if let Some(config) = value.get("config")
        && (!config.is_object()
            || config
                .get("update_multi")
                .is_some_and(|shared| shared != true)
            || config
                .get("streaming_mode")
                .is_some_and(|mode| !mode.is_boolean())
            || (config.get("streaming_config").is_some() && config["streaming_mode"] != true))
    {
        return Err(LarkError::invalid_parameter("config"));
    }
    if let Some(link) = value.get("card_link")
        && link["url"].as_str().is_none_or(|url| url.trim().is_empty())
    {
        return Err(LarkError::invalid_parameter("card_link.url"));
    }
    Ok(())
}

impl SettingsCardReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        settings(&decoded("settings", self.settings.as_deref(), 100_000)?)
    }
}

fn element_id(value: &Value) -> Result<(), LarkError> {
    if !value.as_str().is_some_and(ElementId::is_valid) {
        return Err(LarkError::invalid_parameter("element_id"));
    }
    Ok(())
}

fn element(value: &Value) -> Result<(), LarkError> {
    if value["tag"]
        .as_str()
        .is_none_or(|tag| tag.trim().is_empty())
    {
        return Err(LarkError::missing_parameter("element.tag"));
    }
    if let Some(id) = value.get("element_id") {
        element_id(id)?;
    }
    Ok(())
}

fn patch(value: &Value) -> Result<(), LarkError> {
    if value.as_object().is_none_or(|fields| fields.is_empty()) || value.get("tag").is_some() {
        return Err(LarkError::invalid_parameter("partial_element"));
    }
    if let Some(id) = value.get("element_id") {
        element_id(id)?;
    }
    Ok(())
}

fn nonempty<'a>(field: &'static str, value: &'a Value) -> Result<&'a [Value], LarkError> {
    value
        .as_array()
        .filter(|array| !array.is_empty())
        .map(Vec::as_slice)
        .ok_or_else(|| LarkError::invalid_parameter(field))
}

fn insert(position: Option<&str>, has_target: bool, elements: &Value) -> Result<(), LarkError> {
    match position {
        Some("insert_before" | "insert_after") if !has_target => {
            return Err(LarkError::missing_parameter("target_element_id"));
        }
        Some("append" | "insert_before" | "insert_after") => {}
        _ => return Err(LarkError::invalid_parameter("type")),
    }
    nonempty("elements", elements)?.iter().try_for_each(element)
}

impl CreateCardElementReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        insert(
            self.r#type.as_deref(),
            self.target_element_id.is_some(),
            &decoded("elements", self.elements.as_deref(), 1_000_000)?,
        )
    }
}

impl UpdateCardElementReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        element(&decoded("element", self.element.as_deref(), 1_000_000)?)
    }
}

impl PatchCardElementReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        patch(&decoded(
            "partial_element",
            self.partial_element.as_deref(),
            1_000_000,
        )?)
    }
}

impl ContentCardElementReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        validate_length(
            "content",
            required("content", self.content.as_deref())?,
            100_000,
        )
    }
}

impl BatchUpdateCardReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        let actions = decoded("actions", self.actions.as_deref(), 1_000_000)?;
        for action in nonempty("actions", &actions)? {
            let params = &action["params"];
            match action["action"].as_str() {
                Some("partial_update_setting") => settings(&params["settings"])?,
                Some("add_elements") => {
                    let target = params.get("target_element_id");
                    if let Some(target) = target {
                        element_id(target)?;
                    }
                    insert(
                        params["type"].as_str(),
                        target.is_some(),
                        &params["elements"],
                    )?;
                }
                Some("delete_elements") => {
                    nonempty("element_ids", &params["element_ids"])?
                        .iter()
                        .try_for_each(element_id)?;
                }
                Some("partial_update_element") => {
                    element_id(&params["element_id"])?;
                    patch(&params["partial_element"])?;
                }
                Some("update_element") => {
                    element_id(&params["element_id"])?;
                    element(&params["element"])?;
                }
                _ => return Err(LarkError::invalid_parameter("action")),
            }
        }
        Ok(())
    }
}

impl CreateCardInstanceReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        if self.template_id.is_none() {
            return Err(LarkError::missing_parameter("template_id"));
        }
        if self
            .template_variable
            .as_ref()
            .is_some_and(|value| !value.is_object())
        {
            return Err(LarkError::invalid_parameter("template_variable"));
        }
        Ok(())
    }
}

impl UpdateCardInstanceReqBody {
    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        if self
            .template_variable
            .as_ref()
            .is_none_or(|value| !value.is_object())
        {
            return Err(LarkError::invalid_parameter("template_variable"));
        }
        Ok(())
    }
}
