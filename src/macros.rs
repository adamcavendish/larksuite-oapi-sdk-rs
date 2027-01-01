/// Generate [`crate::LarkClient`] service accessor methods.
///
/// Each invocation expands to a `pub fn` that constructs the service version
/// struct and borrows the client's config. Four tokens:
///
/// ```ignore
/// service_accessor!(method_name, module, version, VersionType);
/// service_accessor!(method_name, module, version, VersionType, deprecated = "reason");
/// ```
///
/// `method_name` is the public method name on `LarkClient`. `module`, `version`,
/// and `VersionType` select the path `service::$module::$version::$VersionType`.
macro_rules! service_accessor {
    ($method:ident, $mod:ident, $ver:ident, $vty:ident) => {
        #[inline]
        pub fn $method(&self) -> $crate::service::$mod::$ver::$vty<'_> {
            $crate::service::$mod::$ver::$vty::new(&self.config)
        }
    };
    ($method:ident, $mod:ident, $ver:ident, $vty:ident, deprecated = $note:literal) => {
        #[deprecated(note = $note)]
        #[inline]
        pub fn $method(&self) -> $crate::service::$mod::$ver::$vty<'_> {
            $crate::service::$mod::$ver::$vty::new(&self.config)
        }
    };
}

/// Define a card struct with one optional field per Lark locale.
///
/// Lark cards carry per-locale content across the same 16 locales. This macro
/// generates the struct with each locale as an `Option<$value>` field (skipped
/// when `None`), so the 16-field shape lives in one place instead of being
/// repeated per struct.
///
/// ```ignore
/// card_locale_struct!(ToastI18n, String);
/// ```
macro_rules! card_locale_struct {
    ($(#[$meta:meta])* $name:ident, $value:ty) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Default, ::serde::Serialize, ::serde::Deserialize)]
        pub struct $name {
            #[serde(skip_serializing_if = "Option::is_none")]
            pub zh_cn: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub en_us: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub ja_jp: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub zh_hk: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub zh_tw: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub id_id: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub vi_vn: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub th_th: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub pt_br: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub es_es: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub ko_kr: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub de_de: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub fr_fr: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub it_it: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub ru_ru: Option<$value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub ms_my: Option<$value>,
        }
    };
}

// Omit all fields by default. Only opt in to numeric status codes or an
// already redacted envelope. Never print raw bytes, headers or server text.
macro_rules! redacted_debug {
    ($name:ident $(, $safe:ident)*) => {
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name))
                    $(.field(stringify!($safe), &self.$safe))*
                    .finish_non_exhaustive()
            }
        }
    };
}

macro_rules! impl_resp {
    ($name:ident, $data:ty) => {
        impl_resp!(@define $name, $data, Debug, Clone);
    };
    ($name:ident, $data:ty, redacted) => {
        impl_resp!(@define $name, $data, Clone);
        redacted_debug!($name);
    };
    (@define $name:ident, $data:ty, $($derive:ident),+) => {
        #[derive($($derive),+)]
        #[non_exhaustive]
        pub struct $name {
            pub api_resp: $crate::resp::ApiResp,
            pub code_error: $crate::resp::CodeError,
            pub data: Option<$data>,
        }
        impl $name {
            pub fn success(&self) -> bool {
                self.code_error.success()
            }

            /// Consume the response and require a non-null `data` field.
            /// Empty strings, lists, and other present values are preserved.
            pub fn into_data(self) -> Result<$data, $crate::LarkError> {
                self.data.ok_or_else(|| self.api_resp.missing_field("data"))
            }
        }
        impl $crate::service::common::FromRawResponse<$data> for $name {
            fn from_raw_response(
                api_resp: $crate::resp::ApiResp,
                raw: $crate::resp::RawResponse<$data>,
            ) -> Self {
                Self {
                    api_resp,
                    code_error: raw.code_error,
                    data: raw.data,
                }
            }
        }
    };
    ($name:ident) => {
        #[derive(Debug, Clone)]
        #[non_exhaustive]
        pub struct $name {
            pub api_resp: $crate::resp::ApiResp,
            pub code_error: Option<$crate::resp::CodeError>,
            pub data: Option<crate::JsonValue>,
        }
        impl $name {
            pub fn success(&self) -> bool {
                self.api_resp.status_code == 200
                    && self.code_error.as_ref().is_none_or(|e| e.code == 0)
            }

            /// Consume the response and require a non-null `data` field.
            /// Empty strings, lists, and other present values are preserved.
            pub fn into_data(self) -> Result<crate::JsonValue, $crate::LarkError> {
                self.data.ok_or_else(|| self.api_resp.missing_field("data"))
            }
        }
        impl $crate::service::common::FromV2Response<crate::JsonValue> for $name {
            fn from_v2_response(
                api_resp: $crate::resp::ApiResp,
                code_error: Option<$crate::resp::CodeError>,
                data: Option<crate::JsonValue>,
            ) -> Self {
                Self {
                    api_resp,
                    code_error,
                    data,
                }
            }
        }
    };
}

