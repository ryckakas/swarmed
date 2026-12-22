//! `POST /api/pair {code, name}`: a browser redeems a pairing code shown on the Mac for a
//! device token, the one request of the API made without one.
//!
//! - **`200 {token, device}`**: the token is handed out here once, and kept by the core only as
//!   its hash (`pairing.rs`).
//! - **`403`** for a code that is wrong, used, expired or void, without saying which; every
//!   wrong code counts against every code alive, so guessing ends soon.
//! - **`400`** for a name that cannot be kept, which counts for nothing.

use std::sync::Arc;

use hyper::body::Bytes;
use hyper::{Response, StatusCode};
use serde::Deserialize;
use serde_json::json;
use swarmed_core::{Core, Error};

use crate::server::{Body, json_answer, refusal};

/// What a browser sends to pair.
#[derive(Deserialize)]
struct Pairing {
    code: String,
    name: String,
}

/// Redeems the code in `body` for the device it names, on a blocking thread, since it writes
/// the store.
pub(crate) async fn redeem(core: Arc<Core>, body: Bytes) -> Response<Body> {
    let Ok(asked) = serde_json::from_slice::<Pairing>(&body) else {
        let said = "Pairing takes a code and a name for this device.";
        return refusal(StatusCode::BAD_REQUEST, said);
    };
    let redeeming = move || core.pairing_redeem(&asked.code, &asked.name);
    match tokio::task::spawn_blocking(redeeming).await {
        Ok(Ok((token, device))) => {
            json_answer(StatusCode::OK, &json!({ "token": token, "device": device }))
        }
        Ok(Err(error @ Error::PairingRefused)) => {
            refusal(StatusCode::FORBIDDEN, &error.to_string())
        }
        Ok(Err(error @ Error::DeviceNameInvalid(_))) => {
            refusal(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Ok(Err(error)) => refusal(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
        Err(_) => refusal(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Pairing failed on the Mac.",
        ),
    }
}
