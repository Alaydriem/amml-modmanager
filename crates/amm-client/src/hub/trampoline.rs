use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::slice;

use amm_abi::types::{AmmHubReply, AmmStatus};
use amml_hub_protocol::{BodyEncoding, Problem, RouteReply, RouteRequest, ToolContent, ToolReply};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{HubError, HubReply, HubRoute, HubTool, RouteInput};

/// The C functions the hub calls for a handler. `user_data` is `Arc::as_ptr` of an `Arc` the registrar keeps; the
/// hub takes its own references through `retain` and `release`. A call runs in `catch_unwind`: a panic becomes
/// `AmmStatus::Panic` with an error reply and never leaves the function. Reply bytes are a `Box<[u8]>` that
/// `Trampoline::free` gives back.
pub struct Trampoline;

impl Trampoline {
    const PROBLEM_TYPE: &'static str = "about:blank";
    const PROBLEM_CONTENT_TYPE: &'static str = "application/problem+json";

    pub(crate) unsafe extern "C" fn tool<T: HubTool>(
        user_data: *const c_void,
        request: *const u8,
        request_len: usize,
        reply: *mut AmmHubReply,
    ) -> AmmStatus {
        // SAFETY: the hub holds a reference on `user_data`, an `Arc<T>` pointer, for the call
        let Some(tool) = (unsafe { (user_data as *const T).as_ref() }) else { return AmmStatus::InvalidArgument };
        // SAFETY: the hub passes `request_len` readable bytes and a writable reply for the call
        unsafe { Self::answer(request, request_len, reply, false, |bytes| Self::run_tool(tool, bytes)) }
    }

    pub(crate) unsafe extern "C" fn route<R: HubRoute>(
        user_data: *const c_void,
        request: *const u8,
        request_len: usize,
        reply: *mut AmmHubReply,
    ) -> AmmStatus {
        // SAFETY: the hub holds a reference on `user_data`, an `Arc<R>` pointer, for the call
        let Some(route) = (unsafe { (user_data as *const R).as_ref() }) else { return AmmStatus::InvalidArgument };
        // SAFETY: the hub passes `request_len` readable bytes and a writable reply for the call
        unsafe { Self::answer(request, request_len, reply, true, |bytes| Self::run_route(route, bytes)) }
    }

    pub(crate) unsafe extern "C" fn retain<H>(user_data: *const c_void) {
        // SAFETY: `user_data` is the pointer of a live `Arc<H>` the registrar keeps, so the count is at least one
        unsafe { std::sync::Arc::increment_strong_count(user_data as *const H) };
    }

    pub(crate) unsafe extern "C" fn release<H>(user_data: *const c_void) {
        // SAFETY: `user_data` is the pointer of an `Arc<H>` with a reference the hub took through `retain` or
        // registration, given back once
        unsafe { std::sync::Arc::decrement_strong_count(user_data as *const H) };
    }

