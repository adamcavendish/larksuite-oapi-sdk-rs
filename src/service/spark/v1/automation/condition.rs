//! Conditions shared by trigger creation and configuration updates.

use std::net::IpAddr;

use serde::Serialize;

use super::AutomationTriggerType;
use crate::error::LarkError;

/// Change to a Spark database record.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "UPPERCASE")]
#[non_exhaustive]
pub enum AutomationRecordEvent {
    /// A row is inserted.
    Insert,
    /// A row is updated.
    Update,
    /// A row is inserted or updated.
    Upsert,
    /// A row is deleted.
    Delete,
}

/// Approval events have distinct sets of valid statuses.
#[derive(Clone, Copy, Debug, Serialize)]
#[non_exhaustive]
pub enum AutomationApprovalEvent {
    /// An approval instance changes status.
    #[serde(rename = "approval_instance")]
    Instance,
    /// An individual approval task changes status.
    #[serde(rename = "approval_task")]
    Task,
}

impl AutomationApprovalEvent {
    fn accepts(self, status: &str) -> bool {
        match status {
            "PENDING" | "APPROVED" | "REJECTED" | "REVERTED" | "OVERTIME_CLOSE"
            | "OVERTIME_RECOVER" => true,
            "CANCELED" | "DELETED" => matches!(self, Self::Instance),
            "TRANSFERRED" | "ROLLBACK" | "DONE" => matches!(self, Self::Task),
            _ => false,
        }
    }
}

/// A single validated trigger condition. The condition determines the type on creation.
#[derive(Serialize)]
#[serde(transparent)]
pub struct AutomationCondition<'a>(Condition<'a>);

#[derive(Serialize)]
enum Condition<'a> {
    #[serde(rename = "cron_condition")]
    Cron { cron: &'a str, timezone: &'a str },
    #[serde(rename = "record_change_condition")]
    RecordChange {
        table: &'a str,
        event: AutomationRecordEvent,
        #[serde(skip_serializing_if = "<[_]>::is_empty")]
        fields: &'a [&'a str],
    },
    #[serde(rename = "webhook_condition")]
    Webhook { white_ip_list: Vec<&'a str> },
    #[serde(rename = "feishu_approval_condition")]
    Approval {
        event_type: AutomationApprovalEvent,
        status: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        approval_code: Option<&'a str>,
    },
}

impl<'a> AutomationCondition<'a> {
    /// Use a five-field cron expression and an explicit IANA timezone.
    /// The minute field accepts one minute, two minutes 30 apart or `*/30`.
    /// Spark validates the other fields and timezone.
    pub fn cron(expression: &'a str, timezone: &'a str) -> Result<Self, LarkError> {
        let mut fields = expression.split_whitespace();
        if !fields.next().is_some_and(valid_minutes) || fields.count() != 4 {
            return Err(LarkError::invalid(
                "cron",
                "expected five cron fields with a minimum interval of 30 minutes",
            ));
        }
        if timezone.trim().is_empty() {
            return Err(LarkError::missing("timezone", "cron timezone is required"));
        }
        Ok(Self(Condition::Cron {
            cron: expression.trim(),
            timezone: timezone.trim(),
        }))
    }

    /// Match changes to a named table. Empty fields omit the field filter.
    pub fn record_change(
        table: &'a str,
        event: AutomationRecordEvent,
        fields: &'a [&'a str],
    ) -> Result<Self, LarkError> {
        if table.trim().is_empty() || fields.iter().any(|field| field.trim().is_empty()) {
            return Err(LarkError::missing(
                "table",
                "a table and nonblank field names are required",
            ));
        }
        Ok(Self(Condition::RecordChange {
            table: table.trim(),
            event,
            fields,
        }))
    }

    /// Allow these IPv4 or IPv6 addresses or CIDR blocks. An empty list permits every source IP.
    pub fn webhook(allowed_ips: &[&'a str]) -> Result<Self, LarkError> {
        let mut white_ip_list = Vec::with_capacity(allowed_ips.len());
        for entry in allowed_ips {
            let entry = entry.trim();
            if !valid_network(entry) {
                return Err(LarkError::invalid(
                    "ip",
                    "expected an IP address or CIDR block",
                ));
            }
            white_ip_list.push(entry);
        }
        Ok(Self(Condition::Webhook { white_ip_list }))
    }

    /// Match one or more statuses for the specified approval event.
    /// Pass `None` to match all approval definitions.
    pub fn feishu_approval(
        event_type: AutomationApprovalEvent,
        statuses: &[&str],
        approval_code: Option<&'a str>,
    ) -> Result<Self, LarkError> {
        let status: Vec<_> = statuses
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .collect();
        if status.is_empty() || !status.iter().all(|s| event_type.accepts(s)) {
            return Err(LarkError::invalid(
                "statuses",
                "expected valid statuses for the approval event",
            ));
        }
        let approval_code = approval_code.map(str::trim);
        if approval_code == Some("") {
            return Err(LarkError::missing(
                "approval_code",
                "approval code must not be blank",
            ));
        }
        Ok(Self(Condition::Approval {
            event_type,
            status,
            approval_code,
        }))
    }

    pub(super) fn trigger_type(&self) -> AutomationTriggerType {
        match self.0 {
            Condition::Cron { .. } => AutomationTriggerType::Cron,
            Condition::RecordChange { .. } => AutomationTriggerType::RecordChange,
            Condition::Webhook { .. } => AutomationTriggerType::Webhook,
            Condition::Approval { .. } => AutomationTriggerType::FeishuApproval,
        }
    }
}

fn valid_minutes(value: &str) -> bool {
    if value == "*/30" {
        return true;
    }
    let minute = |text: &str| text.parse::<u8>().ok().filter(|n| *n < 60);
    // At most two distinct minutes can be 30 minutes apart including the hour boundary.
    match value.split_once(',') {
        Some((a, b)) => minute(a)
            .zip(minute(b))
            .is_some_and(|(a, b)| a.abs_diff(b) == 30),
        None => minute(value).is_some(),
    }
}

fn valid_network(value: &str) -> bool {
    let Some((ip, prefix)) = value.split_once('/') else {
        return value.parse::<IpAddr>().is_ok();
    };
    let Ok(ip) = ip.parse::<IpAddr>() else {
        return false;
    };
    prefix.bytes().all(|b| b.is_ascii_digit())
        && prefix
            .parse::<u8>()
            .is_ok_and(|n| n <= if ip.is_ipv4() { 32 } else { 128 })
}
