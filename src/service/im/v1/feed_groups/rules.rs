use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::JsonValue;

/// One predicate in a rule. Values received from the service are open strings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupRuleItem {
    #[serde(rename = "type")]
    pub type_: String,
    pub operator: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_type: Option<String>,
    #[serde(flatten)]
    extensions: BTreeMap<String, JsonValue>,
}

impl FeedGroupRuleItem {
    fn new(kind: &str, operator: &str) -> Self {
        Self {
            type_: kind.into(),
            operator: operator.into(),
            keyword: None,
            user_id: None,
            chat_type: None,
            extensions: BTreeMap::new(),
        }
    }

    /// Match a keyword with `contain` or `not_contain`.
    pub fn keyword(operator: &str, keyword: impl Into<String>) -> Self {
        Self {
            keyword: Some(keyword.into()),
            ..Self::new("keyword", operator)
        }
    }

    /// Match a user with `is` or `is_not`. Set `user_id_type` on the request.
    pub fn chatter(operator: &str, user_id: impl Into<String>) -> Self {
        Self {
            user_id: Some(user_id.into()),
            ..Self::new("chatter", operator)
        }
    }

    /// Match a chat type such as `p2p` or `group` with `is` or `is_not`.
    pub fn chat_type(operator: &str, chat_type: impl Into<String>) -> Self {
        Self {
            chat_type: Some(chat_type.into()),
            ..Self::new("chat_type", operator)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupCondition {
    pub match_type: String,
    pub condition_items: Vec<FeedGroupRuleItem>,
    #[serde(flatten)]
    extensions: BTreeMap<String, JsonValue>,
}

/// Rules read from the service retain unknown fields on the rule, its
/// condition and individual predicates when submitted as a replacement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupRule {
    pub condition: FeedGroupCondition,
    pub action: String,
    #[serde(flatten)]
    extensions: BTreeMap<String, JsonValue>,
}

impl FeedGroupRule {
    /// Apply `add` or `remove` when the predicates `match_all` or `match_any`.
    pub fn new(action: &str, match_type: &str, items: Vec<FeedGroupRuleItem>) -> Self {
        Self {
            condition: FeedGroupCondition {
                match_type: match_type.into(),
                condition_items: items,
                extensions: BTreeMap::new(),
            },
            action: action.into(),
            extensions: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupRules {
    pub rules: Vec<FeedGroupRule>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub(super) struct Rules<'a> {
    pub rules: &'a [FeedGroupRule],
}