macro_rules! impl_resp_v2 {
    ($name:ident, $data:ty) => {
        impl_resp_v2!(@define $name, $data, Debug, Clone);
    };
    ($name:ident, $data:ty, redacted) => {
        impl_resp_v2!(@define $name, $data, Clone);
        redacted_debug!($name);
    };
    (@define $name:ident, $data:ty, $($derive:ident),+) => {
        #[derive($($derive),+)]
        #[non_exhaustive]
        pub struct $name {
            pub api_resp: $crate::resp::ApiResp,
            pub code_error: Option<$crate::resp::CodeError>,
            pub data: Option<$data>,
        }
        impl $name {
            pub fn success(&self) -> bool {
                self.code_error.as_ref().is_none_or(|e| e.code == 0)
            }

            /// Consume the response and require a non-null `data` field.
            /// Empty strings, lists, and other present values are preserved.
            pub fn into_data(self) -> Result<$data, $crate::LarkError> {
                self.data.ok_or_else(|| self.api_resp.missing_field("data"))
            }
        }
        impl $crate::service::common::FromV2Response<$data> for $name {
            fn from_v2_response(
                api_resp: $crate::resp::ApiResp,
                code_error: Option<$crate::resp::CodeError>,
                data: Option<$data>,
            ) -> Self {
                Self {
                    api_resp,
                    code_error,
                    data,
                }
            }
        }
    };
}

/// Generate [`crate::event::EventDispatcher`] registration
/// methods for typed event payloads.
///
/// Each entry expands to a builder method that deserializes the raw event JSON
/// into the given payload type and forwards it to the user handler. Two forms
/// are accepted:
///
/// - single event key:    `on_method => PayloadType : "event.key"`
/// - multiple event keys: `on_method => PayloadType : ["k1", "k2", ...]`
///   (one handler routed to several keys; requires the handler to be `Clone`)
///
/// ```ignore
/// event_handlers! {
///     /// Doc comments and other attributes are forwarded to the method.
///     on_p2_minutes_minute_generated_v1 => P2MinuteGeneratedV1
///         : "minutes.minute.generated_v1",
///     on_p1_user_changed_v3 => P1UserChangedV3
///         : ["user_add", "user_leave", "user_update"],
/// }
/// ```
macro_rules! event_handlers {
    (
        $(
            $(#[$meta:meta])*
            $method:ident => $payload:ty : $keys:tt
        ),* $(,)?
    ) => {
        impl $crate::event::EventDispatcher {
            $(
                event_handlers!(@method $(#[$meta])* $method => $payload : $keys);
            )*
        }
    };

    // Single event key: move the handler straight into one registration.
    (@method $(#[$meta:meta])* $method:ident => $payload:ty : $key:literal) => {
        $(#[$meta])*
        pub fn $method<F, Fut>(self, handler: F) -> Self
        where
            F: Fn($payload) -> Fut + Send + Sync + 'static,
            Fut: ::std::future::Future<Output = ::std::result::Result<(), $crate::error::LarkError>>
                + Send
                + 'static,
        {
            self.on_event($key, $crate::events::common::wrap_handler(handler))
        }
    };

    // Multiple event keys: route one `Clone` handler to every key.
    (@method $(#[$meta:meta])* $method:ident => $payload:ty : [ $($key:literal),+ $(,)? ]) => {
        $(#[$meta])*
        pub fn $method<F, Fut>(self, handler: F) -> Self
        where
            F: Fn($payload) -> Fut + Send + Sync + Clone + 'static,
            Fut: ::std::future::Future<Output = ::std::result::Result<(), $crate::error::LarkError>>
                + Send
                + 'static,
        {
            event_handlers!(@register_many self, handler, $($key),+)
        }
    };

    (@register_many $dispatcher:expr, $handler:ident, $key:literal) => {
        $dispatcher.on_event($key, $crate::events::common::wrap_handler($handler))
    };

    (@register_many $dispatcher:expr, $handler:ident, $key:literal, $($rest:literal),+) => {
        event_handlers!(
            @register_many
            $dispatcher.on_event($key, $crate::events::common::wrap_handler($handler.clone())),
            $handler,
            $($rest),+
        )
    };
}