    pub(crate) unsafe extern "C" fn free(data: *mut u8, len: usize) {
        if data.is_null() {
            return;
        }
        // SAFETY: the hub gives back a pointer and length of a `Box<[u8]>` made by `write_reply`, once
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, len)) });
    }

    // Runs `run` over the request bytes in `catch_unwind` and writes its bytes, or the panic reply, to `reply`.
    unsafe fn answer(
        request: *const u8,
        request_len: usize,
        reply: *mut AmmHubReply,
        is_route: bool,
        run: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> AmmStatus {
        if reply.is_null() {
            return AmmStatus::InvalidArgument;
        }
        let bytes: &[u8] = if request.is_null() || request_len == 0 {
            &[]
        } else {
            // SAFETY: the caller passes `request_len` readable bytes
            unsafe { slice::from_raw_parts(request, request_len) }
        };
        let (status, body) = match panic::catch_unwind(AssertUnwindSafe(|| run(bytes))) {
            Ok(body) => (AmmStatus::Ok, body),
            Err(_) => (AmmStatus::Panic, Self::panic_reply(is_route)),
        };
        let body = body.into_boxed_slice();
        let len = body.len();
        let data = Box::into_raw(body) as *mut u8;
        // SAFETY: `reply` is writable for the call; `data` and `len` are those of the box leaked above
        unsafe { reply.write(AmmHubReply { data, len, free: Some(Self::free) }) };
        status
    }

    fn run_tool<T: HubTool>(tool: &T, bytes: &[u8]) -> Vec<u8> {
        let reply = match serde_json::from_slice::<T::Args>(bytes) {
            Ok(args) => tool.call(args).and_then(Self::tool_content::<T>),
            Err(error) => Err(HubError::bad_request(error.to_string())),
        };
        let reply = match reply {
            Ok(content) => ToolReply { content, is_error: false },
            Err(error) => ToolReply { content: vec![ToolContent::Text { text: error.to_string() }], is_error: true },
        };
        serde_json::to_vec(&reply).unwrap_or_default()
    }

    fn tool_content<T: HubTool>(reply: HubReply<T::Reply>) -> Result<Vec<ToolContent>, HubError> {
        match reply {
            HubReply::Json(value) => {
                let text = serde_json::to_string(&value).map_err(|error| HubError::internal(error.to_string()))?;
                Ok(vec![ToolContent::Text { text }])
            }
            HubReply::Image { png, text } => {
                let mut content = Vec::with_capacity(2);
                content.extend(text.map(|text| ToolContent::Text { text }));
                content.push(ToolContent::Image { data: STANDARD.encode(png), mime_type: "image/png".to_owned() });
                Ok(content)
            }
        }
    }

    fn run_route<R: HubRoute>(route: &R, bytes: &[u8]) -> Vec<u8> {
        let reply = Self::route_response(route, bytes).unwrap_or_else(|error| Self::problem(&error));
        serde_json::to_vec(&reply).unwrap_or_default()
    }

    fn route_response<R: HubRoute>(route: &R, bytes: &[u8]) -> Result<RouteReply, HubError> {
        let request =
            serde_json::from_slice::<RouteRequest>(bytes).map_err(|error| HubError::bad_request(error.to_string()))?;
        let body = Self::body_text(&request)?;
        let text = if body.trim().is_empty() { "null" } else { body.as_str() };
        let body =
            serde_json::from_str::<R::Request>(text).map_err(|error| HubError::bad_request(error.to_string()))?;
        let response = route.call(RouteInput { body, query: request.query })?;
        let body = serde_json::to_string(&response).map_err(|error| HubError::internal(error.to_string()))?;
        Ok(RouteReply {
            status: 200,
            content_type: "application/json".to_owned(),
            body,
            body_encoding: BodyEncoding::Utf8,
        })
    }

    fn body_text(request: &RouteRequest) -> Result<String, HubError> {
        match request.body_encoding {
            BodyEncoding::Utf8 => Ok(request.body.clone()),
            BodyEncoding::Base64 => {
                let bytes = STANDARD.decode(&request.body).map_err(|error| HubError::bad_request(error.to_string()))?;
                String::from_utf8(bytes).map_err(|error| HubError::bad_request(error.to_string()))
            }
        }
    }

    fn problem(error: &HubError) -> RouteReply {
        let problem = Problem {
            type_uri: Self::PROBLEM_TYPE.to_owned(),
            title: error.title.clone(),
            status: error.status,
            detail: error.detail.clone(),
        };
        RouteReply {
            status: error.status,
            content_type: Self::PROBLEM_CONTENT_TYPE.to_owned(),
            body: serde_json::to_string(&problem).unwrap_or_else(|_| "{}".to_owned()),
            body_encoding: BodyEncoding::Utf8,
        }
    }

    fn panic_reply(is_route: bool) -> Vec<u8> {
        let error = HubError::internal("the handler panicked");
        let bytes = if is_route {
            serde_json::to_vec(&Self::problem(&error))
        } else {
            serde_json::to_vec(&ToolReply {
                content: vec![ToolContent::Text { text: error.to_string() }],
                is_error: true,
            })
        };
        bytes.unwrap_or_default()
    }
}
