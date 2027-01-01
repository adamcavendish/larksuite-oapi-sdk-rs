//! Interpret one read-only scope list. A listed grant says nothing about
//! access to a specific document, message, user or chat.

use super::{ListScopeResp, Scope};
use crate::LarkError;

/// Identity a permission applies to, independent of the token used to list it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScopeIdentity {
    /// Permission for operations performed as a user.
    User,
    /// Permission for operations performed as the app in a tenant.
    Tenant,
}

/// Meaning of the platform's grant_status field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum GrantStatus {
    /// The service explicitly reported a grant.
    Granted,
    /// The service explicitly reported no grant.
    NotGranted,
    /// A value not yet documented by the platform.
    Unknown(i32),
}

impl Scope {
    /// Missing and unrecognized identities have no known interpretation.
    /// The original string remains available on the record.
    pub fn identity(&self) -> Option<ScopeIdentity> {
        match self.scope_type.as_deref()? {
            "user" => Some(ScopeIdentity::User),
            "tenant" => Some(ScopeIdentity::Tenant),
            _ => None,
        }
    }

    /// The [scope list](https://open.feishu.cn/document/application-v6/scope/list)
    /// defines 1 as granted and 2 as not granted.
    pub fn grant(&self) -> Option<GrantStatus> {
        self.grant_status.map(|status| match status {
            1 => GrantStatus::Granted,
            2 => GrantStatus::NotGranted,
            other => GrantStatus::Unknown(other),
        })
    }
}

/// Conclusion for a single permission and identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScopeConclusion {
    /// All records for this name and identity report a grant.
    Granted,
    /// All records for this name and identity report no grant.
    NotGranted,
    /// No matching entry in this list. A service call might still succeed.
    NotListed,
    /// The requested name was empty or had surrounding whitespace.
    InvalidName,
    /// At least one record lacks a name that could rule it out.
    MissingName,
    /// A matching name has no known identity.
    UnknownIdentity,
    /// At least one matching record omitted its status.
    MissingStatus,
    /// A matching record reported an undocumented value.
    UnknownStatus,
    /// The same name and identity had both a grant and a denial.
    Conflicting,
}

/// A printable result containing only the requested name, identity and conclusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScopeCheck<'a> {
    /// Exact permission name supplied by the caller.
    pub name: &'a str,
    /// Identity requested by the caller.
    pub identity: ScopeIdentity,
    /// Evidence for this particular name and identity.
    pub conclusion: ScopeConclusion,
}

/// Whether a set of requested grants is visible in the returned list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScopeMatch {
    /// The requested combination of grants is present.
    Satisfied,
    /// A denial or unlisted permission rules out the combination.
    Unsatisfied,
    /// Available records cannot establish a conclusion.
    Unknown,
}

/// Per-permission evidence, in request order, from one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeReport<'a> {
    checks: Vec<ScopeCheck<'a>>,
}

impl<'a> ScopeReport<'a> {
    /// Individual conclusions in the caller's order, including duplicates.
    pub fn checks(&self) -> &[ScopeCheck<'a>] {
        &self.checks
    }

    /// One known grant suffices. An empty request is inconclusive.
    pub fn any(&self) -> ScopeMatch {
        self.combine(false)
    }

    /// One ungranted or unlisted permission rules out a complete match.
    /// An empty request is inconclusive.
    pub fn all(&self) -> ScopeMatch {
        self.combine(true)
    }

    fn combine(&self, all: bool) -> ScopeMatch {
        let mut uncertain = self.checks.is_empty();
        for check in &self.checks {
            match check.conclusion {
                ScopeConclusion::Granted if !all => return ScopeMatch::Satisfied,
                ScopeConclusion::NotGranted | ScopeConclusion::NotListed if all => {
                    return ScopeMatch::Unsatisfied;
                }
                ScopeConclusion::Granted
                | ScopeConclusion::NotGranted
                | ScopeConclusion::NotListed => {}
                _ => uncertain = true,
            }
        }
        if uncertain {
            ScopeMatch::Unknown
        } else if all {
            ScopeMatch::Satisfied
        } else {
            ScopeMatch::Unsatisfied
        }
    }
}

/// Borrowed permissions from a successful scope list. Checking them performs no I/O.
#[derive(Debug, Clone, Copy)]
pub struct ScopeGrants<'a> {
    entries: &'a [Scope],
}

impl ListScopeResp {
    /// Keep an omitted list distinct from an explicit empty list.
    /// Inspect the response fields directly for the original records.
    pub fn grants(&self) -> Result<ScopeGrants<'_>, LarkError> {
        if let Some(error) = self.code_error.as_ref().filter(|error| error.code != 0) {
            return Err(error.clone().into());
        }
        self.api_resp.check_status()?;
        let data = self
            .data
            .as_ref()
            .ok_or_else(|| self.api_resp.missing_field("data"))?;
        let entries = data
            .scopes
            .as_deref()
            .ok_or_else(|| self.api_resp.missing_field("data.scopes"))?;
        Ok(ScopeGrants { entries })
    }
}

impl ScopeGrants<'_> {
    /// Resolve one name and identity without inferring an identity from the query token.
    pub fn check<'a>(&self, identity: ScopeIdentity, name: &'a str) -> ScopeCheck<'a> {
        if name.is_empty() || name.trim() != name {
            return ScopeCheck {
                name,
                identity,
                conclusion: ScopeConclusion::InvalidName,
            };
        }
        let mut granted = false;
        let mut denied = false;
        let mut missing_name = false;
        let mut unknown_identity = false;
        let mut missing_status = false;
        let mut unknown_status = false;

        for entry in self.entries {
            let Some(entry_name) = entry
                .scope_name
                .as_deref()
                .filter(|value| !value.is_empty() && value.trim() == *value)
            else {
                if entry.identity().is_none_or(|value| value == identity) {
                    missing_name = true;
                }
                continue;
            };
            if entry_name != name {
                continue;
            }
            match entry.identity() {
                Some(other) if other != identity => continue,
                None => {
                    unknown_identity = true;
                    continue;
                }
                Some(_) => {}
            }
            match entry.grant() {
                Some(GrantStatus::Granted) => granted = true,
                Some(GrantStatus::NotGranted) => denied = true,
                Some(GrantStatus::Unknown(_)) => unknown_status = true,
                None => missing_status = true,
            }
        }

        // Use the same precedence for every permutation of duplicate records.
        let conclusion = if granted && denied {
            ScopeConclusion::Conflicting
        } else if unknown_status {
            ScopeConclusion::UnknownStatus
        } else if missing_status {
            ScopeConclusion::MissingStatus
        } else if granted {
            ScopeConclusion::Granted
        } else if denied {
            ScopeConclusion::NotGranted
        } else if unknown_identity {
            ScopeConclusion::UnknownIdentity
        } else if missing_name {
            ScopeConclusion::MissingName
        } else {
            ScopeConclusion::NotListed
        };
        ScopeCheck {
            name,
            identity,
            conclusion,
        }
    }

    /// Check multiple identities and names against the same records.
    pub fn check_many<'a>(
        &self,
        requests: impl IntoIterator<Item = (ScopeIdentity, &'a str)>,
    ) -> ScopeReport<'a> {
        ScopeReport {
            checks: requests
                .into_iter()
                .map(|(identity, name)| self.check(identity, name))
                .collect(),
        }
    }
}
