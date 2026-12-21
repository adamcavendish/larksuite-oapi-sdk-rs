use std::collections::HashSet;

use super::{CalendarEventResource, Instance, InstancesEventQuery, TimeInfo};
use crate::config::Config;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageIteratorState, impl_page_iterator_controls, page_iterator_next, validate_path_id,
    validate_user_or_tenant_json,
};

const VIEW_SECONDS: u64 = 40 * 24 * 60 * 60;
const DENSE_WINDOW_FLOOR: u64 = 2 * 60 * 60;
const MAX_DEPTH: u32 = 10;

fn can_split(code: i64, span: u64) -> bool {
    match code {
        193103 => span > 1,
        193104 => span > DENSE_WINDOW_FLOOR,
        _ => false,
    }
}

impl<'a> CalendarEventResource<'a> {
    /// Read an inclusive Unix-second range, expanding recurring events across the calendar.
    ///
    /// Use a user or tenant token with `calendar:calendar.event:read`. This may make
    /// multiple sequential requests. Windows are shorter than 40 days. Calendar
    /// errors 193103 and 193104 can trigger further splits, up to ten levels.
    /// Dense windows of two hours or less return the original 193104 error.
    /// A range must fit within 1,024 windows of 40 days each.
    ///
    /// Keep the first copy of an occurrence identified by ID and both times.
    /// Preserve server order within each window, cancellations and incomplete rows.
    /// A failed window returns an error instead of a partial list.
    pub async fn instance_view_range(
        &self,
        calendar_id: &str,
        start_time: i64,
        end_time: i64,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<Vec<Instance>, LarkError> {
        validate_path_id("calendar_id", calendar_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        if start_time > end_time || start_time.abs_diff(end_time) >= (VIEW_SECONDS << MAX_DEPTH) {
            return Err(LarkError::IllegalParam(
                "calendar view requires ordered Unix seconds spanning at most 1024 windows of 40 days".into(),
            ));
        }

        let mut pending = vec![(start_time, end_time, 0)];
        let mut results = Vec::new();
        let mut seen = HashSet::new();
        while let Some((start, end, depth)) = pending.pop() {
            let span = start.abs_diff(end);
            if span < VIEW_SECONDS {
                let response = self
                    .instance_view(
                        calendar_id,
                        Some(&start.to_string()),
                        Some(&end.to_string()),
                        user_id_type,
                        option,
                    )
                    .await;
                match response {
                    Ok(response) => {
                        let data = response.data.ok_or_else(|| {
                            response.api_resp.invalid_sensitive_response(
                                "Calendar event",
                                "missing instance view data",
                            )
                        })?;
                        results.extend(data.items.into_iter().filter(|item| {
                            occurrence_key(item).is_none_or(|key| seen.insert(key))
                        }));
                        continue;
                    }
                    Err(LarkError::Api(error))
                        if depth < MAX_DEPTH && can_split(error.code, span) => {}
                    Err(error) => return Err(error),
                }
            }

            // Push the later inclusive interval first so earlier events are read first.
            let mid = start + (end - start) / 2;
            pending.push((mid + 1, end, depth + 1));
            pending.push((start, mid, depth + 1));
        }
        Ok(results)
    }

    /// Iterate over one recurring series, starting with the query's optional page token.
    /// Supply a range of at most two years, in Unix seconds.
    pub fn instances_iterator_by_query(
        &self,
        query: &InstancesEventQuery<'_>,
    ) -> InstancesEventIterator<'a> {
        InstancesEventIterator {
            config: self.config,
            calendar_id: query.calendar_id.into(),
            event_id: query.event_id.into(),
            start_time: query.start_time.map(str::to_owned),
            end_time: query.end_time.map(str::to_owned),
            page_size: query.page.page_size,
            state: PageIteratorState::default()
                .with_page_token(query.page.page_token.map(str::to_owned)),
        }
    }
}

#[derive(PartialEq, Eq, Hash)]
enum TimeKey {
    Timestamp(i64),
    AllDay(String, Option<String>),
}

fn time_key(time: &TimeInfo) -> Option<TimeKey> {
    if let Some(date) = time.date.as_ref().filter(|date| !date.trim().is_empty()) {
        return Some(TimeKey::AllDay(date.clone(), time.timezone.clone()));
    }
    time.timestamp
        .as_deref()?
        .parse()
        .ok()
        .map(TimeKey::Timestamp)
}

fn occurrence_key(item: &Instance) -> Option<(String, TimeKey, TimeKey)> {
    let id = item.event_id.as_ref().filter(|id| !id.trim().is_empty())?;
    let start = time_key(item.start_time.as_ref()?)?;
    let end = time_key(item.end_time.as_ref()?)?;
    Some((id.clone(), start, end))
}

/// A lazy, paginated read of one recurring event. Keep the same credentials
/// for the entire iteration. No request is sent until [Self::next].
pub struct InstancesEventIterator<'a> {
    config: &'a Config,
    calendar_id: String,
    event_id: String,
    start_time: Option<String>,
    end_time: Option<String>,
    page_size: Option<i32>,
    state: PageIteratorState<Instance>,
}

impl_page_iterator_controls!(InstancesEventIterator);

impl InstancesEventIterator<'_> {
    /// Yield the next occurrence, fetching another page only when needed.
    /// Use a user or tenant token with `calendar:calendar.event:read`.
    pub async fn next(&mut self, option: &RequestOption) -> Result<Option<Instance>, LarkError> {
        page_iterator_next!(self.state, page_token, {
            validate_user_or_tenant_json(self.config, option)?;
            let query = InstancesEventQuery::new(&self.calendar_id, &self.event_id)
                .start_time(self.start_time.as_deref())
                .end_time(self.end_time.as_deref())
                .page_size(self.page_size)
                .page_token(page_token);
            let response = CalendarEventResource {
                config: self.config,
            }
            .instances_by_query(&query, option)
            .await?;
            let data = response.data.ok_or_else(|| {
                response
                    .api_resp
                    .invalid_sensitive_response("Calendar event", "missing instances data")
            })?;
            if data.has_more == Some(true) && data.page_token.as_deref().is_none_or(str::is_empty) {
                return Err(response
                    .api_resp
                    .invalid_sensitive_response("Calendar event", "missing instances cursor"));
            }
            Ok((Some(data.items), data.page_token, data.has_more))
        })
    }
}
